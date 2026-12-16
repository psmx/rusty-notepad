//! Exercise production snapshots on synthetic files. See tests/core/README.md.
use notepad_core::{CoreEngine, IoUpdate, contracts::*};
use std::{
    fs::File,
    io::{Read, Write},
    time::Instant,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("case,operation,sample,elapsed_ns");
    for (case, seed) in [
        (
            "mixed",
            include_bytes!("../../../benchmarks/fixtures/mixed.txt"),
        ),
        (
            "single",
            include_bytes!("../../../benchmarks/fixtures/single.txt"),
        ),
    ] {
        let dir = tempfile::tempdir()?;
        let src = dir.path().join("input.txt");
        let dst = dir.path().join("copy.txt");
        let mut f = File::create_new(&src)?;
        for _ in 0..10240 {
            f.write_all(seed)?
        }
        drop(f);
        let mut engine = CoreEngine::new();
        let start = Instant::now();
        let job =
            engine.open_document_async(&src, None, CancellationToken::none(), move |event| {
                if let IoUpdate::FirstViewportReady(s) = event {
                    let first = s.line_viewport_slice(LineIndex(0), 0, 16384).unwrap();
                    assert!(!first.utf16_text.is_empty());
                    println!("{case},first_slice,0,{}", start.elapsed().as_nanos());
                }
            })?;
        let meta = engine.finish_open(job)?;
        println!("{case},full_load,0,{}", start.elapsed().as_nanos());
        assert_eq!(meta.byte_len, 100 << 20);
        let original = engine.snapshot(meta.id)?;
        assert_eq!(
            original.line_count(),
            if case == "mixed" { 409601 } else { 1 }
        );
        let p = ByteOffset(meta.byte_len / 2);
        for i in 0..200 {
            let edit = EditBatch {
                doc_id: meta.id,
                expected_revision: engine.metadata(meta.id)?.revision,
                edits: vec![TextEdit {
                    range: p..p,
                    replacement: "ع😀".into(),
                }],
                undo_policy: UndoGroupingPolicy::NewGroup,
                selection_before: SelectionSet::default(),
                selection_after: None,
            };
            let start = Instant::now();
            engine.apply_edit_batch(edit)?;
            let s = engine.snapshot(meta.id)?;
            let pos = s.byte_to_line_utf16(p).unwrap();
            let slice = s.line_viewport_slice(pos.line, pos.col.0, 16384).unwrap();
            let elapsed = start.elapsed().as_nanos();
            assert!(String::from_utf16(&slice.utf16_text)?.starts_with("ع😀"));
            assert_eq!(s.byte_len(), meta.byte_len + 6);
            println!("{case},edit_and_slice,{i},{elapsed}");
            let undo = Instant::now();
            assert!(!engine.undo(meta.id)?.unwrap().is_dirty);
            println!("{case},undo,{i},{}", undo.elapsed().as_nanos());
        }
        let start = Instant::now();
        engine.save(
            meta.id,
            SaveOptions {
                target_path: Some(dst.clone()),
                ..Default::default()
            },
            &CancellationToken::none(),
        )?;
        println!("{case},save,0,{}", start.elapsed().as_nanos());
        let mut copy = File::open(dst)?;
        let mut bytes = [0; 10240];
        for _ in 0..10240 {
            copy.read_exact(&mut bytes)?;
            assert_eq!(&bytes, seed)
        }
        assert_eq!(copy.read(&mut bytes)?, 0);
        assert_eq!(
            engine.snapshot(meta.id)?.content_state(),
            original.content_state()
        );
    }
    Ok(())
}
