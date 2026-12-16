use notepad_contracts::*;
use std::path::Path;

#[test]
fn document_id_and_content_state_invariants() {
    let a = DocumentId::next_unique();
    let b = DocumentId::next_unique();
    assert_ne!(a, DocumentId(0));
    assert!(b.0 > a.0);

    // Dirty tracking across Undo back to saved state & concurrent async save (#013)
    let s0 = ContentStateId::next_unique();
    let s1 = ContentStateId::next_unique();
    let mut meta = DocumentMetadata {
        id: a,
        revision: Revision(0),
        content_state: s0,
        saved_content_state: Some(s0),
        path: Some("note.txt".into()),
        display_name: "note.txt".into(),
        encoding: TextEncoding::Utf8,
        encoding_confidence: EncodingConfidence::ValidUtf8,
        line_ending: LineEndingMode::Crlf,
        has_trailing_newline: true,
        is_read_only: false,
        external_state: ExternalFileState::Clean,
        byte_len: 10,
        line_count: 1,
        doc_mode: DocumentMode::PlainText,
        paragraph_dir: ParagraphDirection::Auto,
        large_file_guard: LargeFileStatus::Inactive,
    };
    assert!(!meta.is_dirty());

    // Edit creates revision 1 and new content state s1
    meta.revision = meta.revision.next();
    meta.content_state = s1;
    assert!(meta.is_dirty());

    // Undo increments revision to 2, restores content state s0 -> clean again!
    meta.revision = meta.revision.next();
    meta.content_state = s0;
    assert!(!meta.is_dirty());
}

#[test]
fn job_gate_rejects_stale_seq_even_before_newer_arrives() {
    let doc = DocumentId::next_unique();
    let mut gate = JobGate::new();
    let j1 = gate.dispatch(doc, Revision(1), JobKind::Search);
    let j2 = gate.dispatch(doc, Revision(1), JobKind::Search);

    // Even at identical revision, j1 must be rejected because j2 was already dispatched (#013)
    assert!(!gate.accept(j1, Some(Revision(1)), true));
    assert!(gate.accept(j2, Some(Revision(1)), true));
    // Older revision rejected when exact revision is required
    assert!(!gate.accept(j2, Some(Revision(2)), true));
    // Closed document rejects everything
    gate.close_document(doc);
    assert!(!gate.accept(j2, Some(Revision(1)), false));
}

#[test]
fn cancellation_and_error_keys() {
    let src = CancellationSource::new();
    let tok = src.token();
    assert!(!tok.is_cancelled());
    src.cancel();
    assert!(tok.is_cancelled());

    let err = EditorError::new(
        ErrorKind::StaleRevision {
            expected: Revision(3),
            actual: Revision(4),
        },
        Some("replace rejected".into()),
    );
    assert_eq!(err.i18n_key, "error.job.stale_revision");
    assert!(err.recoverable);
}

#[test]
fn unicode_control_chars_match_iss_u206a() {
    assert_eq!(UnicodeControlChar::Iss.as_char(), '\u{206A}');
    assert_eq!(UnicodeControlChar::Ass.as_char(), '\u{206B}');
    assert_eq!(UnicodeControlChar::Lrm.as_char(), '\u{200E}');
    assert_eq!(UnicodeControlChar::Rlm.as_char(), '\u{200F}');
    assert_eq!(UnicodeControlChar::Zwj.as_char(), '\u{200D}');
    assert_eq!(UnicodeControlChar::Zwnj.as_char(), '\u{200C}');
}

#[test]
fn localization_arabic_plurals_bidi_and_fallback() {
    assert_eq!(arabic_plural_category(0), PluralCategory::Zero);
    assert_eq!(arabic_plural_category(1), PluralCategory::One);
    assert_eq!(arabic_plural_category(2), PluralCategory::Two);
    assert_eq!(arabic_plural_category(3), PluralCategory::Few);
    assert_eq!(arabic_plural_category(10), PluralCategory::Few);
    assert_eq!(arabic_plural_category(11), PluralCategory::Many);
    assert_eq!(arabic_plural_category(99), PluralCategory::Many);
    assert_eq!(arabic_plural_category(100), PluralCategory::Other);
    assert_eq!(arabic_plural_category(105), PluralCategory::Few);

    let iso = bidi_isolate("C:\\Users\\test\\ملف.txt");
    assert!(iso.starts_with(BIDI_FSI));
    assert!(iso.ends_with(BIDI_PDI));

    assert_eq!(
        locale_fallback_chain("ar-JO"),
        vec!["ar-JO", "ar-SA", "ar", "en-US"]
    );
}

#[test]
fn settings_sanitize_and_profile_resolution() {
    let mut s = AppSettings::default();
    let patch = SettingsPatch {
        font_size_pt: Some(999.0),
        zoom_percent: Some(2),
        ui_language: Some("ar-SA".into()),
        ..Default::default()
    };
    patch.apply_to(&mut s);
    assert_eq!(s.appearance.font_size_pt, 72.0);
    assert_eq!(s.appearance.zoom_percent, 10);
    assert_eq!(s.localization.ui_language, "ar-SA");
    assert!(!s.formatting.auto_convert_txt_to_markdown);
    assert!(!s.privacy.external_ai_services_enabled);

    // JSON roundtrip
    let json = serde_json::to_string(&s).unwrap();
    let parsed: AppSettings = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed, s);

    // Profile resolution priority
    let cli = ProfilePaths::resolve(
        Some(Path::new("C:\\Temp\\prof")),
        Path::new("C:\\App"),
        Path::new("C:\\Users\\u\\AppData\\Local"),
    );
    assert_eq!(cli.root, Path::new("C:\\Temp\\prof"));
    assert!(!cli.is_portable);
}

#[test]
fn diagnostic_ring_buffer_is_bounded() {
    let mut buf = DiagnosticRingBuffer::new(3);
    for i in 0..5 {
        buf.push(DiagnosticEntry {
            timestamp_us: i,
            level: DiagnosticLevel::Info,
            area: "core".into(),
            doc_id: None,
            revision: None,
            code: format!("E{i}"),
        });
    }
    assert_eq!(buf.len(), 3);
    assert_eq!(buf.entries().front().unwrap().timestamp_us, 2);
    assert_eq!(buf.entries().back().unwrap().timestamp_us, 4);
}
