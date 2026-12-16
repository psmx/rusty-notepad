use notepad_core::{CoreEngine, CoreSnapshot, FileSessionStore, IoUpdate, contracts::*};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static NUMBER: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "rusty-a1-{}-{}-{}",
            std::process::id(),
            NUMBER.fetch_add(1, Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn empty() -> (CoreEngine, DocumentId) {
    let mut e = CoreEngine::new();
    let id = e.create_empty(TextEncoding::Utf8, LineEndingKind::Crlf).id;
    (e, id)
}
fn text(s: &CoreSnapshot) -> String {
    let mut b = vec![];
    s.read_bytes(ByteOffset(0)..ByteOffset(s.byte_len()), &mut b)
        .unwrap();
    String::from_utf8(b).unwrap()
}
fn edit(a: usize, b: usize, s: &str) -> TextEdit {
    TextEdit {
        range: ByteOffset(a as u64)..ByteOffset(b as u64),
        replacement: s.into(),
    }
}
fn batch(s: &CoreSnapshot, edits: Vec<TextEdit>) -> EditBatch {
    EditBatch {
        doc_id: s.id(),
        expected_revision: s.revision(),
        edits,
        undo_policy: UndoGroupingPolicy::NewGroup,
        selection_before: SelectionSet::default(),
        selection_after: None,
    }
}
fn apply(e: &mut CoreEngine, id: DocumentId, edits: Vec<TextEdit>) -> EditOutcome {
    e.apply_edit_batch(batch(&e.snapshot(id).unwrap(), edits))
        .unwrap()
}
fn save_as(p: &Path) -> SaveOptions {
    SaveOptions {
        target_path: Some(p.to_owned()),
        ..Default::default()
    }
}
fn open(e: &mut CoreEngine, path: &Path) -> DocumentMetadata {
    e.open_file(path, None, &CancellationToken::none()).unwrap()
}
fn write(e: &mut CoreEngine, id: DocumentId, opt: SaveOptions) -> EditorResult<SaveOutcome> {
    e.save(id, opt, &CancellationToken::none())
}

#[test]
fn byte_roundtrip_matrix() {
    use TextEncoding::*;
    let dir = Temp::new();
    let mut e = CoreEngine::new();
    for (row, s) in [
        "",
        "a\n",
        "ب\r",
        "عَمّان\r\nA\nB\rC",
        "A\r\n\r\n",
        "👨‍👩‍👧‍👦\u{0}文",
    ]
    .into_iter()
    .enumerate()
    {
        for (col, enc) in [Utf8, Utf8Bom, Utf16Le, Utf16Be, CodePage(1256)]
            .into_iter()
            .enumerate()
        {
            let bytes: Vec<_> = match enc {
                Utf8 => s.as_bytes().to_owned(),
                Utf8Bom => [b"\xef\xbb\xbf".as_slice(), s.as_bytes()].concat(),
                Utf16Le | Utf16Be => std::iter::once(0xfeff)
                    .chain(s.encode_utf16())
                    .flat_map(|u| {
                        if enc == Utf16Le {
                            u.to_le_bytes()
                        } else {
                            u.to_be_bytes()
                        }
                    })
                    .collect(),
                _ => {
                    let (b, _, bad) = encoding_rs::WINDOWS_1256.encode(s);
                    if bad {
                        continue;
                    }
                    b.to_vec()
                }
            };
            let p = dir.path(&format!("ملف تجريبي {row} {col}.txt"));
            fs::write(&p, &bytes).unwrap();
            let m = open(&mut e, &p);
            assert_eq!(text(&e.snapshot(m.id).unwrap()), s);
            if enc != CodePage(1256) || !s.is_ascii() {
                assert_eq!(m.encoding, enc)
            }
            assert_eq!(m.has_trailing_newline, s.ends_with(['\r', '\n']));
            assert!(!m.is_dirty());
            let copy = p.with_extension("copy");
            for opts in [
                SaveOptions::default(),
                save_as(&copy),
                SaveOptions::default(),
            ] {
                assert!(matches!(
                    write(&mut e, m.id, opts).unwrap(),
                    SaveOutcome::Saved {
                        atomic_replace: true,
                        ..
                    }
                ));
            }
            assert_eq!(fs::read(p).unwrap(), bytes);
            assert_eq!(fs::read(copy).unwrap(), bytes);
            e.close(m.id).unwrap();
        }
    }
}
#[test]
fn manual_encoding_and_malformed_roundtrip() {
    let dir = Temp::new();
    for (idx, bytes) in [
        b"\xff\xfeA\0\0\xd8".as_slice(),
        b"\xfe\xff\0",
        b"\xef\xbb\xbf\xff",
    ]
    .into_iter()
    .enumerate()
    {
        let p = dir.path(&format!("bad{idx}"));
        fs::write(&p, bytes).unwrap();
        let mut e = CoreEngine::new();
        let m = open(&mut e, &p);
        assert_eq!(m.encoding_confidence, EncodingConfidence::Ambiguous);
        write(&mut e, m.id, SaveOptions::default()).unwrap();
        assert_eq!(fs::read(&p).unwrap(), bytes);
        apply(&mut e, m.id, vec![edit(0, 0, "x")]);
        assert!(matches!(
            write(&mut e, m.id, SaveOptions::default()).unwrap(),
            SaveOutcome::LossyBlocked(_)
        ));
        assert_eq!(fs::read(&p).unwrap(), bytes);
    }
    let p = dir.path("manual");
    fs::write(&p, b"X\0Y\0").unwrap();
    let mut e = CoreEngine::new();
    let m = e
        .open_file(&p, Some(TextEncoding::Utf16Le), &CancellationToken::none())
        .unwrap();
    assert_eq!(text(&e.snapshot(m.id).unwrap()), "XY");
    write(&mut e, m.id, SaveOptions::default()).unwrap();
    assert_eq!(fs::read(p).unwrap(), b"X\0Y\0");
}
#[test]
fn saved_state_branch_and_stale_batch() {
    let dir = Temp::new();
    let (mut e, id) = empty();
    let first = apply(&mut e, id, vec![edit(0, 0, "عَbc😀")]);
    let old = e.snapshot(id).unwrap();
    write(&mut e, id, save_as(&dir.path("doc"))).unwrap();
    let b = batch(&old, vec![edit(0, 4, "X"), edit(5, 6, "Y")]);
    let changed = e.apply_edit_batch(b.clone()).unwrap();
    assert_eq!(text(&e.snapshot(id).unwrap()), "XbY😀");
    let undone = e.undo(id).unwrap().unwrap();
    assert_eq!(undone.new_content_state, first.new_content_state);
    assert!(!undone.is_dirty);
    assert!(matches!(
        e.apply_edit_batch(b).unwrap_err().kind,
        ErrorKind::StaleRevision { .. }
    ));
    assert_eq!(
        e.redo(id).unwrap().unwrap().new_content_state,
        changed.new_content_state
    );
    e.undo(id).unwrap();
    apply(&mut e, id, vec![edit(0, 0, "z")]);
    assert!(e.redo(id).unwrap().is_none());
    e.close(id).unwrap();
    assert!(e.metadata(id).is_err());
    assert_eq!(
        std::thread::spawn(move || text(&old)).join().unwrap(),
        "عَbc😀"
    );
}
#[test]
fn invalid_batches_no_partial_changes() {
    let (mut e, id) = empty();
    apply(&mut e, id, vec![edit(0, 0, "q😀ab")]);
    let before = e.metadata(id).unwrap();
    for edits in [
        vec![edit(0, 1, ""), edit(2, 3, "!")],
        vec![edit(5, 7, ""), edit(6, 6, "")],
        vec![edit(6, 5, "")],
        vec![edit(7, 8, "")],
        vec![edit(6, 7, ""), edit(0, 1, "")],
    ] {
        let b = batch(&e.snapshot(id).unwrap(), edits);
        assert_eq!(
            e.apply_edit_batch(b).unwrap_err().kind,
            ErrorKind::InvalidEditRange
        );
        assert_eq!(e.metadata(id).unwrap(), before);
    }
    assert!(!e.undo(id).unwrap().unwrap().is_dirty);
}
#[test]
fn lossy_requires_consent_and_newlines_are_undoable() {
    let (mut e, id) = empty();
    let dir = Temp::new();
    let p = dir.path("loss");
    let source = "ع😀\nA\r\nB\rZ";
    apply(&mut e, id, vec![edit(0, 0, source)]);
    let mut opts = save_as(&p);
    opts.target_encoding = Some(TextEncoding::CodePage(1256));
    opts.target_line_ending = Some(LineEndingKind::Crlf);
    let SaveOutcome::LossyBlocked(r) = write(&mut e, id, opts.clone()).unwrap() else {
        panic!()
    };
    assert_eq!(r.unrepresentable_count, 1);
    assert_eq!(r.first_samples, ['😀']);
    assert!(!p.exists());
    opts.allow_lossy = true;
    write(&mut e, id, opts).unwrap();
    let converted = "ع?\r\nA\r\nB\r\nZ";
    assert_eq!(text(&e.snapshot(id).unwrap()), converted);
    assert_eq!(
        fs::read(&p).unwrap(),
        encoding_rs::WINDOWS_1256.encode(converted).0.as_ref()
    );
    assert!(e.undo(id).unwrap().unwrap().is_dirty);
    assert_eq!(text(&e.snapshot(id).unwrap()), source);
    assert!(!e.redo(id).unwrap().unwrap().is_dirty);
}
#[test]
fn conflict_delete_force_and_readonly() {
    let dir = Temp::new();
    let p = dir.path("doc");
    fs::write(&p, "one").unwrap();
    let mut e = CoreEngine::new();
    let id = open(&mut e, &p).id;
    apply(&mut e, id, vec![edit(0, 3, "new")]);
    fs::write(&p, "two").unwrap();
    assert_eq!(
        e.refresh_external_state(id, &CancellationToken::none())
            .unwrap(),
        ExternalFileState::ModifiedExternally
    );
    assert_eq!(
        write(&mut e, id, Default::default()).unwrap_err().kind,
        ErrorKind::ExternalConflict
    );
    assert_eq!(fs::read(&p).unwrap(), b"two");
    fs::remove_file(&p).unwrap();
    assert_eq!(
        write(&mut e, id, Default::default()).unwrap_err().kind,
        ErrorKind::ExternalDeleted
    );
    write(
        &mut e,
        id,
        SaveOptions {
            force_overwrite: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(fs::read(&p).unwrap(), b"new");
    let old = p.metadata().unwrap().permissions();
    let mut perm = old.clone();
    perm.set_readonly(true);
    fs::set_permissions(&p, perm).unwrap();
    let m = open(&mut e, &p);
    assert!(m.is_read_only);
    assert_eq!(
        write(&mut e, m.id, Default::default()).unwrap_err().kind,
        ErrorKind::ReadOnlyFile
    );
    let b = batch(&e.snapshot(m.id).unwrap(), vec![edit(0, 0, "q")]);
    assert_eq!(
        e.apply_edit_batch(b).unwrap_err().kind,
        ErrorKind::ReadOnlyFile
    );
    write(&mut e, m.id, save_as(&dir.path("other"))).unwrap();
    fs::set_permissions(&p, old).unwrap();
}
#[test]
fn async_cancellation_and_older_save() {
    let dir = Temp::new();
    let p = dir.path("doc");
    fs::write(&p, "a".repeat(200_000)).unwrap();
    let mut e = CoreEngine::new();
    let source = CancellationSource::new();
    let token = source.token();
    let job = e
        .open_document_async(&p, None, token, move |u| {
            if let IoUpdate::FirstViewportReady(s) = u {
                assert!(s.byte_len() < 200000);
                source.cancel()
            }
        })
        .unwrap();
    assert_eq!(e.finish_open(job).unwrap_err().kind, ErrorKind::Cancelled);
    let job = e
        .open_document_async(&p, None, CancellationToken::none(), |_| {})
        .unwrap();
    let id = e.finish_open(job).unwrap().id;
    let first = apply(&mut e, id, vec![edit(0, 0, "first")]);
    let source = CancellationSource::new();
    let job = e
        .save_document_async(id, Default::default(), source.token(), move |_| {
            source.cancel()
        })
        .unwrap();
    assert_eq!(e.finish_save(job).unwrap_err().kind, ErrorKind::Cancelled);
    assert_eq!(fs::read(&p).unwrap(), vec![b'a'; 200000]);
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
    let job = e
        .save_document_async(id, Default::default(), CancellationToken::none(), |_| {})
        .unwrap();
    apply(&mut e, id, vec![edit(0, 0, "second")]);
    assert!(write(&mut e, id, Default::default()).is_err());
    e.finish_save(job).unwrap();
    let m = e.metadata(id).unwrap();
    assert!(m.is_dirty());
    assert_eq!(m.saved_content_state, Some(first.new_content_state));
    assert!(fs::read(&p).unwrap().starts_with(b"first"));
    assert!(!e.undo(id).unwrap().unwrap().is_dirty);
}
#[test]
fn session_restore_and_privacy() {
    let dir = Temp::new();
    let mut store = FileSessionStore::new(&dir.0);
    let (mut e, id) = empty();
    apply(&mut e, id, vec![edit(0, 0, "aع😀\r\n")]);
    let token = store.save_draft(&e.snapshot(id).unwrap()).unwrap();
    let tab = SessionTabSnapshot {
        path: None,
        draft_file: Some(token.clone()),
        display_name: "مسودة".into(),
        encoding: TextEncoding::Utf16Be,
        doc_mode: DocumentMode::Markdown,
        paragraph_dir: ParagraphDirection::Rtl,
        selection: SelectionSet {
            primary: Selection {
                anchor: ByteOffset(1),
                active: ByteOffset(3),
            },
        },
        scroll_line: LineIndex(1),
        scroll_x_px: 55,
        is_dirty: true,
    };
    let s = SessionSnapshot {
        schema_version: 1,
        windows: vec![SessionWindowSnapshot {
            x: 4,
            y: 5,
            width: 960,
            height: 600,
            maximized: false,
            active_tab: 0,
            tabs: vec![tab],
        }],
    };
    store.save_session(&s).unwrap();
    let restarted = FileSessionStore::new(&dir.0);
    assert_eq!(restarted.load_session().unwrap(), Some(s.clone()));
    assert_eq!(restarted.load_draft(&token).unwrap(), "aع😀\r\n");
    assert!(store.load_draft(Path::new("../outside")).is_err());
    fs::write(dir.path("other"), "keep").unwrap();
    store.set_enabled(false).unwrap();
    store.save_session(&s).unwrap();
    assert!(restarted.load_session().unwrap().is_none());
    assert!(!dir.0.join(token).exists());
    assert!(dir.path("other").exists());
}

#[test]
fn random_edit_undo_redo_differential() {
    let (mut e, id) = empty();
    let mut seed = 565665u64;
    let mut rnd = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as usize
    };
    let mut model = String::new();
    let mut past = vec![];
    let mut future = vec![];
    let mut rev = 0;
    for _ in 0..5000 {
        let prev = model.clone();
        match rnd() % 8 {
            0 | 1 if !past.is_empty() => {
                future.push(prev);
                model = past.pop().unwrap();
                e.undo(id).unwrap().unwrap();
            }
            2 if !future.is_empty() => {
                past.push(prev);
                model = future.pop().unwrap();
                e.redo(id).unwrap().unwrap();
            }
            _ => {
                let i = model.floor_char_boundary(rnd() % (model.len() + 1));
                let z = model.floor_char_boundary((i + rnd() % 14).min(model.len()));
                let s = ["\r", "\n", "\r\n", "🇯🇴", "हिन्दी", "بِ", "a", "👩‍💻", "", "é"][rnd() % 10];
                if i == z && s.is_empty() {
                    continue;
                }
                past.push(prev);
                future.clear();
                model.replace_range(i..z, s);
                apply(&mut e, id, vec![edit(i, z, s)]);
            }
        }
        rev += 1;
        let snap = e.snapshot(id).unwrap();
        assert_eq!(snap.revision(), Revision(rev));
        assert_eq!(text(&snap), model);
        let normalized = model.replace("\r\n", "\n").replace('\r', "\n");
        assert_eq!(snap.line_count() as usize, normalized.split('\n').count());
        let p = model.floor_char_boundary(rnd() % (model.len() + 1));
        let b = ByteOffset(p as u64);
        let u = Utf16Offset(model[..p].encode_utf16().count() as u64);
        assert_eq!(snap.byte_to_utf16_doc_offset(b), Some(u));
        assert_eq!(snap.utf16_doc_offset_to_byte(u), Some(b));
        if model[..p].ends_with('\r') && model[p..].starts_with('\n') {
            assert!(snap.byte_to_line_utf16(b).is_none())
        } else {
            let pos = snap.byte_to_line_utf16(b).unwrap();
            assert_eq!(snap.line_utf16_to_byte(pos), Some(b));
            let r = snap.line_byte_range(pos.line).unwrap();
            assert_eq!(
                &model[r.start.0 as usize..r.end.0 as usize],
                normalized.split('\n').nth(pos.line.0 as usize).unwrap()
            );
        }
    }
}
#[test]
fn oversized_line_and_fragmented_clusters() {
    let (mut e, id) = empty();
    let s = "x".repeat(4092) + "👩🏽‍💻" + &"x".repeat(8192 - 4092 - "👩🏽‍💻".len());
    apply(&mut e, id, vec![edit(0, 0, &s)]);
    let snap = e.snapshot(id).unwrap();
    for i in 4093..4092 + "👩🏽‍💻".len() {
        assert_eq!(
            snap.clamp_to_valid_caret(ByteOffset(i as u64), MoveBias::Backward),
            ByteOffset(4092)
        );
        assert_eq!(
            snap.clamp_to_valid_caret(ByteOffset(i as u64), MoveBias::Forward),
            ByteOffset(4107)
        );
    }
    assert_eq!(
        snap.line_utf16_to_byte_biased(
            LineUtf16Pos {
                line: LineIndex(0),
                col: LineUtf16Col(4093)
            },
            MoveBias::Forward
        ),
        Some(ByteOffset(4096))
    );
    assert!(snap.line_viewport_slice(LineIndex(0), 4092, 14).is_none());
    assert!(snap.line_viewport_slice(LineIndex(0), 0, 0).is_none());
    assert_eq!(
        snap.line_viewport_slice(LineIndex(0), 4093, 15)
            .unwrap()
            .slice_byte_start,
        ByteOffset(4092)
    );
    let big = "سَa👨‍👩‍👧‍👦".repeat(360000);
    apply(&mut e, id, vec![edit(0, s.len(), &big)]);
    let d = e.snapshot(id).unwrap();
    assert_eq!(d.line_count(), 1);
    let v = d
        .line_viewport_slice(LineIndex(0), 4_000_000, usize::MAX)
        .unwrap();
    assert!(v.is_truncated_line);
    assert!(v.slice_byte_end.0 - v.slice_byte_start.0 <= 16384);
    assert_eq!(
        String::from_utf16(&v.utf16_text).unwrap(),
        big[v.slice_byte_start.0 as usize..v.slice_byte_end.0 as usize]
    );
    assert_eq!(
        d.byte_to_line_utf16(v.slice_byte_start).unwrap().col.0,
        v.slice_utf16_start
    );
    let mut seen = 0;
    d.visit_utf8_chunks(ByteOffset(0)..ByteOffset(d.byte_len()), &mut |s| {
        assert!(s.len() <= 4096);
        seen += 1;
        false
    })
    .unwrap();
    assert_eq!(seen, 1);
}
#[test]
fn merge_typing_budget_and_log() {
    let (mut e, id) = empty();
    for i in 0..3 {
        let mut b = batch(&e.snapshot(id).unwrap(), vec![edit(i, i, "x")]);
        b.selection_before.primary = Selection::caret(ByteOffset(i as u64));
        b.undo_policy = UndoGroupingPolicy::MergeTyping;
        e.apply_edit_batch(b).unwrap();
    }
    e.undo(id).unwrap().unwrap();
    assert_eq!(text(&e.snapshot(id).unwrap()), "");
    e.set_undo_budget(1);
    apply(&mut e, id, vec![edit(0, 0, ".LOGGING")]);
    assert!(e.append_log_entry(id, "12:00").unwrap().is_none());
    apply(&mut e, id, vec![edit(4, 8, "")]);
    e.append_log_entry(id, "12:00").unwrap().unwrap();
    assert_eq!(text(&e.snapshot(id).unwrap()), ".LOG\r\n12:00\r\n");
    e.undo(id).unwrap().unwrap();
    assert!(e.undo(id).unwrap().is_none());
}
#[test]
fn interrupted_before_commit_keeps_original() {
    // Exit only a dedicated test subprocess, while its temporary file is partially written.
    const CHILD: &str = "NOTEPAD_CORE_TEST_ABORT_DIR";
    if let Some(dir) = std::env::var_os(CHILD) {
        let p = PathBuf::from(dir).join("interrupt.txt");
        let mut e = CoreEngine::new();
        let id = open(&mut e, &p).id;
        apply(&mut e, id, vec![edit(0, 0, &"x".repeat(256 * 1024))]);
        let job = e
            .save_document_async(id, Default::default(), CancellationToken::none(), |u| {
                if let IoUpdate::Progress(p) = u
                    && p.bytes_done >= 65536
                {
                    std::process::exit(73)
                }
            })
            .unwrap();
        let _ = e.finish_save(job);
        panic!("expected worker exit")
    }
    let dir = Temp::new();
    let p = dir.path("interrupt.txt");
    fs::write(&p, "original").unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "interrupted_before_commit_keeps_original"])
        .env(CHILD, &dir.0)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(73));
    assert_eq!(fs::read(p).unwrap(), b"original");
}

#[test]
fn restore_drafts_clamps_positions_and_protects_disk() {
    let dir = Temp::new();
    let home = dir.path("session");
    let original = dir.path("original");
    fs::write(&original, "old").unwrap();
    let store = FileSessionStore::new(&home);
    let mut e = CoreEngine::new();
    let id = open(&mut e, &original).id;
    apply(&mut e, id, vec![edit(0, 3, "عَ\r\n👩‍💻")]);
    let tab = store
        .capture_tab(
            &e,
            id,
            SelectionSet {
                primary: Selection::caret(ByteOffset(5)),
            },
            LineIndex(999),
            55,
        )
        .unwrap();
    let manifest = SessionSnapshot {
        schema_version: 1,
        windows: vec![SessionWindowSnapshot {
            x: 1,
            y: 2,
            width: 600,
            height: 400,
            maximized: false,
            active_tab: 0,
            tabs: vec![tab.clone()],
        }],
    };
    store.save_session(&manifest).unwrap();
    fs::write(&original, "external").unwrap();
    let restarted = FileSessionStore::new(&home);
    let s = restarted.load_session().unwrap().unwrap();
    let (meta, view) = restarted
        .restore_tab(&mut e, &s.windows[0].tabs[0], &CancellationToken::none())
        .unwrap();
    assert_ne!(meta.id, id);
    assert!(meta.is_dirty());
    assert_eq!(view.selection.primary.active, ByteOffset(6));
    assert_eq!(view.scroll_line, LineIndex(1));
    assert_eq!(view.scroll_x_px, 55);
    assert_eq!(text(&e.snapshot(meta.id).unwrap()), "عَ\r\n👩‍💻");
    assert_eq!(
        write(&mut e, meta.id, Default::default()).unwrap_err().kind,
        ErrorKind::ExternalConflict
    );
    assert_eq!(fs::read(&original).unwrap(), b"external");
    let mut bad = manifest.clone();
    bad.windows[0].tabs[0].draft_file = None;
    assert!(store.save_session(&bad).is_err());
    assert_eq!(store.load_session().unwrap(), Some(manifest));
    store.save_session(&SessionSnapshot::default()).unwrap();
    assert!(!home.join(tab.draft_file.unwrap()).exists());
}
#[test]
fn encoding_chunk_seams_and_cp1256_override() {
    let dir = Temp::new();
    let mut e = CoreEngine::new();
    let source = "a".repeat(65535) + "👨‍👩‍👧‍👦\r\nنص";
    let p = dir.path("utf8");
    fs::write(&p, &source).unwrap();
    let m = open(&mut e, &p);
    assert_eq!(text(&e.snapshot(m.id).unwrap()), source);
    let p = dir.path("le");
    let source = "x".repeat(32766) + "😀\r\nع";
    let bytes: Vec<u8> = std::iter::once(0xfeff)
        .chain(source.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    fs::write(&p, &bytes).unwrap();
    let m = open(&mut e, &p);
    assert_eq!(text(&e.snapshot(m.id).unwrap()), source);
    write(&mut e, m.id, Default::default()).unwrap();
    assert_eq!(fs::read(&p).unwrap(), bytes);
    let p = dir.path("cp");
    let all: Vec<u8> = (0..=255).collect();
    fs::write(&p, &all).unwrap();
    let m = e
        .open_file(
            &p,
            Some(TextEncoding::CodePage(1256)),
            &CancellationToken::none(),
        )
        .unwrap();
    write(&mut e, m.id, Default::default()).unwrap();
    assert_eq!(fs::read(&p).unwrap(), all);
    let mut bytes = vec![b'a'; 65536];
    bytes.push(0xe3);
    fs::write(&p, &bytes).unwrap();
    let m = open(&mut e, &p);
    assert_eq!(m.encoding, TextEncoding::CodePage(1256));
    assert_eq!(m.encoding_confidence, EncodingConfidence::Ambiguous);
    write(&mut e, m.id, Default::default()).unwrap();
    assert_eq!(fs::read(&p).unwrap(), bytes);
}
#[test]
fn no_clobber_pre_cancel_and_job_closed_after_dispatch() {
    let dir = Temp::new();
    let p = dir.path("same");
    fs::write(&p, b"untouched").unwrap();
    let (mut e, id) = empty();
    apply(&mut e, id, vec![edit(0, 0, "private")]);
    assert_eq!(
        write(&mut e, id, save_as(&p)).unwrap_err().kind,
        ErrorKind::ExternalConflict
    );
    let c = CancellationSource::new();
    c.cancel();
    assert_eq!(
        e.open_file(&p, None, &c.token()).unwrap_err().kind,
        ErrorKind::Cancelled
    );
    assert_eq!(
        e.save(
            id,
            SaveOptions {
                force_overwrite: true,
                ..save_as(&p)
            },
            &c.token()
        )
        .unwrap_err()
        .kind,
        ErrorKind::Cancelled
    );
    assert_eq!(fs::read(p).unwrap(), b"untouched");
    let copy = dir.path("late");
    let job = e
        .save_document_async(id, save_as(&copy), CancellationToken::none(), |_| {})
        .unwrap();
    e.close(id).unwrap();
    let next = e.create_empty(TextEncoding::Utf8, LineEndingKind::Lf);
    assert!(matches!(
        e.finish_save(job).unwrap(),
        SaveOutcome::Saved { .. }
    ));
    assert_eq!(fs::read(copy).unwrap(), b"private");
    assert_eq!(e.metadata(next.id).unwrap(), next);
}
#[test]
fn exact_codepoint_replace_and_multiline_atomic() {
    let (mut e, id) = empty();
    let initial = "aعَ👩‍💻\r\n".repeat(750);
    apply(&mut e, id, vec![edit(0, 0, &initial)]);
    let original = e.snapshot(id).unwrap();
    let edits = initial
        .match_indices('َ')
        .map(|(i, s)| edit(i, i + s.len(), "ِ"))
        .collect();
    let mut b = batch(&original, edits);
    b.undo_policy = UndoGroupingPolicy::AtomicTransaction("vowels".into());
    e.apply_edit_batch(b).unwrap();
    assert_eq!(text(&e.snapshot(id).unwrap()), initial.replace('َ', "ِ"));
    e.undo(id).unwrap().unwrap();
    assert_eq!(text(&e.snapshot(id).unwrap()), initial);
    assert_eq!(text(&original), initial);
}

#[test]
fn preview_reload_and_configurable_limits() {
    let dir = Temp::new();
    let p = dir.path("reload");
    fs::write(&p, "A\0B\0").unwrap();
    let mut engine = CoreEngine::new();
    let cancel = CancellationToken::none();
    let m = open(&mut engine, &p);
    let old = engine.snapshot(m.id).unwrap();
    let (snapshot, confidence) =
        CoreEngine::preview_file(&p, Some(TextEncoding::Utf8), &cancel).unwrap();
    assert_eq!(confidence, EncodingConfidence::ManualOverride);
    assert_eq!(text(&snapshot), "A\0B\0");
    let new = engine
        .reload_with_encoding(m.id, TextEncoding::Utf8, &cancel)
        .unwrap();
    assert_eq!(text(&old), "AB");
    assert_eq!(new.revision, Revision(1));
    assert!(!new.is_dirty());
    assert_ne!(m.content_state, new.content_state);
    let mut prefs = AppSettings::default().editor;
    prefs.large_file_guard_mb = 1;
    engine.apply_editor_settings(&prefs);
    apply(&mut engine, m.id, vec![edit(0, 0, &"a".repeat(1 << 20))]);
    assert!(matches!(
        engine.metadata(m.id).unwrap().large_file_guard,
        LargeFileStatus::Active { .. }
    ));
    assert_eq!(
        engine
            .reload_with_encoding(m.id, TextEncoding::Utf16Le, &cancel)
            .unwrap_err()
            .kind,
        ErrorKind::ExternalConflict
    );
    assert!(!engine.undo(m.id).unwrap().unwrap().is_dirty);
    assert_eq!(
        engine.metadata(m.id).unwrap().large_file_guard,
        LargeFileStatus::Inactive
    );
}
#[test]
fn first_preview_once_and_monotonic_progress_on_late_fallback() {
    let dir = Temp::new();
    let p = dir.path("late");
    let mut b = vec![b'a'; 200000];
    b.push(0xe3);
    fs::write(&p, b).unwrap();
    let mut e = CoreEngine::new();
    let (tx, rx) = std::sync::mpsc::channel();
    let job = e
        .open_document_async(&p, None, CancellationToken::none(), move |event| {
            tx.send(event).unwrap()
        })
        .unwrap();
    let m = e.finish_open(job).unwrap();
    assert_eq!(m.encoding, TextEncoding::CodePage(1256));
    let mut first = 0;
    let mut last = 0;
    for event in rx {
        match event {
            IoUpdate::FirstViewportReady(s) => {
                first += 1;
                assert_eq!(s.id(), m.id)
            }
            IoUpdate::Progress(p) => {
                assert!(p.bytes_done >= last);
                last = p.bytes_done;
            }
        }
    }
    assert_eq!((first, last), (1, 200001));
}
#[test]
fn cross_piece_caret_matches_contiguous_reference() {
    use unicode_segmentation::UnicodeSegmentation;
    for cluster in ["عَ", "👩🏽‍💻", "🇯🇴", "שָׁ", "हिन्दी", "👨‍👩‍👧‍👦", "\r\n"]
    {
        for (split, _) in cluster.char_indices().skip(1) {
            let s = "x".repeat(4096 - split) + cluster + &"y".repeat(4096 + split - cluster.len());
            let (mut e, id) = empty();
            apply(&mut e, id, vec![edit(0, 0, &s)]);
            let snap = e.snapshot(id).unwrap();
            let points: Vec<_> = s.grapheme_indices(true).map(|(p, _)| p).collect();
            for i in 4096 - split..=4096 - split + cluster.len() {
                let prev = *points.iter().rfind(|&&x| x <= i).unwrap();
                let next = *points.iter().find(|&&x| x >= i).unwrap();
                assert_eq!(
                    snap.clamp_to_valid_caret(ByteOffset(i as u64), MoveBias::Backward),
                    ByteOffset(prev as u64),
                    "{cluster} {i} split={split}"
                );
                assert_eq!(
                    snap.clamp_to_valid_caret(ByteOffset(i as u64), MoveBias::Forward),
                    ByteOffset(next as u64),
                    "{cluster} {i} split={split}"
                );
            }
        }
    }
}
