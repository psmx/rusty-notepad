use std::ops::{ControlFlow, Range};

#[derive(Debug, PartialEq)]
pub enum Failure {
    EmptyQuery,
    Cancelled,
    OffsetOverflow,
}

/// Leftmost non-overlapping UTF-8 literal matches. The caller supplies adjacent
/// chunks from a single snapshot. No match collection or document copy required.
pub fn scan<'a>(
    chunks: impl IntoIterator<Item = &'a str>,
    query: &str,
    mut cancelled: impl FnMut() -> bool,
    mut emit: impl FnMut(Range<u64>) -> ControlFlow<()>,
) -> Result<(), Failure> {
    let pattern = query.as_bytes();
    if pattern.is_empty() {
        return Err(Failure::EmptyQuery);
    }
    if cancelled() {
        return Err(Failure::Cancelled);
    }
    // KMP keeps only the matched prefix length across chunk boundaries.
    let mut failure = Vec::with_capacity(pattern.len());
    failure.push(0);
    for i in 1..pattern.len() {
        if i % 16384 == 0 && cancelled() {
            return Err(Failure::Cancelled);
        }
        let mut j = failure[i - 1];
        while j > 0 && pattern[i] != pattern[j] {
            j = failure[j - 1];
        }
        failure.push(j + usize::from(pattern[i] == pattern[j]));
    }
    let mut base = 0u64;
    let mut matched = 0;
    for chunk in chunks {
        if cancelled() {
            return Err(Failure::Cancelled);
        }
        for block in chunk.as_bytes().chunks(65536) {
            if cancelled() {
                return Err(Failure::Cancelled);
            }
            let end = base
                .checked_add(block.len() as u64)
                .ok_or(Failure::OffsetOverflow)?;
            for (i, &byte) in block.iter().enumerate() {
                while matched > 0 && pattern[matched] != byte {
                    matched = failure[matched - 1];
                }
                if pattern[matched] == byte {
                    matched += 1;
                }
                if matched == pattern.len() {
                    let stop = base + i as u64 + 1;
                    if emit(stop - pattern.len() as u64..stop).is_break() {
                        return Ok(());
                    }
                    matched = 0;
                }
            }
            base = end;
        }
    }
    if cancelled() {
        Err(Failure::Cancelled)
    } else {
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub enum Direction {
    Forward,
    Backward,
}

/// Pass the previous match's end for forward and its start for backward.
/// Reuse the same leftmost partition even with overlapping candidates.
pub fn navigate<'a>(
    chunks: impl IntoIterator<Item = &'a str>,
    query: &str,
    origin: u64,
    direction: Direction,
    wrap: bool,
    cancelled: impl FnMut() -> bool,
) -> Result<Option<Range<u64>>, Failure> {
    let mut primary = None;
    let mut fallback = None;
    scan(chunks, query, cancelled, |r| {
        match direction {
            Direction::Forward if r.start >= origin => {
                primary = Some(r);
                return ControlFlow::Break(());
            }
            Direction::Forward if fallback.is_none() => fallback = Some(r),
            Direction::Backward if r.end <= origin => primary = Some(r),
            Direction::Backward if primary.is_some() || !wrap => return ControlFlow::Break(()),
            Direction::Backward => fallback = Some(r),
            _ => {}
        }
        ControlFlow::Continue(())
    })?;
    Ok(primary.or(if wrap { fallback } else { None }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use Direction::*;
    #[test]
    fn fixtures_at_every_utf8_boundary() {
        let mut cases = 0;
        for row in include_str!("../../search-cases.md")
            .lines()
            .filter(|s| s.starts_with("| `\""))
        {
            let cells: Vec<_> = row.split('`').skip(1).step_by(2).collect();
            let s: String = serde_json::from_str(cells[0]).unwrap();
            let q: String = serde_json::from_str(cells[1]).unwrap();
            let want: Vec<[u64; 2]> = serde_json::from_str(cells[3]).unwrap();
            for i in (0..=s.len()).filter(|&i| s.is_char_boundary(i)) {
                let (a, b) = s.split_at(i);
                let mut got = vec![];
                scan(
                    [a, "", b],
                    &q,
                    || false,
                    |r| {
                        got.push([r.start, r.end]);
                        ControlFlow::Continue(())
                    },
                )
                .unwrap();
                assert_eq!(got, want, "{s:?} split at {i}");
            }
            cases += 1;
        }
        assert!(cases >= 14);
    }
    #[test]
    fn navigation() {
        let find = |p, d, w| navigate(["a", "aa", "aa"], "aa", p, d, w, || false).unwrap();
        assert_eq!(find(2, Forward, true), Some(2..4));
        assert_eq!(find(4, Forward, false), None);
        assert_eq!(find(4, Forward, true), Some(0..2));
        assert_eq!(find(2, Backward, true), Some(0..2));
        assert_eq!(find(0, Backward, true), Some(2..4));
        assert_eq!(find(0, Backward, false), None);
        assert_eq!(find(5, Backward, true), Some(2..4));
    }
    #[test]
    fn multi_chunk_and_repeated_prefixes() {
        let chunks = ["a", "a", "a", "a", "b", "\r", "\n", "😀"];
        assert_eq!(
            navigate(chunks, "aab\r\n😀", 0, Forward, false, || false),
            Ok(Some(2..11))
        );
        assert_eq!(
            navigate(chunks, "", 0, Forward, false, || false),
            Err(Failure::EmptyQuery)
        );
    }
    #[test]
    fn cancellation_inside_one_chunk() {
        let mut checks = 0;
        let text = "a".repeat(1024 * 1024);
        assert_eq!(
            navigate([text.as_str()], "b", 0, Forward, false, || {
                checks += 1;
                checks > 4
            }),
            Err(Failure::Cancelled)
        );
    }
    #[test]
    fn compare_standard_search() {
        for len in 0..=8 {
            for bits in 0..1 << len {
                let s: String = (0..len)
                    .map(|i| if bits & (1 << i) == 0 { 'a' } else { 'b' })
                    .collect();
                for q in ["a", "b", "aa", "ba", "aba", "abab", "aab", "baa"] {
                    let expected: Vec<_> = s.match_indices(q).map(|(i, _)| i as u64).collect();
                    let mut hits = Vec::new();
                    scan(
                        s.as_bytes()
                            .chunks(1)
                            .map(|b| std::str::from_utf8(b).unwrap()),
                        q,
                        || false,
                        |r| {
                            hits.push(r.start);
                            ControlFlow::Continue(())
                        },
                    )
                    .unwrap();
                    assert_eq!(hits, expected);
                }
            }
        }
    }
    #[test]
    #[ignore = "100 MiB stress"]
    fn large_stream() {
        let block = "x".repeat(65535) + "y";
        let mut hits = 0;
        scan(
            std::iter::repeat_n(block.as_str(), 1600),
            "yx",
            || false,
            |_| {
                hits += 1;
                ControlFlow::Continue(())
            },
        )
        .unwrap();
        assert_eq!(hits, 1599);
    }
}
