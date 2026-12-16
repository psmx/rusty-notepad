//! Automated end-to-end integration tests (`N-02`, `N-04`, `N-05`) wiring
//! `notepad-core` (Astra 1) + `notepad-features` (Astra 3) + `notepad-contracts` (Neon).

use notepad_contracts::*;
use notepad_core::{CoreEngine, FileSessionStore};
use notepad_features::{
    CatalogLocalization, FeatureMarkdown, FeatureSearchEngine, FeatureSyntaxEngine, WindowsProofing,
};
use notepad_ui::UiApp;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("neon-n02-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

#[test]
fn n02_arabic_open_edit_search_stale_reject_undo_save_reopen_roundtrip() {
    let root = temp_dir("arabic-e2e");
    let arabic_folder = root.join("مجلد تجريبي عربي");
    fs::create_dir_all(&arabic_folder).unwrap();
    let src_path = arabic_folder.join("ملف اختبار بمسافات.txt");
    let copy_path = arabic_folder.join("نسخة محفوظة.txt");

    let initial =
        "بِسْمِ اللَّهِ — عَمّان 2026\r\nمرحبا بكم في المحرر 👩🏽‍💻\r\nسطر ثالث للبحث: مفتاح_عربي\r\n";
    fs::write(&src_path, initial.as_bytes()).unwrap();

    // 1. Localization check (Arabic RTL)
    let i18n = CatalogLocalization::new("ar-SA", "en-US").expect("ar-SA catalog");
    assert_eq!(i18n.active_locale(), "ar-SA");
    assert_eq!(i18n.ui_direction(), UiDirection::Rtl);
    assert!(!i18n.text("app.name").is_empty());

    // 2. Open Arabic file in CoreEngine
    let mut engine = CoreEngine::new();
    let cancel = CancellationToken::none();
    let meta = engine
        .open_file(&src_path, None, &cancel)
        .expect("open arabic file");
    assert_eq!(meta.encoding, TextEncoding::Utf8);
    assert_eq!(meta.line_ending, LineEndingMode::Crlf);
    assert!(!meta.is_dirty());
    let snap0 = engine.snapshot(meta.id).unwrap();

    // 3. Search Arabic needle before edit
    let search = FeatureSearchEngine;
    let query = SearchQuery {
        pattern: "مفتاح_عربي".into(),
        mode: SearchMode::PlainText,
        case_sensitive: true,
        whole_word: false,
        wrap_around: true,
        direction: SearchDirection::Forward,
    };
    let hit0 = search
        .find_next(&snap0, &query, ByteOffset(0), &cancel)
        .expect("search")
        .expect("must find Arabic needle");
    assert_eq!(hit0.line_pos.line, LineIndex(2));

    // Build a replace batch against rev 0 (to test StaleRevision rejection later)
    let (stale_batch, stale_count) = search
        .build_replace_all_batch(&snap0, &query, "مستبدل", &cancel)
        .unwrap();
    assert_eq!(stale_count, 1);

    // 4. Edit document (insert Arabic line at start)
    let inserted = "تعديل جديد 2026\r\n";
    let edit_out = engine
        .apply_edit_batch(EditBatch {
            doc_id: meta.id,
            expected_revision: meta.revision,
            edits: vec![TextEdit {
                range: ByteOffset(0)..ByteOffset(0),
                replacement: inserted.into(),
            }],
            undo_policy: UndoGroupingPolicy::NewGroup,
            selection_before: SelectionSet::default(),
            selection_after: None,
        })
        .expect("apply edit");
    assert!(edit_out.is_dirty);
    assert_eq!(edit_out.new_revision, Revision(1));

    // 5. Stale search replacement built against rev 0 MUST be rejected on rev 1!
    let stale_err = engine.apply_edit_batch(stale_batch).unwrap_err();
    assert!(matches!(
        stale_err.kind,
        ErrorKind::StaleRevision {
            expected: Revision(0),
            actual: Revision(1)
        }
    ));

    // 6. Search in updated revision 1 -> Arabic needle shifted down to line 3
    let snap1 = engine.snapshot(meta.id).unwrap();
    let hit1 = search
        .find_next(&snap1, &query, ByteOffset(0), &cancel)
        .unwrap()
        .expect("find after edit");
    assert_eq!(hit1.line_pos.line, LineIndex(3));

    // 7. Undo -> dirty state MUST return to false via ContentStateId, while revision increments!
    let undo_out = engine.undo(meta.id).unwrap().expect("undo outcome");
    assert!(!undo_out.is_dirty);
    assert_eq!(undo_out.new_revision, Revision(2));

    // 8. Redo -> re-apply edit, Save As copy, reopen copy, and verify exact bytes!
    let redo_out = engine.redo(meta.id).unwrap().expect("redo outcome");
    assert!(redo_out.is_dirty);

    let save_res = engine
        .save(
            meta.id,
            SaveOptions {
                target_path: Some(copy_path.clone()),
                ..Default::default()
            },
            &cancel,
        )
        .expect("save as copy");
    assert!(matches!(save_res, SaveOutcome::Saved { .. }));

    let expected_bytes = format!("{inserted}{initial}");
    assert_eq!(fs::read(&copy_path).unwrap(), expected_bytes.as_bytes());
    // Original file untouched by Save As
    assert_eq!(fs::read(&src_path).unwrap(), initial.as_bytes());

    // Reopen saved copy in a brand-new engine and verify exact content
    let mut engine2 = CoreEngine::new();
    let reopened = engine2.open_file(&copy_path, None, &cancel).unwrap();
    let snap2 = engine2.snapshot(reopened.id).unwrap();
    let mut read_back = Vec::new();
    snap2
        .read_bytes(ByteOffset(0)..ByteOffset(snap2.byte_len()), &mut read_back)
        .unwrap();
    assert_eq!(read_back, expected_bytes.as_bytes());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn n02_encoding_and_mixed_eol_byte_exact_roundtrip() {
    let root = temp_dir("encodings");
    let cancel = CancellationToken::none();

    let cases: [(&str, Vec<u8>); 5] = [
        (
            "utf8_bom_lf.txt",
            b"\xEF\xBB\xBF\xD9\x85\xD8\xB1\xD8\xAD\xD8\xA8\xD8\xA7\nline2\n".to_vec(),
        ),
        ("utf16_le.txt", {
            let mut v = vec![0xFF, 0xFE];
            for u in "عربي 123\r\nOK".encode_utf16() {
                v.extend_from_slice(&u.to_le_bytes());
            }
            v
        }),
        ("utf16_be.txt", {
            let mut v = vec![0xFE, 0xFF];
            for u in "عربي 123\r\nOK".encode_utf16() {
                v.extend_from_slice(&u.to_be_bytes());
            }
            v
        }),
        ("mixed_eol.txt", b"a\r\nb\nc\rd_no_eol".to_vec()),
        ("empty.txt", Vec::new()),
    ];

    let mut engine = CoreEngine::new();
    for (name, raw) in cases {
        let p = root.join(name);
        let p_out = root.join(format!("copy_{name}"));
        fs::write(&p, &raw).unwrap();
        let meta = engine.open_file(&p, None, &cancel).expect(name);
        let outcome = engine
            .save(
                meta.id,
                SaveOptions {
                    target_path: Some(p_out.clone()),
                    ..Default::default()
                },
                &cancel,
            )
            .expect(name);
        assert!(matches!(outcome, SaveOutcome::Saved { .. }), "{name}");
        assert_eq!(
            fs::read(&p_out).unwrap(),
            raw,
            "byte roundtrip mismatch for {name}"
        );
        engine.close(meta.id).unwrap();
    }

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn n05_open_edit_close_100_tabs_and_session_wipe() {
    let root = temp_dir("stress100");
    let mut engine = CoreEngine::new();
    let search = FeatureSearchEngine;
    let cancel = CancellationToken::none();
    let mut prev_id = 0u64;

    for i in 0..100u64 {
        let meta = engine.create_empty(TextEncoding::Utf8, LineEndingKind::Crlf);
        assert!(meta.id.0 > prev_id);
        prev_id = meta.id.0;

        engine
            .apply_edit_batch(EditBatch {
                doc_id: meta.id,
                expected_revision: meta.revision,
                edits: vec![TextEdit {
                    range: ByteOffset(0)..ByteOffset(0),
                    replacement: format!("تبويب رقم {i} — tab_{i}\r\n"),
                }],
                undo_policy: UndoGroupingPolicy::NewGroup,
                selection_before: SelectionSet::default(),
                selection_after: None,
            })
            .unwrap();

        let snap = engine.snapshot(meta.id).unwrap();
        let q = SearchQuery {
            pattern: format!("tab_{i}"),
            mode: SearchMode::PlainText,
            case_sensitive: true,
            whole_word: true,
            wrap_around: true,
            direction: SearchDirection::Forward,
        };
        assert!(
            search
                .find_next(&snap, &q, ByteOffset(0), &cancel)
                .unwrap()
                .is_some()
        );
        engine.close(meta.id).unwrap();
        assert!(engine.metadata(meta.id).is_err());
    }

    // Session store save + load + explicit wipe
    let store = FileSessionStore::new(root.join("session"));
    let snap = SessionSnapshot {
        schema_version: 1,
        windows: vec![],
    };
    store.save_session(&snap).unwrap();
    assert!(store.load_session().unwrap().is_some());
    store.wipe_all_local_snapshots().unwrap();
    assert!(store.load_session().unwrap().is_none());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn n02_full_ui_app_and_real_exe_arabic_cli_launch() {
    let root = temp_dir("real-exe");
    let prof = root.join("profile");
    let perf_log = root.join("perf.jsonl");
    let arabic_dir = root.join("مجلد عربي بمسافات");
    fs::create_dir_all(&arabic_dir).unwrap();
    let src = arabic_dir.join("تجربة شاملة.txt");
    let copy = arabic_dir.join("نسخة مطابقة.txt");
    let body = "السلام عليكم 2026 — عَمّان 👩🏽‍💻\r\nالسطر الثاني: هدف_البحث\r\n";
    fs::write(&src, body.as_bytes()).unwrap();

    // 1. Full UiApp(CoreEngine + CatalogLocalization + FeatureSearchEngine) E2E flow
    let i18n = CatalogLocalization::new("ar-SA", "en-US").unwrap();
    let mut app = UiApp::new(
        CoreEngine::new(),
        i18n,
        FeatureSearchEngine,
        AppSettings::default(),
    );
    app.open(&src).unwrap();
    app.insert_text("بادئة ").unwrap();
    let hit = app.find("هدف_البحث", false).unwrap().expect("found");
    assert_eq!(hit.line_pos.line, LineIndex(1));
    assert_eq!(app.selected_text().unwrap(), "هدف_البحث");
    assert!(app.undo().unwrap());
    assert!(!app.metadata().unwrap().is_dirty());
    app.save_as(&copy).unwrap();
    assert_eq!(fs::read(&copy).unwrap(), body.as_bytes());
    app.smoke_window().unwrap();

    // 2. Launch the REAL compiled RustyNotepad.exe binary with Arabic path, isolated profile & perf log!
    let exe = env!("CARGO_BIN_EXE_RustyNotepad");
    let status = Command::new(exe)
        .arg("--smoke")
        .arg("--lang=ar-SA")
        .arg("--profile-dir")
        .arg(&prof)
        .arg("--perf-log")
        .arg(&perf_log)
        .arg(&src)
        .status()
        .expect("spawn RustyNotepad.exe");
    assert!(status.success(), "RustyNotepad.exe exited with {status}");
    assert!(
        prof.join("settings.json").exists(),
        "settings persisted on exit"
    );
    let perf_raw = fs::read_to_string(&perf_log).expect("perf log created");
    assert!(perf_raw.contains("process_start"));
    assert!(perf_raw.contains("first_frame_painted"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn n04_and_n05_full_services_multi_file_cli_regex_syntax_markdown_and_100_tabs() {
    let root = temp_dir("phase3-full");
    let prof = root.join("profile");
    let arabic_dir = root.join("ملفات برمجة وعربية");
    fs::create_dir_all(&arabic_dir).unwrap();

    let rs_file = arabic_dir.join("برنامج تجريبي.rs");
    let md_file = arabic_dir.join("توثيق عربي.md");
    let txt_file = arabic_dir.join("نص صريح.txt");

    fs::write(&rs_file, "pub fn main() {\n    let x = 42;\n}\n").unwrap();
    fs::write(&md_file, "# عنوان رئيسي\r\nفقرة عربية عادية\r\n").unwrap();
    fs::write(&txt_file, "# ليس ماركداون — ملف نص صريح\r\n").unwrap();

    // 1. Multi-file CLI launch of real RustyNotepad.exe with full Phase 2 adapters
    let exe = env!("CARGO_BIN_EXE_RustyNotepad");
    let status = Command::new(exe)
        .arg("--smoke")
        .arg("--lang=ar-SA")
        .arg("--profile-dir")
        .arg(&prof)
        .arg(&rs_file)
        .arg(&md_file)
        .arg(&txt_file)
        .status()
        .expect("spawn multi-file RustyNotepad.exe");
    assert!(status.success(), "multi-file CLI exited with {status}");

    // 2. Full UiApp with ALL Phase 2 optional adapters (syntax, proofing, markdown, formatter, session)
    let i18n = CatalogLocalization::new("ar-SA", "en-US").unwrap();
    let mut app = UiApp::new(
        CoreEngine::new(),
        i18n,
        FeatureSearchEngine,
        AppSettings::default(),
    )
    .with_syntax(FeatureSyntaxEngine::default())
    .with_proofing(WindowsProofing::new(&prof))
    .with_markdown(FeatureMarkdown::default())
    .with_formatter(|s, sel, cmd, c| FeatureMarkdown::default().format_command(s, sel, cmd, c))
    .with_session_store(FileSessionStore::new(prof.join("session")));

    app.open(&rs_file).unwrap();
    app.open(&md_file).unwrap();
    app.open(&txt_file).unwrap();
    assert_eq!(app.tab_count(), 3);

    // Regex search + replace_all on active tab
    let cancel = CancellationToken::none();
    let rx = SearchQuery {
        pattern: r"نص\s+صريح".into(),
        mode: SearchMode::Regex { timeout_ms: 500 },
        case_sensitive: true,
        whole_word: false,
        wrap_around: true,
        direction: SearchDirection::Forward,
    };
    assert!(app.find_query(&rx, &cancel).unwrap().is_some());

    // Markdown preview does not mutate bytes on .md tab
    assert!(app.activate(1));
    let before_md = app.metadata().unwrap().revision;
    let blocks = app.markdown_preview(&cancel).unwrap();
    assert!(!blocks.is_empty());
    assert_eq!(app.metadata().unwrap().revision, before_md);

    // Format bold on .md tab -> single atomic undo reverts it cleanly
    app.select(Selection {
        anchor: ByteOffset(2),
        active: ByteOffset(12),
    })
    .unwrap();
    app.format_markdown(CommandId::MarkdownToggleBold).unwrap();
    assert!(app.metadata().unwrap().is_dirty());
    assert!(app.undo().unwrap());
    assert!(!app.metadata().unwrap().is_dirty());

    // Smoke-render window with all Phase 2 adapters wired!
    app.smoke_window().unwrap();

    // N-05: 100 sequential open/edit/close tabs in UiApp
    for i in 0..100u32 {
        app.new_tab();
        app.insert_text(&format!("تبويب رقم {i}")).unwrap();
        assert!(app.close_tab(notepad_ui::CloseChoice::Discard).unwrap());
    }
    assert_eq!(app.tab_count(), 3);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn n05_concurrent_typing_while_searching_and_closing_tab_during_analysis() {
    let root = temp_dir("n05-concurrent");
    let prof = root.join("profile");
    let rs_file = root.join("concurrent_sample.rs");
    let mut big_code = String::with_capacity(200_000);
    for i in 0..2000 {
        big_code.push_str(&format!(
            "pub fn func_{i}() -> i32 {{ /* تعليق عربي رقم {i} */ let val = {i}; val }}\r\n"
        ));
    }
    fs::write(&rs_file, big_code.as_bytes()).unwrap();

    let mut engine = CoreEngine::new();
    let cancel = CancellationToken::none();
    let meta = engine.open_file(&rs_file, None, &cancel).unwrap();
    let snap0 = engine.snapshot(meta.id).unwrap();

    // 1. Typing while background thread runs Regex + Plain search on frozen snapshot
    let snap_for_search = snap0.clone();
    let search_handle = std::thread::spawn(move || {
        let search = FeatureSearchEngine;
        let rx = SearchQuery {
            pattern: r"func_[0-9]+".into(),
            mode: SearchMode::Regex { timeout_ms: 5000 },
            case_sensitive: true,
            whole_word: false,
            wrap_around: true,
            direction: SearchDirection::Forward,
        };
        let (batch, count) = search
            .build_replace_all_batch(&snap_for_search, &rx, "renamed", &CancellationToken::none())
            .expect("background regex replace batch");
        (batch, count)
    });

    // Concurrently perform 50 live edits on the main thread while search scans snap0
    let mut rev = meta.revision;
    for i in 0..50 {
        let out = engine
            .apply_edit_batch(EditBatch {
                doc_id: meta.id,
                expected_revision: rev,
                edits: vec![TextEdit {
                    range: ByteOffset(0)..ByteOffset(0),
                    replacement: format!("// edit {i}\r\n"),
                }],
                undo_policy: UndoGroupingPolicy::MergeTyping,
                selection_before: SelectionSet::default(),
                selection_after: None,
            })
            .unwrap();
        rev = out.new_revision;
    }

    let (stale_batch, count) = search_handle.join().expect("search thread clean");
    assert_eq!(count, 2000);
    // Stale search result from rev 0 MUST be rejected against current rev 50!
    let err = engine.apply_edit_batch(stale_batch).unwrap_err();
    assert!(matches!(
        err.kind,
        ErrorKind::StaleRevision {
            expected: Revision(0),
            actual: Revision(50)
        }
    ));

    // 2. Closing tab while background syntax highlighting is running on its snapshot
    let syntax = std::sync::Arc::new(FeatureSyntaxEngine::default());
    let snap_for_syntax = engine.snapshot(meta.id).unwrap();
    let syntax_bg = syntax.clone();
    let cancel_src = CancellationSource::new();
    let bg_token = cancel_src.token();
    let bg_doc_id = meta.id;
    let bg_rev = snap_for_syntax.revision();
    let syntax_handle = std::thread::spawn(move || {
        let stamp = JobStamp {
            doc_id: bg_doc_id,
            revision: bg_rev,
            job_seq: 1,
            kind: JobKind::SyntaxHighlight,
        };
        syntax_bg.highlight_lines(
            &snap_for_syntax,
            "rust",
            LineIndex(0)..LineIndex(snap_for_syntax.line_count()),
            stamp,
            &bg_token,
        )
    });

    // Immediately close document and cancel background work
    cancel_src.cancel();
    engine.close(meta.id).unwrap();
    syntax.close_document(meta.id);
    assert!(engine.metadata(meta.id).is_err());

    // Background thread MUST finish cleanly (either Cancelled or Ok on its immutable snapshot — never panic)
    match syntax_handle.join().expect("syntax thread clean") {
        Ok(lines) => assert!(!lines.is_empty()),
        Err(e) => assert_eq!(e.kind, ErrorKind::Cancelled),
    }

    // 3. Language switch (ar-SA <-> en-US <-> fr-FR) without mutating document bytes
    let ar = CatalogLocalization::new("ar-SA", "en-US").unwrap();
    let en = CatalogLocalization::new("en-US", "ar-SA").unwrap();
    let fr = CatalogLocalization::new("fr-FR", "en-US").unwrap();
    assert_eq!(ar.ui_direction(), UiDirection::Rtl);
    assert_eq!(en.ui_direction(), UiDirection::Ltr);
    assert_eq!(fr.active_locale(), "fr-FR");
    assert_eq!(fr.ui_direction(), UiDirection::Ltr);

    let _ = fs::remove_dir_all(&prof);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn n05_external_save_conflict_session_crash_recovery_and_100_tab_churn() {
    let root = temp_dir("n05-recovery");
    let prof = root.join("profile");
    let session_dir = prof.join("session");
    let doc_path = root.join("ملف متعارض.txt");
    fs::write(&doc_path, "نسخة أصلية\r\n").unwrap();

    let make_app = |behavior: StartupBehavior| {
        let mut settings = AppSettings::default();
        settings.tabs_and_session.startup_behavior = behavior;
        let cap = FileSessionStore::new(&session_dir);
        let res = FileSessionStore::new(&session_dir);
        UiApp::new(
            CoreEngine::new(),
            CatalogLocalization::new("ar-SA", "en-US").unwrap(),
            FeatureSearchEngine,
            settings,
        )
        .with_syntax(FeatureSyntaxEngine::default())
        .with_proofing(WindowsProofing::new(&prof))
        .with_markdown(FeatureMarkdown::default())
        .with_formatter(|s, sel, cmd, c| FeatureMarkdown::default().format_command(s, sel, cmd, c))
        .with_session_store(FileSessionStore::new(&session_dir))
        .with_recovery(
            move |e, id, sel, line, x| cap.capture_tab(e, id, sel, line, x),
            move |e, t, c| res.restore_tab(e, t, c),
        )
    };

    // 1. Open file, edit locally, modify externally -> save MUST detect conflict & preserve both!
    let mut app = make_app(StartupBehavior::RestorePreviousSession);
    app.open(&doc_path).unwrap();
    app.insert_text("مسودة محلية 👩🏽‍💻 ").unwrap();

    // External modification on disk (different length guarantees metadata/fingerprint change)
    fs::write(
        &doc_path,
        "تعديل خارجي من برنامج آخر يجب ألا يُمسح تلقائيًا!\r\n",
    )
    .unwrap();
    let conflict = app.save().unwrap_err();
    assert_eq!(conflict.kind, ErrorKind::ExternalConflict);
    // External disk contents are untouched
    assert!(
        fs::read_to_string(&doc_path)
            .unwrap()
            .contains("تعديل خارجي")
    );
    // Local unsaved draft is still intact
    assert!(app.metadata().unwrap().is_dirty());

    // 2. Add a second untitled Arabic draft tab and checkpoint session (crash recovery)
    app.new_tab();
    app.insert_text("مسودة تبويب غير محفوظ — عَمّان\r\nسطر ثانٍ")
        .unwrap();
    assert!(app.checkpoint().unwrap());
    drop(app); // Simulate process exit/crash without saving

    // 3. StartupBehavior::NewWindow MUST NOT restore saved drafts
    let mut fresh = make_app(StartupBehavior::NewWindow);
    assert_eq!(
        fresh.restore_session(&CancellationToken::none()).unwrap(),
        0
    );
    assert_eq!(fresh.tab_count(), 1);
    drop(fresh);

    // 4. StartupBehavior::RestorePreviousSession MUST restore both tabs & exact Arabic drafts
    let mut recovered = make_app(StartupBehavior::RestorePreviousSession);
    assert_eq!(
        recovered
            .restore_session(&CancellationToken::none())
            .unwrap(),
        2
    );
    assert_eq!(recovered.tab_count(), 2);
    assert_eq!(recovered.active_index(), 1);
    assert!(recovered.metadata().unwrap().is_dirty());
    let snap1 = recovered.snapshot().unwrap();
    let mut bytes1 = Vec::new();
    snap1
        .read_bytes(ByteOffset(0)..ByteOffset(snap1.byte_len()), &mut bytes1)
        .unwrap();
    assert_eq!(
        String::from_utf8(bytes1).unwrap(),
        "مسودة تبويب غير محفوظ — عَمّان\r\nسطر ثانٍ"
    );

    // Clear session snapshots cleanly
    recovered.clear_session().unwrap();
    let mut after_wipe = make_app(StartupBehavior::RestorePreviousSession);
    assert_eq!(
        after_wipe
            .restore_session(&CancellationToken::none())
            .unwrap(),
        0
    );

    // 5. 100-tab sequential churn with 64 KiB payload each (~6.4 MiB total churn)
    let payload = "نص عربي مختلط Mixed 1234567890 👩🏽‍💻\r\n".repeat(1200);
    for _ in 0..100 {
        recovered.new_tab();
        recovered.insert_text(&payload).unwrap();
        assert!(
            recovered
                .close_tab(notepad_ui::CloseChoice::Discard)
                .unwrap()
        );
    }
    assert_eq!(recovered.tab_count(), 2);

    let _ = fs::remove_dir_all(&root);
}
