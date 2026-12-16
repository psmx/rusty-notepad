use notepad_core::CoreEngine;
use notepad_features::{
    CatalogLocalization, FeatureMarkdown, FeatureSearchEngine, FeatureSyntaxEngine, MarkdownEdit,
    contracts::*,
};

fn contents(s: &impl DocumentSnapshotReader) -> String {
    let mut out = String::new();
    s.visit_utf8_chunks(ByteOffset(0)..ByteOffset(s.byte_len()), &mut |part| {
        out.push_str(part);
        true
    })
    .unwrap();
    out
}

#[test]
fn production_core_and_features() -> EditorResult<()> {
    let mut core = CoreEngine::new();
    let doc = core.create_empty(TextEncoding::Utf8, LineEndingKind::Crlf);
    let id = doc.id;
    let token = CancellationToken::none();
    let text = "# عَمّان\r\n👩🏽‍💻\n".to_string() + &"a".repeat(65535) + "عَمّان";
    core.apply_edit_batch(EditBatch {
        doc_id: id,
        expected_revision: doc.revision,
        edits: vec![TextEdit {
            range: ByteOffset(0)..ByteOffset(0),
            replacement: text.clone(),
        }],
        undo_policy: UndoGroupingPolicy::NewGroup,
        selection_before: SelectionSet::default(),
        selection_after: None,
    })?;
    let snap = core.snapshot(id)?;
    let query = SearchQuery {
        pattern: "ع.مّان".into(),
        case_sensitive: true,
        whole_word: false,
        wrap_around: false,
        direction: SearchDirection::Forward,
        mode: SearchMode::Regex { timeout_ms: 3000 },
    };
    let engine = FeatureSearchEngine;
    let hits = engine.find_all(&snap, &query, &token)?;
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[1].line_pos.col, LineUtf16Col(65535));
    let (batch, n) = engine.build_replace_all_batch(&snap, &query, "Amman", &token)?;
    assert_eq!(n, 2);
    core.apply_edit_batch(batch.clone())?;
    assert_eq!(contents(&core.snapshot(id)?), text.replace("عَمّان", "Amman"));
    assert!(matches!(
        core.apply_edit_batch(batch).unwrap_err().kind,
        ErrorKind::StaleRevision { .. }
    ));
    core.undo(id)?;
    let snap = core.snapshot(id)?;
    assert_eq!(contents(&snap), text);
    let md = FeatureMarkdown::default();
    assert_eq!(md.render_preview(&snap, &token)?[0].kind, "h1");
    assert_eq!(contents(&core.snapshot(id)?), text);
    let selection = SelectionSet {
        primary: Selection {
            anchor: hits[0].byte_range.start,
            active: hits[0].byte_range.end,
        },
    };
    let batch = md.format_selection(&snap, selection, MarkdownEdit::Bold, &token)?;
    core.apply_edit_batch(batch)?;
    assert!(contents(&core.snapshot(id)?).starts_with("# **عَمّان**"));
    core.undo(id)?;
    assert_eq!(contents(&core.snapshot(id)?), text);
    let syntax = FeatureSyntaxEngine::default();
    let stamp = JobStamp {
        doc_id: id,
        revision: snap.revision(),
        kind: JobKind::SyntaxHighlight,
        job_seq: 1,
    };
    let highlights =
        syntax.highlight_lines(&snap, "markdown", LineIndex(0)..LineIndex(1), stamp, &token)?;
    assert_eq!(highlights[0].spans[0].kind, TokenKind::Heading);
    let newline = SearchQuery {
        pattern: "\n".into(),
        mode: SearchMode::PlainText,
        ..query
    };
    assert_eq!(engine.find_all(&snap, &newline, &token)?.len(), 2);
    Ok(())
}

#[test]
fn public_locale_interface() {
    let system = CatalogLocalization::system_locale();
    assert!(!system.is_empty());
    let ar = CatalogLocalization::new("ar-JO", &system).unwrap();
    assert_eq!(ar.ui_direction(), UiDirection::Rtl);
    assert_eq!(ar.text("menu.file"), "ملف");
}

#[test]
fn mixed_script_caret_and_undo() -> EditorResult<()> {
    let mut core = CoreEngine::new();
    for cluster in ["عَ", "שָׁ", "हिं", "👩🏽‍💻", "🇯🇴", "e\u{301}", "\r\n"]
    {
        let d = core.create_empty(TextEncoding::Utf8, LineEndingKind::Crlf);
        let prefix = "٢٠٢٦، 中国 日本 한국 ";
        let original = format!("{prefix}{cluster}!");
        let mut batch = EditBatch {
            doc_id: d.id,
            expected_revision: d.revision,
            edits: vec![TextEdit {
                range: ByteOffset(0)..ByteOffset(0),
                replacement: original.clone(),
            }],
            undo_policy: UndoGroupingPolicy::NewGroup,
            selection_before: SelectionSet::default(),
            selection_after: None,
        };
        core.apply_edit_batch(batch.clone())?;
        let snapshot = core.snapshot(d.id)?;
        let start = ByteOffset(prefix.len() as u64);
        let end = ByteOffset(start.0 + cluster.len() as u64);
        for byte in start.0 + 1..end.0 {
            assert_eq!(
                snapshot.clamp_to_valid_caret(ByteOffset(byte), MoveBias::Backward),
                start
            );
            assert_eq!(
                snapshot.clamp_to_valid_caret(ByteOffset(byte), MoveBias::Forward),
                end
            );
        }
        let mut copied = vec![];
        snapshot.read_bytes(start..end, &mut copied)?;
        assert_eq!(copied, cluster.as_bytes());
        batch.expected_revision = snapshot.revision();
        batch.edits[0] = TextEdit {
            range: start..end,
            replacement: String::new(),
        };
        core.apply_edit_batch(batch)?;
        assert_eq!(contents(&core.snapshot(d.id)?), format!("{prefix}!"));
        core.undo(d.id)?;
        assert_eq!(contents(&core.snapshot(d.id)?), original);
    }
    Ok(())
}
