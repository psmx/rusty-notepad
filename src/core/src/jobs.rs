use super::*;
use std::thread::{self, JoinHandle};

/// Notifications run on the worker. Queue them for the UI. A preview is provisional
/// until finish_open succeeds (a late invalid UTF-8 byte may trigger re-decoding).
#[derive(Clone, Debug)]
pub enum IoUpdate {
    FirstViewportReady(CoreSnapshot),
    Progress(ProgressEvent),
}
pub struct OpenJob {
    id: DocumentId,
    state: ContentStateId,
    path: PathBuf,
    worker: JoinHandle<EditorResult<Loaded>>,
}
impl OpenJob {
    pub fn is_finished(&self) -> bool {
        self.worker.is_finished()
    }
    pub fn id(&self) -> DocumentId {
        self.id
    }
}
pub struct SaveJob {
    id: DocumentId,
    worker: JoinHandle<EditorResult<Completion>>,
    // Block a second save until the first completion is consumed.
    _guard: Arc<()>,
}
impl SaveJob {
    pub fn is_finished(&self) -> bool {
        self.worker.is_finished()
    }
    pub fn id(&self) -> DocumentId {
        self.id
    }
}
fn report(
    stamp: JobStamp,
    state: ContentStateId,
    mut send: impl FnMut(IoUpdate),
) -> impl FnMut(u64, u64, Option<Rope>) {
    move |done, total, first| {
        if let Some(root) = first {
            send(IoUpdate::FirstViewportReady(CoreSnapshot {
                id: stamp.doc_id,
                state,
                revision: stamp.revision,
                root,
            }))
        }
        send(IoUpdate::Progress(ProgressEvent {
            stamp,
            bytes_done: done,
            total_bytes: Some(total),
        }));
    }
}
static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
fn stamp(doc_id: DocumentId, revision: Revision, kind: JobKind) -> JobStamp {
    JobStamp {
        doc_id,
        revision,
        kind,
        job_seq: SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
    }
}
pub(super) struct Plan {
    snap: CoreSnapshot,
    path: PathBuf,
    source: Format,
    expected: Option<Fingerprint>,
    opts: SaveOptions,
    _guard: Arc<()>,
}
pub(super) struct Completion {
    outcome: SaveOutcome,
    commit: Option<(
        Fingerprint,
        codec::Prepared,
        ContentStateId,
        Option<LineEndingKind>,
    )>,
}
impl Plan {
    pub(super) fn new(doc: &mut Document, opts: SaveOptions) -> EditorResult<Self> {
        if Arc::strong_count(&doc.save_guard) > 1 {
            return Err(err(ErrorKind::ExternalConflict));
        }
        let target = opts
            .target_path
            .as_ref()
            .or(doc.meta.path.as_ref())
            .ok_or_else(|| err(ErrorKind::FileNotFound))?;
        let path = disk::absolute(target)?;
        let same = doc.meta.path.as_ref() == Some(&path);
        if same && doc.meta.is_read_only {
            return Err(err(ErrorKind::ReadOnlyFile));
        }
        // An asynchronous save is a merge boundary even before the worker has committed.
        if let Some(step) = doc.undo.back_mut() {
            step.typing = false;
        }
        Ok(Self {
            snap: doc.snapshot(),
            path,
            source: doc.format.clone(),
            expected: if same { doc.stamp.clone() } else { None },
            opts,
            _guard: doc.save_guard.clone(),
        })
    }
    pub(super) fn execute(
        self,
        cancel: &CancellationToken,
        progress: &mut codec::Report<'_>,
    ) -> EditorResult<Completion> {
        let prepared = codec::prepare(
            &self.snap.root,
            self.snap.state,
            &self.source,
            &self.opts,
            cancel,
        )?;
        if !self.opts.allow_lossy && prepared.loss.unrepresentable_count != 0 {
            return Ok(Completion {
                outcome: SaveOutcome::LossyBlocked(prepared.loss),
                commit: None,
            });
        }
        let saved_state = if prepared.changed {
            ContentStateId::next_unique()
        } else {
            self.snap.state
        };
        let stamp = disk::atomic(
            &self.path,
            self.expected.as_ref(),
            self.opts.force_overwrite,
            cancel,
            |out| prepared.write(out, cancel, progress),
        )?;
        Ok(Completion {
            outcome: SaveOutcome::Saved {
                path: self.path,
                bytes_written: stamp.size,
                saved_state,
                atomic_replace: true,
            },
            commit: Some((
                stamp,
                prepared,
                self.snap.state,
                self.opts.target_line_ending,
            )),
        })
    }
}
impl CoreEngine {
    pub fn open_document_async(
        &self,
        path: &Path,
        enc: Option<TextEncoding>,
        cancel: CancellationToken,
        send: impl FnMut(IoUpdate) + Send + 'static,
    ) -> EditorResult<OpenJob> {
        check(&cancel)?;
        let path = disk::absolute(path)?;
        let file = path.clone();
        let id = DocumentId::next_unique();
        let state = ContentStateId::next_unique();
        let mut progress = report(stamp(id, Revision(0), JobKind::FileOpen), state, send);
        let worker = thread::Builder::new()
            .spawn(move || codec::load(&file, enc, state, &cancel, &mut progress))
            .map_err(disk::io_error)?;
        Ok(OpenJob {
            id,
            state,
            path,
            worker,
        })
    }
    /// Call after is_finished() to avoid blocking the UI.
    pub fn finish_open(&mut self, job: OpenJob) -> EditorResult<DocumentMetadata> {
        let loaded = job
            .worker
            .join()
            .map_err(|_| err(ErrorKind::InternalInvariant))??;
        Ok(self.opened(job.id, job.state, job.path, loaded))
    }
    pub fn save_document_async(
        &mut self,
        id: DocumentId,
        opts: SaveOptions,
        cancel: CancellationToken,
        send: impl FnMut(IoUpdate) + Send + 'static,
    ) -> EditorResult<SaveJob> {
        check(&cancel)?;
        let plan = Plan::new(self.doc_mut(id)?, opts)?;
        let guard = plan._guard.clone();
        let mut progress = report(
            stamp(id, plan.snap.revision, JobKind::FileSave),
            plan.snap.state,
            send,
        );
        let worker = thread::Builder::new()
            .spawn(move || plan.execute(&cancel, &mut progress))
            .map_err(disk::io_error)?;
        Ok(SaveJob {
            id,
            worker,
            _guard: guard,
        })
    }
    pub fn finish_save(&mut self, job: SaveJob) -> EditorResult<SaveOutcome> {
        let result = job
            .worker
            .join()
            .map_err(|_| err(ErrorKind::InternalInvariant))?;
        self.accept_save(job.id, result)
    }
    pub(super) fn accept_save(
        &mut self,
        id: DocumentId,
        result: EditorResult<Completion>,
    ) -> EditorResult<SaveOutcome> {
        let completion = result?;
        let limit = self.undo_limit;
        if let (
            Some((stamp, prepared, source, eol)),
            SaveOutcome::Saved {
                path, saved_state, ..
            },
            Some(doc),
        ) = (
            completion.commit,
            &completion.outcome,
            self.docs.get_mut(&id),
        ) {
            if prepared.changed && doc.meta.content_state == source {
                let before = doc.version();
                let next = CoreSnapshot {
                    root: prepared.root.clone(),
                    ..doc.snapshot()
                };
                let map = |b: ByteOffset| {
                    doc.snapshot()
                        .byte_to_line_utf16(b)
                        .and_then(|p| next.line_utf16_to_byte(p))
                        .unwrap_or_else(|| next.clamp_to_valid_caret(b, MoveBias::Backward))
                };
                let sel = doc.selection.primary;
                let selection = SelectionSet {
                    primary: Selection {
                        anchor: map(sel.anchor),
                        active: map(sel.active),
                    },
                };
                let cost = doc.root.len().saturating_add(prepared.root.len());
                let after = Version {
                    root: prepared.root,
                    state: *saved_state,
                    selection,
                };
                doc.commit(
                    Step {
                        before,
                        after,
                        cost,
                        typing: false,
                    },
                    limit,
                );
            }
            doc.stamp = Some(stamp);
            doc.format = prepared.format;
            doc.meta.saved_content_state = Some(*saved_state);
            doc.meta.path = Some(path.clone());
            doc.meta.display_name = name(path);
            doc.meta.is_read_only = false;
            doc.meta.external_state = ExternalFileState::Clean;
            if let Some(kind) = eol.filter(|k| *k != LineEndingKind::None) {
                doc.default_eol = kind
            }
            doc.sync();
        }
        Ok(completion.outcome)
    }
}
