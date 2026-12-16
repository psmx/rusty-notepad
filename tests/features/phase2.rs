use super::*;

fn rx(expr: &str, ms: u32) -> SearchQuery {
    SearchQuery {
        mode: SearchMode::Regex { timeout_ms: ms },
        ..query(expr)
    }
}

#[test]
fn regex_compare_whole_reader() {
    for (s, re) in [
        ("", "^$"),
        ("x😀aab", "a*"),
        ("abababa", "aba"),
        ("aaaaa", "aa"),
        ("foo\nbar\r\nx", "(?m)^|$"),
        ("a😀a", ""),
        ("aa😀b", "a.*z|a"),
        ("aa😀b", "a.*z|"),
        ("foo علم عَمّان_22!", "\\b\\w+\\b"),
        ("αβγ β 😀", "\\p{Greek}+"),
        ("aaaxaaa", "a+?"),
        ("ab12cd456", "[a-z]+[0-9]+"),
        ("x\n😀foo", "(?s).+"),
        ("ا1ا2ا3", "ا[0-9]"),
        ("aaaabcd", "a.*d|b"),
        ("aβγ😀", r"\B"),
        ("abc", "a|ab|abc"),
        ("a\r\nb\rc", "(?Rm)^.*$"),
        ("abcxyz", "abc|xyz"),
    ] {
        let expected: Vec<_> = regex::Regex::new(re)
            .unwrap()
            .find_iter(s)
            .map(|m| m.range())
            .collect();
        for width in [1, 4, 64] {
            let got = FeatureSearchEngine
                .find_all(
                    &Fixture(s, width, None),
                    &rx(re, 3000),
                    &CancellationToken::none(),
                )
                .unwrap();
            assert_eq!(
                got.iter()
                    .map(|m| m.byte_range.start.0 as usize..m.byte_range.end.0 as usize)
                    .collect::<Vec<_>>(),
                expected,
                "{re:?} {s:?} width {width}"
            );
            for m in got {
                assert_eq!(
                    m.utf16_len as usize,
                    units(&s[m.byte_range.start.0 as usize..m.byte_range.end.0 as usize])
                );
            }
        }
    }
}
#[test]
fn regex_deadline_and_cancel() {
    let text = "a".repeat(4 * 1024 * 1024);
    let snap = Fixture(&text, 8192, None);
    let token = CancellationToken::none();
    let run = |p, t| {
        FeatureSearchEngine
            .count_matches(&snap, &rx(p, t), &token)
            .unwrap_err()
            .kind
    };
    assert_eq!(run("^", 0), ErrorKind::RegexTimeout);
    assert_eq!(run("(", 3000), ErrorKind::RegexSyntaxError);
    let now = std::time::Instant::now();
    assert_eq!(run("a+z", 5), ErrorKind::RegexTimeout);
    assert!(now.elapsed().as_millis() < 500);
    let cancel = CancellationSource::new();
    assert_eq!(
        FeatureSearchEngine
            .count_matches(
                &Fixture(&text, 16, Some(&cancel)),
                &rx("a+", 3000),
                &cancel.token()
            )
            .unwrap_err()
            .kind,
        ErrorKind::Cancelled
    );
}
#[test]
fn regex_100_mib() {
    let s = ("x".repeat(65535) + "z").repeat(1600);
    assert_eq!(
        FeatureSearchEngine
            .count_matches(
                &Fixture(&s, 65536, None),
                &rx("zx{2,4}", 15000),
                &CancellationToken::none()
            )
            .unwrap(),
        1599
    );
}

use notepad_features::{FeatureSyntaxEngine, WindowsProofing};

fn stamp(kind: JobKind) -> JobStamp {
    JobStamp {
        doc_id: DocumentId(9),
        revision: Revision(17),
        kind,
        job_seq: 3,
    }
}
#[test]
fn lazy_detection_and_packs() {
    let mut engine = FeatureSyntaxEngine::default();
    let t = CancellationToken::none();
    let st = stamp(JobKind::SyntaxHighlight);
    let range = LineIndex(0)..LineIndex(1);
    let s = Fixture("{}", 1, None);
    assert_eq!(
        engine.detect_language(Some("x.TXT"), Some("#!/usr/bin/python")),
        None
    );
    assert!(
        engine
            .highlight_lines(&s, "plaintext", range.clone(), st, &t)
            .unwrap()
            .is_empty()
    );
    assert_eq!(engine.loaded_count(), 0);
    let cases: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("languages.json")).unwrap();
    for case in &cases {
        let id = case["id"].as_str().unwrap();
        let sample = case["sample"].as_str().unwrap();
        let doc = Fixture(sample, 3, None);
        let file = format!("مستند.{}", case["extensions"][0].as_str().unwrap());
        assert_eq!(
            engine.detect_language(Some(&file), None).as_deref(),
            Some(id)
        );
        let style = engine
            .highlight_lines(&doc, id, range.clone(), st, &t)
            .unwrap();
        assert!(!style[0].spans.is_empty(), "{id}");
        assert!(style[0].spans.iter().all(|v| v.utf16_len>0 && (v.utf16_start+v.utf16_len)as usize<=units(sample)));
    }
    assert_eq!(engine.loaded_count(), 17);
    assert_eq!(
        engine
            .detect_language(None, Some("#!/usr/bin/env -S python3 -u"))
            .as_deref(),
        Some("python")
    );
    engine
        .register_pack(r#"{"id":"custom","extensions":["tst"],"keywords":["read"]}"#)
        .unwrap();
    assert_eq!(
        engine.detect_language(Some("x.tst"), None).as_deref(),
        Some("custom")
    );
    assert_eq!(
        engine
            .highlight_lines(&Fixture("read", 1, None), "custom", range, st, &t)
            .unwrap()[0]
            .spans[0]
            .kind,
        TokenKind::Keyword
    );
    assert!(
        engine
            .register_pack(r#"{"id":"bad","extensions":["bad"],"comment":""}"#)
            .is_err()
    );
}
#[test]
fn incremental_and_suspension() {
    let s = Fixture("/* test\nfn x\n*/ fn y\n😀( \")\" /* ) */\n )", 1, None);
    let st = stamp(JobKind::SyntaxHighlight);
    let t = CancellationToken::none();
    let small = FeatureSyntaxEngine::new(1);
    assert!(small.suspended(&s));
    assert!(
        small
            .highlight_lines(&s, "rust", LineIndex(0)..LineIndex(1), st, &t)
            .unwrap()
            .is_empty()
    );
    assert_eq!(small.loaded_count(), 0);
    let e = FeatureSyntaxEngine::default();
    let lines = |a, b| {
        e.highlight_lines(&s, "rust", LineIndex(a)..LineIndex(b), st, &t)
            .unwrap()
    };
    lines(0, 1);
    assert_eq!(lines(1, 2)[0].spans[0].kind, TokenKind::Comment);
    assert_eq!(lines(2, 3)[0].spans[1].kind, TokenKind::Keyword);
    let pos = |line, col| LineUtf16Pos {
        line: LineIndex(line),
        col: LineUtf16Col(col),
    };
    assert_eq!(
        e.matching_bracket(&s, "rust", pos(3, 2), &t).unwrap(),
        Some(pos(4, 1))
    );
    assert_eq!(e.auto_indent("python", "    if x:", "    "), "        ");
    let source = CancellationSource::new();
    source.cancel();
    assert_eq!(
        e.highlight_lines(&s, "rust", LineIndex(0)..LineIndex(1), st, &source.token())
            .unwrap_err()
            .kind,
        ErrorKind::Cancelled
    );
    let old = JobStamp {
        revision: Revision(1),
        ..st
    };
    assert!(matches!(
        e.highlight_lines(&s, "rust", LineIndex(0)..LineIndex(1), old, &t)
            .unwrap_err()
            .kind,
        ErrorKind::StaleRevision { .. }
    ));
}

#[test]
fn writing_has_no_implicit_egress() {
    use notepad_features::{AiProvider, WritingTools};
    struct Never;
    impl AiProvider for Never {
        fn id(&self) -> &str {
            "test"
        }
        fn request(&self, _: &str, _: &CancellationToken) -> EditorResult<String> {
            panic!("provider must never receive text")
        }
    }
    let mut privacy = AppSettings::default().privacy;
    let t = CancellationToken::none();
    let mut tool = WritingTools::default();
    let blocked = |tool: &WritingTools, prefs: &PrivacySettings| {
        assert_eq!(
            tool.request(prefs, "synthetic", &t).unwrap_err().kind,
            ErrorKind::NetworkDisabledOrOffline
        )
    };
    blocked(&tool, &privacy);
    tool.provider = Some(&Never);
    tool.online = true;
    blocked(&tool, &privacy);
    privacy.external_ai_services_enabled = true;
    blocked(&tool, &privacy);
    tool.consented_provider = Some("other");
    blocked(&tool, &privacy);
    tool.consented_provider = Some("test");
    tool.online = false;
    blocked(&tool, &privacy);
    tool.online = true;
    let cancel = CancellationSource::new();
    cancel.cancel();
    assert_eq!(
        tool.request(&privacy, "synthetic", &cancel.token())
            .unwrap_err()
            .kind,
        ErrorKind::Cancelled
    );
}

#[test]
fn markdown_command_and_literal_links() {
    use notepad_features::{FeatureMarkdown, MarkdownEdit};
    let svc = FeatureMarkdown::default();
    let t = CancellationToken::none();
    let input = "عربي";
    let s = Fixture(input, 1, None);
    let selection = SelectionSet {
        primary: Selection {
            anchor: ByteOffset(s.byte_len()),
            active: ByteOffset(0),
        },
    };
    for (command, expected) in [
        (CommandId::MarkdownToggleItalic, "*عربي*"),
        (CommandId::MarkdownToggleBold, "**عربي**"),
        (CommandId::MarkdownToggleStrikethrough, "~~عربي~~"),
        (CommandId::MarkdownApplyHeading(6), "###### عربي"),
        (CommandId::MarkdownToggleList(ListKind::Task), "- [ ] عربي"),
    ] {
        let b = svc
            .format_command(&s, selection.clone(), command, &t)
            .unwrap();
        assert_eq!(b.edits[0].replacement, expected);
        assert_eq!(b.selection_before, selection);
    }
    let link = svc
        .format_selection(
            &s,
            selection,
            MarkdownEdit::Link("https://example.invalid/(a)"),
            &t,
        )
        .unwrap();
    assert_eq!(
        link.edits[0].replacement,
        "[عربي](https://example.invalid/%28a%29)"
    );
    let raw = "# **hello**\r\n- [x] [example](url)";
    let s = Fixture(raw, 1, None);
    let selection = SelectionSet {
        primary: Selection {
            anchor: ByteOffset(0),
            active: ByteOffset(s.byte_len()),
        },
    };
    let batch = svc
        .format_command(&s, selection, CommandId::MarkdownClearFormatting, &t)
        .unwrap();
    assert_eq!(batch.edits[0].replacement, "hello\r\nexample");
}
#[test]
fn regex_unbounded_across_chunks() {
    let text = format!("α{}😀", "ن".repeat(70000));
    let t = CancellationToken::none();
    let doc = Fixture(&text, 37, None);
    let hits = FeatureSearchEngine
        .find_all(&doc, &rx("αن+😀", 10000), &t)
        .unwrap();
    assert_eq!(hits[0].utf16_len, 70003);
    assert_eq!(hits[0].byte_range.end, ByteOffset(doc.byte_len()));
    let s = Fixture("ONE one1 ONE One", 1, None);
    let mut q = rx("on[e]", 3000);
    q.case_sensitive = false;
    q.whole_word = true;
    assert_eq!(FeatureSearchEngine.count_matches(&s, &q, &t).unwrap(), 3);
}
#[test]
fn proofing_dictionary_and_switches() {
    let dir = std::env::temp_dir().join(format!(
        "a3-proof-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir(&dir).unwrap();
    let mut p = WindowsProofing::new(&dir);
    p.set_dictionary_word("Zqxxxxq", true).unwrap();
    assert!(p.contains("zqxxxxq").unwrap());
    assert!(WindowsProofing::new(&dir).contains("Zqxxxxq").unwrap());
    assert!(p.set_dictionary_word("abc\nxyz", true).is_err());
    let s = Fixture("Zqxxxxq", 1, None);
    let run = |p: &WindowsProofing| {
        p.check_lines(
            &s,
            "en-US",
            LineIndex(0)..LineIndex(1),
            stamp(JobKind::SpellCheck),
            &CancellationToken::none(),
        )
    };
    assert!(matches!(
        p.availability("zz-ZZ"),
        SpellCheckAvailability::LanguagePackMissing(_)
    ));
    p.set_dictionary_word("zqxxxxq", false).unwrap();
    assert!(!WindowsProofing::new(&dir).contains("Zqxxxxq").unwrap());
    assert_eq!(p.correction(s.id(), "en-US", "test").unwrap(), None);
    p.exclude_extension(".rs");
    p.configure_document(s.id(), std::path::Path::new("x.RS"), true);
    assert!(run(&p).unwrap().is_empty());
    p.enabled = false;
    assert_eq!(p.availability("en-US"), SpellCheckAvailability::Disabled);
    std::fs::remove_file(dir.join("user_dictionary.txt")).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[cfg(windows)]
#[test]
#[ignore = "Requires an interactive Windows profile with working en-US spell checker"]
fn windows_live_proofing() -> EditorResult<()> {
    let mut p = WindowsProofing::new(
        std::env::temp_dir().join(format!("notepad-live-proof-{}", std::process::id())),
    );
    let s = Fixture("speling", 1, None);
    let run = |p: &WindowsProofing| {
        p.check_lines(
            &s,
            "en-US",
            LineIndex(0)..LineIndex(1),
            stamp(JobKind::SpellCheck),
            &CancellationToken::none(),
        )
    };
    let issues = run(&p)?;
    assert_eq!(issues[0].word, "speling");
    assert!(!p.suggestions("en-US", "speling")?.is_empty());
    p.ignore_all(s.id(), "speling");
    assert!(run(&p)?.is_empty());
    Ok(())
}

#[test]
fn markdown_keeps_source_and_terminators() {
    use notepad_features::{FeatureMarkdown, MarkdownEdit};
    let md = FeatureMarkdown::default();
    let input = "# عنوان\r\n- [x] **Done**\r[link](https://example.invalid)\n```\n**literal**\n```";
    let s = Fixture(input, 3, None);
    let t = CancellationToken::none();
    assert_eq!(
        md.initial_mode(
            std::path::Path::new("notes.TXT"),
            MarkdownViewMode::Formatted
        ),
        MarkdownViewMode::Source
    );
    let source = md.view(&s, MarkdownViewMode::Source, &t).unwrap();
    for mode in [MarkdownViewMode::Formatted, MarkdownViewMode::Preview] {
        let spans = md.view(&s, mode, &t).unwrap();
        assert_eq!(spans[0].kind, "h1");
        assert_eq!(spans[1].plain_text, "Done");
        assert_eq!(spans[2].plain_text, "link");
        assert_eq!(spans[4].plain_text, "**literal**");
        assert_eq!(md.view(&s, MarkdownViewMode::Source, &t).unwrap(), source);
    }
    let text = "a\r\nب\rc\n";
    let s = Fixture(text, 1, None);
    let sel = SelectionSet {
        primary: Selection {
            anchor: ByteOffset(0),
            active: ByteOffset(s.byte_len()),
        },
    };
    let batch = md
        .format_selection(&s, sel, MarkdownEdit::List(ListKind::Numbered), &t)
        .unwrap();
    assert_eq!(batch.expected_revision, s.revision());
    assert_eq!(batch.edits[0].replacement, "1. a\r\n2. ب\r3. c\n");
    assert_eq!(s.0.as_bytes(), text.as_bytes());
    let cancel = CancellationSource::new();
    cancel.cancel();
    assert_eq!(
        md.render_preview(&s, &cancel.token()).unwrap_err().kind,
        ErrorKind::Cancelled
    );
}

#[test]
fn partial_labels_and_fallback() {
    let catalog = CatalogLocalization::load("System", "he-IL", None).unwrap();
    assert_eq!(catalog.text("menu.file"), "קובץ");
    assert_eq!(catalog.ui_direction(), UiDirection::Rtl);
    let root = CatalogLocalization::load("en-US", "ar-SA", None).unwrap();
    for entry in catalog.manifest() {
        let pack = CatalogLocalization::load(&entry.tag, "en-US", None).unwrap();
        if entry.keys_translated == 12 {
            assert_eq!(pack.active_locale(), entry.tag);
            assert_eq!(pack.ui_direction(), entry.direction);
            assert_eq!(
                pack.text("menu.view.zoom_in"),
                root.text("menu.view.zoom_in")
            );
            assert_eq!(
                pack.format_plural("status.char_count", 3, &[]),
                root.format_plural("status.char_count", 3, &[])
            );
        }
        assert!(!pack.text("menu.edit").is_empty());
    }
}

#[test]
fn next_after_empty_and_stale_single_replace() {
    let engine = FeatureSearchEngine;
    let snap = Fixture("😀x", 1, None);
    let mut q = rx("a*", 2000);
    let token = CancellationToken::none();
    let first = engine
        .find_next(&snap, &q, ByteOffset(0), &token)
        .unwrap()
        .unwrap();
    let second = engine
        .find_after(&snap, &q, &first, &token)
        .unwrap()
        .unwrap();
    assert_eq!(second.byte_range, ByteOffset(4)..ByteOffset(4));
    let end = engine
        .find_after(&snap, &q, &second, &token)
        .unwrap()
        .unwrap();
    assert!(
        engine
            .find_after(&snap, &q, &end, &token)
            .unwrap()
            .is_none()
    );
    q.direction = SearchDirection::Backward;
    assert_eq!(
        engine.find_after(&snap, &q, &second, &token).unwrap(),
        Some(first.clone())
    );
    let mut hit = first;
    let batch = engine
        .plan_replace_current(&snap, &hit, "ok", SelectionSet::default())
        .unwrap();
    assert_eq!(batch.edits.len(), 1);
    hit.revision = Revision(99);
    assert!(matches!(
        engine
            .plan_replace_current(&snap, &hit, "ok", SelectionSet::default())
            .unwrap_err()
            .kind,
        ErrorKind::StaleRevision { .. }
    ));
}
