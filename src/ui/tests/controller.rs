use notepad_contracts::*;
use notepad_core::CoreEngine;
use notepad_features::{CatalogLocalization, FeatureSearchEngine};
use notepad_ui::{CloseChoice, UiApp};
use std::{fs, path::PathBuf};
type App = UiApp<CoreEngine, CatalogLocalization, FeatureSearchEngine>;
fn app(language: &str) -> App {
    UiApp::new(
        CoreEngine::new(),
        CatalogLocalization::new(language, "en-US").unwrap(),
        FeatureSearchEngine,
        AppSettings::default(),
    )
}
fn dir() -> PathBuf {
    let d = std::env::temp_dir()
        .join("rusty-notepad-test-profile")
        .join(format!(
            "ui-{}-{}",
            std::process::id(),
            DocumentId::next_unique().0
        ));
    fs::create_dir_all(&d).unwrap();
    d
}
fn text(a: &App) -> String {
    let s = a.snapshot().unwrap();
    let mut bytes = vec![];
    s.read_bytes(ByteOffset(0)..ByteOffset(s.byte_len()), &mut bytes)
        .unwrap();
    String::from_utf8(bytes).unwrap()
}
#[test]
fn n02_edit_search_undo_copy() {
    let d = dir();
    let src = d.join("نص أول.txt");
    let copy = d.join("نسخة.txt");
    let original = "عَمّان\r\n👩🏽‍💻 needle\rend\n";
    fs::write(&src, original).unwrap();
    let mut a = app("ar-SA");
    a.open(&src).unwrap();
    a.insert_text("extra ").unwrap();
    let found = a.find("needle", false).unwrap().unwrap();
    assert_eq!(a.selected_text().unwrap(), "needle");
    assert_eq!(found.line_pos.line, LineIndex(1));
    assert!(a.undo().unwrap());
    assert_eq!(text(&a), original);
    assert!(a.redo().unwrap());
    assert!(a.undo().unwrap());
    a.save_as(&copy).unwrap();
    assert_eq!(fs::read(&copy).unwrap(), original.as_bytes());
    let mut again = app("en-US");
    again.open(&copy).unwrap();
    assert_eq!(text(&again), original);
    assert!(again.status().unwrap().contains("UTF-8"));
}
#[test]
fn close_never_discards_after_cancel_or_save_error() {
    let mut a = app("en-US");
    a.insert_text("draft").unwrap();
    let id = a.id();
    assert!(!a.close_tab(CloseChoice::Cancel).unwrap());
    assert!(!a.close_tab(CloseChoice::Save(None)).unwrap());
    let d = dir();
    assert!(
        a.close_tab(CloseChoice::Save(Some(d.join("missing/file.txt"))))
            .is_err()
    );
    assert_eq!(a.id(), id);
    assert_eq!(text(&a), "draft");
    assert!(a.metadata().unwrap().is_dirty());
    let p = d.join("copy.txt");
    assert!(a.close_tab(CloseChoice::Save(Some(p.clone()))).unwrap());
    assert_eq!(fs::read_to_string(p).unwrap(), "draft");
    assert_ne!(a.id(), id);
}
#[test]
fn duplicate_and_log() {
    let d = dir();
    let mut a = app("en-US");
    for name in [".LOGGING", ".LOGFILE", ".LOG "] {
        let p = d.join(format!("File{}.txt", name.trim()));
        fs::write(&p, format!("{name}\n")).unwrap();
        let id = a.open(&p).unwrap();
        assert!(!a.metadata().unwrap().is_dirty());
        assert_eq!(
            a.open(&d.join(p.file_name().unwrap().to_string_lossy().to_uppercase()))
                .unwrap(),
            id
        );
    }
    let log = d.join("log.txt");
    fs::write(&log, ".LOG\r\n").unwrap();
    a.open(&log).unwrap();
    assert!(a.metadata().unwrap().is_dirty());
    assert!(text(&a).len() > 10);
}
#[test]
fn tab_identity_and_cancelled_query() {
    let mut a = app("en-US");
    let id = a.id();
    a.insert_text("abc").unwrap();
    a.new_tab();
    a.insert_text("xyz").unwrap();
    assert!(a.reorder(1, 0));
    assert_eq!(text(&a), "xyz");
    assert!(a.activate(1));
    assert_eq!(a.id(), id);
    let before = a.selection();
    let c = CancellationSource::new();
    c.cancel();
    let q = SearchQuery {
        pattern: "abc".into(),
        mode: SearchMode::PlainText,
        case_sensitive: true,
        whole_word: false,
        wrap_around: true,
        direction: SearchDirection::Forward,
    };
    assert!(a.find_query(&q, &c.token()).is_err());
    assert_eq!(a.selection(), before);
    assert!(a.select(Selection::caret(ByteOffset(99))).is_err());
}
#[test]
fn native_window() {
    for lang in ["en-US", "ar-SA"] {
        let mut a = app(lang);
        a.smoke_window().unwrap();
        a.insert_text("عَمّان 👩🏽‍💻\r\nhello\n").unwrap();
        a.smoke_window().unwrap();
        a.insert_text(&"x".repeat(100_000)).unwrap();
        a.smoke_window().unwrap();
    }
}
#[test]
fn encodings_and_eol() {
    let d = dir();
    for (i, (data, label)) in [
        (vec![0xff, 0xfe, 65, 0, 13, 0, 10, 0], "UTF-16 LE"),
        (vec![0xfe, 0xff, 0, 65, 0, 10], "UTF-16 BE"),
        (vec![0xef, 0xbb, 0xbf, 65, 13], "UTF-8 BOM"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut a = app("en-US");
        let p = d.join(format!("sample{i}"));
        fs::write(&p, &data).unwrap();
        a.open(&p).unwrap();
        assert!(a.status().unwrap().contains(label));
        let copy = d.join(format!("copy{i}"));
        a.save_as(&copy).unwrap();
        assert_eq!(fs::read(copy).unwrap(), data);
    }
    assert_eq!(
        notepad_ui::encoding_name(TextEncoding::CodePage(1256)),
        "Windows-1256"
    );
}
#[test]
fn optional_services_are_inert_in_plain_text() {
    use notepad_features::{FeatureMarkdown, FeatureSyntaxEngine};
    let formatter = FeatureMarkdown::default();
    let mut a = app("en-US")
        .with_syntax(FeatureSyntaxEngine::default())
        .with_markdown(FeatureMarkdown::default())
        .with_formatter(move |s, sel, cmd, c| formatter.format_command(s, sel, cmd, c));
    a.insert_text("hello").unwrap();
    let m = a.metadata().unwrap();
    assert!(a.format_markdown(CommandId::MarkdownToggleBold).is_err());
    assert_eq!(a.metadata().unwrap().revision, m.revision);
    let file = dir().join("sample.md");
    fs::write(&file, "hello").unwrap();
    a.open(&file).unwrap();
    a.select(Selection {
        anchor: ByteOffset(0),
        active: ByteOffset(5),
    })
    .unwrap();
    a.format_markdown(CommandId::MarkdownToggleBold).unwrap();
    assert_eq!(text(&a), "**hello**");
    let before = a.metadata().unwrap().revision;
    assert!(
        !a.markdown_preview(&CancellationToken::none())
            .unwrap()
            .is_empty()
    );
    assert_eq!(a.metadata().unwrap().revision, before);
    a.undo().unwrap();
    assert_eq!(text(&a), "hello");
}
#[test]
fn restore_draft_and_preserve_fresh_session() {
    use notepad_core::FileSessionStore;
    let d = dir();
    let make = || {
        let capture = FileSessionStore::new(&d);
        let restore = FileSessionStore::new(&d);
        app("en-US")
            .with_session_store(FileSessionStore::new(&d))
            .with_recovery(
                move |e, id, s, l, x| capture.capture_tab(e, id, s, l, x),
                move |e, t, c| restore.restore_tab(e, t, c),
            )
    };
    let mut a = make();
    a.insert_text("عَمّان 👩🏽‍💻").unwrap();
    a.new_tab();
    a.insert_text("two").unwrap();
    assert!(a.checkpoint().unwrap());
    let mut b = make();
    let mut cfg = b.settings().clone();
    cfg.tabs_and_session.startup_behavior = StartupBehavior::NewWindow;
    b.apply_settings(cfg);
    assert_eq!(b.restore_session(&CancellationToken::none()).unwrap(), 0);
    let mut b = make();
    let cancel = CancellationSource::new();
    cancel.cancel();
    assert!(b.restore_session(&cancel.token()).is_err());
    assert_eq!(b.tab_count(), 1);
    assert_eq!(b.restore_session(&CancellationToken::none()).unwrap(), 2);
    assert_eq!(text(&b), "two");
    b.activate(0);
    assert_eq!(text(&b), "عَمّان 👩🏽‍💻");
    assert!(b.metadata().unwrap().is_dirty());
    b.clear_session().unwrap();
}

#[test]
fn delayed_open_preserves_edits_and_deduplicates() {
    let mut a = app("en-US");
    let d = dir();
    let path = d.join("sample.txt");
    fs::write(&path, "loaded").unwrap();
    for _ in 0..2 {
        let file = path.clone();
        a.queue_open(path.clone(), move |engine| {
            Some(engine.open_file(&file, None, &CancellationToken::none()))
        });
    }
    a.insert_text("draft").unwrap();
    for _ in 0..2 {
        a.poll_open().unwrap().unwrap();
        assert_eq!(a.tab_count(), 2);
        assert_eq!(text(&a), "loaded");
    }
    assert!(a.poll_open().is_none());
    fs::remove_dir_all(d).unwrap();
}
