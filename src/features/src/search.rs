use crate::contracts::*;
use regex::{Regex, RegexBuilder};
use std::ops::Range;
mod stream;

#[derive(Debug, Default, Clone, Copy)]
pub struct FeatureSearchEngine;

fn error(kind: ErrorKind) -> EditorError {
    EditorError::new(kind, None)
}

fn check(cancel: &CancellationToken) -> EditorResult<()> {
    if cancel.is_cancelled() {
        Err(error(ErrorKind::Cancelled))
    } else {
        Ok(())
    }
}

struct Literal<'a> {
    needle: &'a str,
    matcher: Option<Regex>,
    overlap: usize,
}

impl<'a> Literal<'a> {
    fn new(query: &'a SearchQuery) -> EditorResult<Self> {
        if query.mode != SearchMode::PlainText {
            return Err(error(ErrorKind::UnsupportedFeature));
        }
        let needle = query.pattern.as_str();
        if needle.is_empty() {
            return Err(error(ErrorKind::InvalidEditRange));
        }
        // Unicode simple case folding preserves scalar count but can change byte width.
        let overlap = if query.case_sensitive {
            needle.len()
        } else {
            needle.chars().count().saturating_mul(6).saturating_add(4)
        };
        let matcher = if query.case_sensitive && !query.whole_word {
            None
        } else {
            let escaped = regex::escape(needle);
            let pattern = if query.whole_word {
                format!(r"\b{{start-half}}{escaped}\b{{end-half}}")
            } else {
                escaped
            };
            Some(
                RegexBuilder::new(&pattern)
                    .case_insensitive(!query.case_sensitive)
                    .build()
                    .map_err(|_| error(ErrorKind::UnsupportedFeature))?,
            )
        };
        Ok(Self {
            needle,
            matcher,
            overlap,
        })
    }
    fn next(&self, s: &str, cursor: usize) -> Option<Range<usize>> {
        self.matcher.as_ref()?.find_at(s, cursor).map(|m| m.range())
    }
}

/// Keep one preceding scalar for word boundaries and an uncommitted suffix
/// large enough to contain any literal crossing the next chunk boundary.
#[derive(Default)]
struct Window {
    buf: String,
    base: u64,
    cursor: usize,
}

type Visitor<'a> = dyn FnMut(Range<ByteOffset>, usize) -> EditorResult<bool> + 'a;

impl Window {
    fn flush(
        &mut self,
        lit: &Literal<'_>,
        last: bool,
        cancel: &CancellationToken,
        emit: &mut Visitor<'_>,
    ) -> EditorResult<bool> {
        check(cancel)?;
        let safe = if last {
            self.buf.len()
        } else {
            self.buf.len().saturating_sub(lit.overlap)
        };
        while self.cursor < safe {
            let Some(hit) = lit.next(&self.buf, self.cursor) else {
                break;
            };
            if hit.start >= safe || (!last && hit.end == self.buf.len()) {
                break;
            }
            self.cursor = hit.end;
            check(cancel)?;
            let range =
                ByteOffset(self.base + hit.start as u64)..ByteOffset(self.base + hit.end as u64);
            if !emit(range, self.buf[hit].encode_utf16().count())? {
                return Ok(false);
            }
        }
        if !last {
            self.cursor = self.cursor.max(self.buf.ceil_char_boundary(safe));
            let cut = self.buf[..self.cursor]
                .char_indices()
                .next_back()
                .map_or(0, |(i, _)| i);
            self.buf.drain(..cut);
            self.base += cut as u64;
            self.cursor -= cut;
        }
        Ok(true)
    }
    fn feed(
        &mut self,
        mut chunk: &str,
        lit: &Literal<'_>,
        cancel: &CancellationToken,
        emit: &mut Visitor<'_>,
    ) -> EditorResult<bool> {
        let block = 65536.max(lit.overlap);
        while !chunk.is_empty() {
            check(cancel)?;
            let take = chunk.floor_char_boundary(chunk.len().min(65536));
            self.buf.push_str(&chunk[..take]);
            chunk = &chunk[take..];
            if self.buf.len() >= block + lit.overlap && !self.flush(lit, false, cancel, emit)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// Fast exact path. memchr skips runs with no possible start. KMP carries
/// partial matches over arbitrary reader boundaries without copying text.
fn exact<S: DocumentSnapshotReader>(
    snapshot: &S,
    needle: &str,
    cancel: &CancellationToken,
    emit: &mut Visitor<'_>,
) -> EditorResult<()> {
    let p = needle.as_bytes();
    let units = needle.encode_utf16().count();
    if p.len() as u64 > snapshot.byte_len() {
        return Ok(());
    }
    let mut prefix = Vec::new();
    prefix
        .try_reserve_exact(p.len())
        .map_err(|_| error(ErrorKind::UnsupportedFeature))?;
    prefix.push(0usize);
    for i in 1..p.len() {
        if i % 16384 == 0 {
            check(cancel)?
        }
        let mut j = prefix[i - 1];
        while j > 0 && p[i] != p[j] {
            if j % 16384 == 0 {
                check(cancel)?;
            }
            j = prefix[j - 1]
        }
        prefix.push(j + usize::from(p[i] == p[j]));
    }
    let mut matched = 0;
    let mut base = 0u64;
    let mut running = Ok(true);
    let mut consume = |chunk: &str| -> EditorResult<bool> {
        check(cancel)?;
        for bytes in chunk.as_bytes().chunks(65536) {
            check(cancel)?;
            let mut i = 0;
            while i < bytes.len() {
                if matched == 0 {
                    let Some(step) = memchr::memchr(p[0], &bytes[i..]) else {
                        break;
                    };
                    i += step;
                }
                let b = bytes[i];
                while matched > 0 && p[matched] != b {
                    matched = prefix[matched - 1]
                }
                matched += usize::from(p[matched] == b);
                i += 1;
                if matched == p.len() {
                    let end = base + i as u64;
                    check(cancel)?;
                    if !emit(ByteOffset(end - p.len() as u64)..ByteOffset(end), units)? {
                        return Ok(false);
                    }
                    matched = 0;
                }
            }
            base += bytes.len() as u64;
        }
        Ok(true)
    };
    let result = snapshot.visit_utf8_chunks(
        ByteOffset(0)..ByteOffset(snapshot.byte_len()),
        &mut |chunk| {
            if matches!(running, Ok(true)) {
                running = consume(chunk);
            }
            matches!(running, Ok(true))
        },
    );
    running?;
    result?;
    check(cancel)
}

fn scan<S: DocumentSnapshotReader>(
    snapshot: &S,
    query: &SearchQuery,
    cancel: &CancellationToken,
    mut emit: impl FnMut(Range<ByteOffset>, usize) -> EditorResult<bool>,
) -> EditorResult<()> {
    check(cancel)?;
    if let SearchMode::Regex { timeout_ms } = query.mode {
        let deadline =
            std::time::Instant::now() + std::time::Duration::from_millis(timeout_ms.into());
        return stream::run(snapshot, query, deadline, cancel, &mut emit);
    }
    let lit = Literal::new(query)?;
    if lit.matcher.is_none() {
        return exact(snapshot, lit.needle, cancel, &mut emit);
    }
    let mut window = Window::default();
    let mut state = Ok(true);
    let result = snapshot.visit_utf8_chunks(
        ByteOffset(0)..ByteOffset(snapshot.byte_len()),
        &mut |chunk| {
            if matches!(state, Ok(true)) {
                state = window.feed(chunk, &lit, cancel, &mut emit);
            }
            matches!(state, Ok(true))
        },
    );
    let more = state?;
    result?;
    if more {
        window.flush(&lit, true, cancel, &mut emit)?;
    }
    check(cancel)
}

fn to_match<S: DocumentSnapshotReader>(
    snapshot: &S,
    range: Range<ByteOffset>,
    len: usize,
) -> EditorResult<SearchMatch> {
    let line_pos = snapshot
        .byte_to_line_utf16(range.start)
        // Core excludes caret positions between CR and LF. Keep exact
        // search bytes but present such matches at the end of the line.
        .or_else(|| {
            range
                .start
                .0
                .checked_sub(1)
                .and_then(|n| snapshot.byte_to_line_utf16(ByteOffset(n)))
        })
        .ok_or_else(|| error(ErrorKind::InvalidEditRange))?;
    Ok(SearchMatch {
        doc_id: snapshot.id(),
        revision: snapshot.revision(),
        byte_range: range,
        line_pos,
        utf16_len: u32::try_from(len).map_err(|_| error(ErrorKind::InvalidEditRange))?,
    })
}

impl SearchService for FeatureSearchEngine {
    fn find_next<S: DocumentSnapshotReader>(
        &self,
        snapshot: &S,
        query: &SearchQuery,
        origin: ByteOffset,
        cancel: &CancellationToken,
    ) -> EditorResult<Option<SearchMatch>> {
        self.navigate(snapshot, query, origin, false, cancel)
    }

    fn find_all<S: DocumentSnapshotReader>(
        &self,
        snapshot: &S,
        query: &SearchQuery,
        cancel: &CancellationToken,
    ) -> EditorResult<Vec<SearchMatch>> {
        let mut hits = Vec::new();
        scan(snapshot, query, cancel, |r, s| {
            hits.push(to_match(snapshot, r, s)?);
            Ok(true)
        })?;
        Ok(hits)
    }

    fn find_bounded<S: DocumentSnapshotReader>(
        &self,
        snapshot: &S,
        query: &SearchQuery,
        limit: usize,
        cancel: &CancellationToken,
    ) -> EditorResult<(Vec<SearchMatch>, bool)> {
        let mut hits = Vec::with_capacity(limit.min(256));
        let mut truncated = false;
        scan(snapshot, query, cancel, |r, s| {
            if hits.len() >= limit {
                truncated = true;
                return Ok(false);
            }
            hits.push(to_match(snapshot, r, s)?);
            Ok(true)
        })?;
        Ok((hits, truncated))
    }

    fn build_replace_all_batch<S: DocumentSnapshotReader>(
        &self,
        snapshot: &S,
        query: &SearchQuery,
        replacement: &str,
        cancel: &CancellationToken,
    ) -> EditorResult<(EditBatch, usize)> {
        self.plan_with_selection(
            snapshot,
            query,
            replacement,
            SelectionSet::default(),
            cancel,
        )
    }
}

impl FeatureSearchEngine {
    /// Resume after the last result. Unlike find_next, this excludes an empty
    /// result at the previous offset, even when wrapping a single empty hit.
    pub fn find_after<S: DocumentSnapshotReader>(
        &self,
        snapshot: &S,
        query: &SearchQuery,
        previous: &SearchMatch,
        cancel: &CancellationToken,
    ) -> EditorResult<Option<SearchMatch>> {
        Self::validate_hit(snapshot, previous)?;
        let origin = match query.direction {
            SearchDirection::Forward => previous.byte_range.end,
            SearchDirection::Backward => previous.byte_range.start,
        };
        self.navigate(snapshot, query, origin, true, cancel)
    }
    fn validate_hit<S: DocumentSnapshotReader>(
        snapshot: &S,
        hit: &SearchMatch,
    ) -> EditorResult<()> {
        if hit.doc_id != snapshot.id() {
            return Err(error(ErrorKind::DocumentNotFound(hit.doc_id)));
        }
        if hit.revision != snapshot.revision() {
            return Err(error(ErrorKind::StaleRevision {
                expected: hit.revision,
                actual: snapshot.revision(),
            }));
        }
        if hit.byte_range.start > hit.byte_range.end || hit.byte_range.end.0 > snapshot.byte_len() {
            return Err(error(ErrorKind::InvalidEditRange));
        }
        Ok(())
    }
    pub fn plan_replace_current<S: DocumentSnapshotReader>(
        &self,
        snapshot: &S,
        hit: &SearchMatch,
        replacement: &str,
        selection_before: SelectionSet,
    ) -> EditorResult<EditBatch> {
        Self::validate_hit(snapshot, hit)?;
        Ok(EditBatch {
            doc_id: hit.doc_id,
            expected_revision: hit.revision,
            edits: vec![TextEdit {
                range: hit.byte_range.clone(),
                replacement: replacement.into(),
            }],
            selection_before,
            selection_after: None,
            undo_policy: UndoGroupingPolicy::AtomicTransaction("search.action.replace".into()),
        })
    }
    fn navigate<S: DocumentSnapshotReader>(
        &self,
        snapshot: &S,
        query: &SearchQuery,
        origin: ByteOffset,
        resume: bool,
        cancel: &CancellationToken,
    ) -> EditorResult<Option<SearchMatch>> {
        let began = std::time::Instant::now();
        check(cancel)?;
        if matches!(query.mode, SearchMode::Regex { timeout_ms: 0 }) {
            return Err(error(ErrorKind::RegexTimeout));
        }
        if origin.0 > snapshot.byte_len()
            || (!resume && snapshot.byte_to_line_utf16(origin).is_none())
        {
            return Err(error(ErrorKind::InvalidEditRange));
        }
        let deadline = match query.mode {
            SearchMode::PlainText => None,
            SearchMode::Regex { timeout_ms } => {
                Some(began + std::time::Duration::from_millis(timeout_ms.into()))
            }
        };
        if deadline.is_some_and(|d| std::time::Instant::now() >= d) {
            return Err(error(ErrorKind::RegexTimeout));
        }
        let mut hit = None;
        let mut wrapped = None;
        let mut visit = |r: Range<ByteOffset>, s: usize| {
            if resume && r.is_empty() && r.start == origin {
                return Ok(true);
            }
            let record = || (r.clone(), s);
            match query.direction {
                SearchDirection::Forward if r.start >= origin => {
                    hit = Some(record());
                    return Ok(false);
                }
                SearchDirection::Forward if wrapped.is_none() && query.wrap_around => {
                    wrapped = Some(record())
                }
                SearchDirection::Backward if r.end <= origin => hit = Some(record()),
                SearchDirection::Backward if hit.is_some() || !query.wrap_around => {
                    return Ok(false);
                }
                SearchDirection::Backward => wrapped = Some(record()),
                _ => {}
            }
            Ok(true)
        };
        if let Some(deadline) = deadline {
            stream::run(snapshot, query, deadline, cancel, &mut visit)?;
        } else {
            scan(snapshot, query, cancel, visit)?;
        }
        let result = hit
            .or(wrapped)
            .map(|(r, len)| to_match(snapshot, r, len))
            .transpose()?;
        check(cancel)?;
        if deadline.is_some_and(|d| std::time::Instant::now() >= d) {
            return Err(error(ErrorKind::RegexTimeout));
        }
        Ok(result)
    }
    /// For status counters and large-file benchmarks. Avoid collecting
    /// per-hit positions and allocating a potentially unbounded result vector.
    pub fn count_matches<S: DocumentSnapshotReader>(
        &self,
        snapshot: &S,
        query: &SearchQuery,
        cancel: &CancellationToken,
    ) -> EditorResult<u64> {
        let mut count = 0;
        scan(snapshot, query, cancel, |_, _| {
            count += 1;
            Ok(true)
        })?;
        Ok(count)
    }

    /// Use this entry point when the caller can provide its pre-edit selection.
    pub fn plan_with_selection<S: DocumentSnapshotReader>(
        &self,
        snapshot: &S,
        query: &SearchQuery,
        replacement: &str,
        selection_before: SelectionSet,
        cancel: &CancellationToken,
    ) -> EditorResult<(EditBatch, usize)> {
        let mut edits = Vec::new();
        scan(snapshot, query, cancel, |range, _| {
            edits.push(TextEdit {
                range,
                replacement: replacement.to_owned(),
            });
            Ok(true)
        })?;
        let count = edits.len();
        Ok((
            EditBatch {
                doc_id: snapshot.id(),
                expected_revision: snapshot.revision(),
                edits,
                undo_policy: UndoGroupingPolicy::AtomicTransaction(
                    "search.action.replace_all".into(),
                ),
                selection_before,
                selection_after: None,
            },
            count,
        ))
    }
}
