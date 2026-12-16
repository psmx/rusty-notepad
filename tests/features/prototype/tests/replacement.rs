use feature_prototype::search::{Failure, scan};
use std::ops::{ControlFlow, Range};

/// Stand-in only for checking the feature/core boundary before integration.
/// No apply side effect while collecting a batch, even when cancelled late.
#[derive(Debug)]
struct Plan<'a> {
    stamp: (u64, u64),
    ranges: Vec<Range<u64>>,
    replacement: &'a str,
}

fn plan<'a>(
    stamp: (u64, u64),
    chunks: &[&str],
    query: &str,
    replacement: &'a str,
    cancelled: impl FnMut() -> bool,
) -> Result<Plan<'a>, Failure> {
    let mut ranges = Vec::new();
    scan(chunks.iter().copied(), query, cancelled, |range| {
        ranges.push(range);
        ControlFlow::Continue(())
    })?;
    Ok(Plan {
        stamp,
        ranges,
        replacement,
    })
}

fn apply_fixture(stamp: (u64, u64), text: &mut String, batch: Plan<'_>) -> bool {
    if stamp != batch.stamp {
        return false;
    }
    let mut last = 0;
    for range in &batch.ranges {
        if range.start < last
            || range.end < range.start
            || !text.is_char_boundary(range.start as usize)
            || !text.is_char_boundary(range.end as usize)
        {
            return false;
        }
        last = range.end;
    }
    for r in batch.ranges.into_iter().rev() {
        text.replace_range(r.start as usize..r.end as usize, batch.replacement);
    }
    true
}

#[test]
fn preserve_neighbors() {
    for (text, needle, insert, want) in [
        ("عَمَّان", "\u{64e}", "", "عمّان"),
        ("👩🏽‍💻", "🏽", "🏻", "👩🏻‍💻"),
        ("👨‍👩‍👧‍👦", "👧", "👩", "👨‍👩‍👩‍👦"),
        ("e\u{301}é", "\u{301}", "", "eé"),
        ("x\r\ny\rz\n", "\r\n", "\n", "x\ny\rz\n"),
        ("漢字漢字", "字", "🙂字", "漢🙂字漢🙂字"),
        ("aaaaa", "aa", "aaa", "aaaaaaa"),
        ("a\0b\0", "\0", "-", "a-b-"),
    ] {
        let mut document = text.to_owned();
        let chunks: Vec<_> = text
            .char_indices()
            .map(|(i, c)| &text[i..i + c.len_utf8()])
            .collect();
        let p = plan((1, 1), &chunks, needle, insert, || false).unwrap();
        assert!(apply_fixture((1, 1), &mut document, p));
        assert_eq!(document, want);
    }
}

#[test]
fn reject_stale_results_and_wrong_document() {
    let mut document = String::from("مرحبا مرحبا");
    for stamp in [(1, 2), (2, 1)] {
        let p = plan((1, 1), &[&document], "مرحبا", "hi", || false).unwrap();
        assert!(!apply_fixture(stamp, &mut document, p));
        assert_eq!(document, "مرحبا مرحبا");
    }
}

#[test]
fn no_partial_batch_on_cancel_or_invalid_range() {
    let mut calls = 0;
    let result = plan((1, 1), &["aa", "aa"], "a", "x", || {
        calls += 1;
        calls >= 4
    });
    assert!(matches!(result, Err(Failure::Cancelled)));
    let mut document = String::from("aa😀");
    let mut p = plan((1, 1), &[&document], "a", "x", || false).unwrap();
    p.ranges.push(2..3);
    assert!(!apply_fixture((1, 1), &mut document, p));
    assert_eq!(document, "aa😀");
}
