use notepad_features::{CatalogLocalization, FeatureSearchEngine, contracts::*};
use std::ops::Range;
mod phase2;

struct Fixture<'a>(&'a str, usize, Option<&'a CancellationSource>);

#[test]
fn cancel_after_first_chunk() {
    let source = CancellationSource::new();
    let text = ("x".repeat(65535) + "y").repeat(1600);
    let snapshot = Fixture(&text, 65536, Some(&source));
    let result =
        FeatureSearchEngine.build_replace_all_batch(&snapshot, &query("y"), "new", &source.token());
    assert_eq!(result.unwrap_err().kind, ErrorKind::Cancelled);
    assert!(source.is_cancelled());
}

#[test]
fn large_stream_count() {
    let text = ("x".repeat(65535) + "y").repeat(1600);
    let engine = FeatureSearchEngine;
    let token = CancellationToken::none();
    assert_eq!(
        engine
            .count_matches(&Fixture(&text, 65536, None), &query("yx"), &token)
            .unwrap(),
        1599
    );
}

#[test]
fn streamed_unicode_matches_contiguous_oracle() {
    // Move multibyte and partial-word matches across the 64 KiB flush point.
    let text = "Kelvin Kelvin kelvins! Aaa_aa aa عالم علمٌ علم 🦀\r\n".repeat(2700);
    for (needle, whole) in [
        ("kelvin", true),
        ("aa", false),
        ("علم", true),
        ("🦀\r\nkelvin", false),
    ] {
        let mut q = query(needle);
        q.case_sensitive = false;
        q.whole_word = whole;
        let pattern = regex::escape(needle);
        let oracle = regex::Regex::new(&if whole {
            format!(r"(?i)\b{pattern}\b")
        } else {
            format!("(?i){pattern}")
        })
        .unwrap();
        let expected: Vec<_> = oracle.find_iter(&text).map(|m| m.range()).collect();
        for width in [1, 4093, 65536, 65539, 1000000] {
            let (batch, n) = FeatureSearchEngine
                .build_replace_all_batch(
                    &Fixture(&text, width, None),
                    &q,
                    "",
                    &CancellationToken::none(),
                )
                .unwrap();
            assert_eq!(n, expected.len());
            for (edit, want) in batch.edits.iter().zip(&expected) {
                assert_eq!(
                    edit.range.start.0 as usize..edit.range.end.0 as usize,
                    *want
                );
            }
        }
    }
}

#[test]
fn repeated_prefix_and_non_overlapping_edges() {
    let engine = FeatureSearchEngine;
    let token = CancellationToken::none();
    for text in [
        "aaaaabaaaababaaaaba",
        "😀😀a😀😀😀a",
        "\r\n\r\n\r\n",
        "a\0b\0",
        "كسكسك",
    ] {
        for needle in ["aa", "aaab", "😀😀a", "\r\n", "\0", "كسك"] {
            for width in 1..=7 {
                let hits = engine
                    .find_all(&Fixture(text, width, None), &query(needle), &token)
                    .unwrap();
                let starts: Vec<_> = hits.iter().map(|m| m.byte_range.start.0 as usize).collect();
                assert_eq!(
                    starts,
                    text.match_indices(needle)
                        .map(|(at, _)| at)
                        .collect::<Vec<_>>()
                );
            }
        }
    }
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

impl DocumentSnapshotReader for Fixture<'_> {
    fn id(&self) -> DocumentId {
        DocumentId(9)
    }
    fn revision(&self) -> Revision {
        Revision(17)
    }
    fn content_state(&self) -> ContentStateId {
        ContentStateId(1)
    }
    fn byte_len(&self) -> u64 {
        self.0.len() as u64
    }
    fn line_count(&self) -> u32 {
        self.0.replace("\r\n", "\n").split(['\r', '\n']).count() as u32
    }
    fn line_byte_range(&self, line: LineIndex) -> Option<Range<ByteOffset>> {
        let mut start = 0;
        for _ in 0..line.0 {
            let end = start + self.0[start..].find(['\r', '\n'])?;
            start = end
                + if self.0[end..].starts_with("\r\n") {
                    2
                } else {
                    1
                };
        }
        let end = start
            + self.0[start..]
                .find(['\r', '\n'])
                .unwrap_or(self.0.len() - start);
        Some(ByteOffset(start as u64)..ByteOffset(end as u64))
    }
    fn line_ending_at(&self, _: LineIndex) -> Option<LineEndingKind> {
        unreachable!()
    }
    fn read_bytes(&self, _: Range<ByteOffset>, _: &mut Vec<u8>) -> EditorResult<()> {
        panic!("use streamed reads")
    }
    fn visit_utf8_chunks(
        &self,
        r: Range<ByteOffset>,
        visitor: &mut dyn FnMut(&str) -> bool,
    ) -> EditorResult<()> {
        let mut rest = &self.0[r.start.0 as usize..r.end.0 as usize];
        while !rest.is_empty() {
            let i = rest.ceil_char_boundary(self.1.min(rest.len()));
            if !visitor(&rest[..i]) {
                break;
            }
            if let Some(source) = self.2 {
                source.cancel();
            }
            rest = &rest[i..];
        }
        Ok(())
    }
    fn byte_to_line_utf16(&self, p: ByteOffset) -> Option<LineUtf16Pos> {
        let prefix = self.0.get(..p.0 as usize)?;
        let lines = prefix.replace("\r\n", "\n");
        let mut parts = lines.split(['\r', '\n']);
        Some(LineUtf16Pos {
            line: LineIndex(parts.clone().count() as u32 - 1),
            col: LineUtf16Col(units(parts.next_back()?) as u32),
        })
    }
    fn line_utf16_to_byte_biased(&self, _: LineUtf16Pos, _: MoveBias) -> Option<ByteOffset> {
        unreachable!()
    }
    fn byte_to_utf16_doc_offset(&self, p: ByteOffset) -> Option<Utf16Offset> {
        Some(Utf16Offset(units(self.0.get(..p.0 as usize)?) as u64))
    }
    fn utf16_doc_offset_to_byte(&self, _: Utf16Offset) -> Option<ByteOffset> {
        unreachable!()
    }
    fn clamp_to_valid_caret(&self, _: ByteOffset, _: MoveBias) -> ByteOffset {
        panic!("search must preserve scalar boundaries")
    }
    fn line_viewport_slice(&self, _: LineIndex, _: u32, _: usize) -> Option<LineViewportSlice> {
        unreachable!()
    }
}
fn query(p: &str) -> SearchQuery {
    SearchQuery {
        pattern: p.to_owned(),
        mode: SearchMode::PlainText,
        case_sensitive: true,
        whole_word: false,
        wrap_around: false,
        direction: SearchDirection::Forward,
    }
}

#[test]
fn search_cases() {
    let mut count = 0;
    for row in include_str!("search-cases.md")
        .lines()
        .filter(|r| r.starts_with("| `\""))
    {
        let columns: Vec<_> = row.split('`').skip(1).step_by(2).collect();
        let text: String = serde_json::from_str(columns[0]).unwrap();
        let needle: String = serde_json::from_str(columns[1]).unwrap();
        let offsets: Vec<[u64; 2]> = serde_json::from_str(columns[2]).unwrap();
        let ranges: Vec<[u64; 2]> = serde_json::from_str(columns[3]).unwrap();
        let positions: Vec<[[u32; 2]; 2]> = serde_json::from_str(columns[4]).unwrap();
        for width in [1, 2, 7, 65536] {
            let snap = Fixture(&text, width, None);
            let hits = FeatureSearchEngine
                .find_all(&snap, &query(&needle), &CancellationToken::none())
                .unwrap();
            assert_eq!(hits.len(), ranges.len());
            for (i, m) in hits.iter().enumerate() {
                assert_eq!([m.byte_range.start.0, m.byte_range.end.0], ranges[i]);
                assert_eq!([m.line_pos.line.0, m.line_pos.col.0], positions[i][0]);
                assert_eq!(u64::from(m.utf16_len), offsets[i][1] - offsets[i][0]);
                assert_eq!((m.doc_id, m.revision), (snap.id(), snap.revision()));
            }
        }
        count += 1;
    }
    assert_eq!(count, 14)
}

#[test]
fn word_and_case_at_block_edges() {
    let token = CancellationToken::none();
    let mut q = query("kelvin");
    q.whole_word = true;
    q.case_sensitive = false;
    for pad in 65520..65540 {
        let text = format!("{} KELVIN kelvins _Kelvin Kelvin_ KelVin!", "-".repeat(pad));
        let snap = Fixture(&text, 4096, None);
        let hits = FeatureSearchEngine.find_all(&snap, &q, &token).unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].byte_range.start.0, pad as u64 + 1);
        assert_eq!(hits[0].utf16_len, 6);
    }
    let mut arabic = query("علم");
    arabic.whole_word = true;
    let hits = FeatureSearchEngine
        .find_all(&Fixture("علم، معلم علمٌ علم", 1, None), &arabic, &token)
        .unwrap();
    assert_eq!(hits.len(), 2);
}

#[test]
fn navigation_and_wrap() {
    let snap = Fixture("aaaaa", 1, None);
    let mut q = query("aa");
    let find = |q: &SearchQuery, i| {
        FeatureSearchEngine
            .find_next(&snap, q, ByteOffset(i), &CancellationToken::none())
            .unwrap()
            .map(|m| m.byte_range.start.0)
    };
    assert_eq!(find(&q, 1), Some(2));
    assert_eq!(find(&q, 4), None);
    q.wrap_around = true;
    assert_eq!(find(&q, 4), Some(0));
    q.direction = SearchDirection::Backward;
    assert_eq!(find(&q, 0), Some(2));
    assert_eq!(find(&q, 2), Some(0));
}

#[test]
fn atomic_scalar_replacement() {
    for (s, needle, repl, expected) in [
        ("عَلَم", "َ", "", "علم"),
        ("👩🏽‍💻", "🏽", "🏻", "👩🏻‍💻"),
        ("a\r\nb\nc\rd", "\r\n", "\n", "a\nb\nc\rd"),
        ("aaaaa", "aa", "aaa", "aaaaaaa"),
    ] {
        let snap = Fixture(s, 1, None);
        let (batch, n) = FeatureSearchEngine
            .build_replace_all_batch(&snap, &query(needle), repl, &CancellationToken::none())
            .unwrap();
        assert_eq!(
            (batch.doc_id, batch.expected_revision),
            (snap.id(), snap.revision())
        );
        assert_ne!(batch.expected_revision, Revision(18));
        assert!(matches!(
            batch.undo_policy,
            UndoGroupingPolicy::AtomicTransaction(_)
        ));
        assert_eq!(batch.edits.len(), n);
        let mut text = s.to_owned();
        for e in batch.edits.iter().rev() {
            text.replace_range(
                e.range.start.0 as usize..e.range.end.0 as usize,
                &e.replacement,
            );
        }
        assert_eq!(text, expected);
    }
}

#[test]
fn empty_invalid_and_cancelled() {
    let engine = FeatureSearchEngine;
    let token = CancellationToken::none();
    let snap = Fixture("😀", 1, None);
    assert!(
        engine
            .find_all(&Fixture("", 1, None), &query("x"), &token)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        engine.find_all(&snap, &query(""), &token).unwrap_err().kind,
        ErrorKind::InvalidEditRange
    );
    assert!(
        engine
            .find_next(&snap, &query("x"), ByteOffset(2), &token)
            .is_err()
    );
    let source = CancellationSource::new();
    source.cancel();
    assert_eq!(
        engine
            .build_replace_all_batch(&snap, &query("x"), "a", &source.token())
            .unwrap_err()
            .kind,
        ErrorKind::Cancelled
    );
}

#[test]
fn decoded_inputs() {
    let s = "عربي\r\nعربي\nعربي\rعربي";
    let (bytes, _, errors) = encoding_rs::WINDOWS_1256.encode(s);
    assert!(!errors);
    let cp = encoding_rs::WINDOWS_1256.decode(&bytes).0;
    let utf16 = String::from_utf16(&s.encode_utf16().collect::<Vec<_>>()).unwrap();
    for text in [s, &cp, &utf16] {
        let hits = FeatureSearchEngine
            .find_all(
                &Fixture(text, 1, None),
                &query("عربي"),
                &CancellationToken::none(),
            )
            .unwrap();
        assert_eq!(
            hits.iter().map(|m| m.line_pos.line.0).collect::<Vec<_>>(),
            [0, 1, 2, 3]
        );
    }
}

#[test]
fn very_long_line() {
    let s = "a".repeat(10 * 1024 * 1024) + "😀ن";
    let hits = FeatureSearchEngine
        .find_all(
            &Fixture(&s, 65537, None),
            &query("a😀ن"),
            &CancellationToken::none(),
        )
        .unwrap();
    assert_eq!(hits[0].utf16_len, 4);
    assert_eq!(hits[0].line_pos.col.0, 10 * 1024 * 1024 - 1);
}

#[test]
fn catalog_selection() {
    let a = CatalogLocalization::load("System", "ar-JO", None).unwrap();
    let en = CatalogLocalization::load("en-GB", "ar-SA", None).unwrap();
    assert_eq!(a.ui_direction(), UiDirection::Rtl);
    assert_eq!(en.ui_direction(), UiDirection::Ltr);
    assert_eq!(a.active_locale(), "ar-SA");
    assert_eq!(en.active_locale(), "en-US");
    assert_eq!(a.manifest().len(), 86);
    assert_eq!(a.command_key("FileOpen"), Some("menu.file.open"));
    assert_eq!(
        a.format("status.line_col", &[("col", "9"), ("line", "2")]),
        "السطر \u{2068}2\u{2069}، العمود \u{2068}9\u{2069}"
    );
    assert_eq!(a.text("missing.key"), "[missing.key]");
    for (n, want) in [
        (0, "لا توجد نتائج"),
        (1, "نتيجة واحدة"),
        (2, "نتيجتان"),
        (3, "نتائج"),
        (11, "نتيجة"),
        (100, "نتيجة"),
    ] {
        assert!(
            a.format_plural("search.result.count", n, &[])
                .ends_with(want)
        );
    }
    assert_eq!(
        en.format_plural("search.result.count", 1, &[]),
        "\u{2068}1\u{2069} match"
    );
}

#[test]
fn adjacent_overlay_is_validated() {
    let p = std::env::temp_dir().join(format!(
        "catalog-test-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir(&p).unwrap();
    let file = p.join("ar-SA.json");
    std::fs::write(
        &file,
        r#"{"menu.file":"ملف تجريبي","status.zoom":"{wrong}","menu.edit":""}"#,
    )
    .unwrap();
    let a = CatalogLocalization::load("ar", "en-US", Some(&p)).unwrap();
    assert_eq!(a.text("menu.file"), "ملف تجريبي");
    assert_eq!(a.text("menu.edit"), "تحرير");
    assert_eq!(
        a.format("status.zoom", &[("percent", "75")]),
        "\u{2068}75\u{2069}٪"
    );
    std::fs::write(&file, "{").unwrap();
    assert_eq!(
        CatalogLocalization::load("ar", "en-US", Some(&p))
            .unwrap()
            .text("menu.file"),
        "ملف"
    );
    std::fs::remove_file(file).unwrap();
    std::fs::remove_dir(p).unwrap();
}
