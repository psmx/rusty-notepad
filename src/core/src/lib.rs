//! Core document engine. No window, renderer or UI-thread dependency.
#![forbid(unsafe_code)]
use contracts::*;
pub use notepad_contracts as contracts;
use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::Arc,
};
mod codec;
mod disk;
mod jobs;
mod rope;
mod session;
mod snapshot;
use codec::{Format, Loaded};
use disk::Fingerprint;
pub use jobs::{IoUpdate, OpenJob, SaveJob};
use rope::Rope;
pub use session::FileSessionStore;
pub use snapshot::CoreSnapshot;

fn err(kind: ErrorKind) -> EditorError {
    EditorError::new(kind, None)
}
fn invalid() -> EditorError {
    err(ErrorKind::InvalidEditRange)
}
fn check(t: &CancellationToken) -> EditorResult<()> {
    if t.is_cancelled() {
        Err(err(ErrorKind::Cancelled))
    } else {
        Ok(())
    }
}

#[derive(Clone)]
struct Version {
    root: Rope,
    state: ContentStateId,
    selection: SelectionSet,
}
struct Step {
    before: Version,
    after: Version,
    cost: usize,
    typing: bool,
}
struct Document {
    meta: DocumentMetadata,
    root: Rope,
    format: Format,
    stamp: Option<Fingerprint>,
    default_eol: LineEndingKind,
    selection: SelectionSet,
    undo: VecDeque<Step>,
    redo: Vec<Step>,
    cost: usize,
    save_guard: Arc<()>,
    guard_threshold: usize,
}
fn name(p: &Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
impl Document {
    fn empty(
        id: DocumentId,
        state: ContentStateId,
        enc: TextEncoding,
        default_eol: LineEndingKind,
    ) -> Self {
        let root = Rope::default();
        let format = Format::new(enc);
        let meta = DocumentMetadata {
            id,
            revision: Revision(0),
            content_state: state,
            saved_content_state: Some(state),
            path: None,
            display_name: String::new(),
            encoding: enc,
            encoding_confidence: format.confidence,
            line_ending: root.stats().mode(default_eol),
            has_trailing_newline: false,
            is_read_only: false,
            external_state: ExternalFileState::Clean,
            byte_len: 0,
            line_count: 1,
            doc_mode: DocumentMode::PlainText,
            paragraph_dir: ParagraphDirection::Auto,
            large_file_guard: LargeFileStatus::Inactive,
        };
        Self {
            meta,
            root,
            format,
            stamp: None,
            default_eol,
            selection: SelectionSet::default(),
            undo: VecDeque::new(),
            redo: vec![],
            cost: 0,
            save_guard: Arc::new(()),
            guard_threshold: 20 << 20,
        }
    }
    fn snapshot(&self) -> CoreSnapshot {
        CoreSnapshot {
            id: self.meta.id,
            revision: self.meta.revision,
            state: self.meta.content_state,
            root: self.root.clone(),
        }
    }
    fn version(&self) -> Version {
        Version {
            root: self.root.clone(),
            state: self.meta.content_state,
            selection: self.selection.clone(),
        }
    }
    fn sync(&mut self) {
        let m = &mut self.meta;
        let stats = self.root.stats();
        m.byte_len = stats.bytes as u64;
        m.line_count = (stats.breaks() + 1) as u32;
        m.has_trailing_newline = stats.trailing();
        m.line_ending = stats.mode(self.default_eol);
        m.encoding = self.format.enc;
        m.encoding_confidence = self.format.confidence;
        m.large_file_guard = if stats.bytes >= self.guard_threshold {
            LargeFileStatus::Active {
                suspended_features: vec![
                    SuspendedFeature::SyntaxHighlighting,
                    SuspendedFeature::SpellCheck,
                    SuspendedFeature::MarkdownPreview,
                ],
            }
        } else {
            LargeFileStatus::Inactive
        };
    }
    fn install(&mut self, v: Version) {
        self.root = v.root;
        self.meta.content_state = v.state;
        self.selection = v.selection;
        self.meta.revision = self.meta.revision.next();
        self.sync();
    }
    fn outcome(&self) -> EditOutcome {
        EditOutcome {
            doc_id: self.meta.id,
            new_revision: self.meta.revision,
            new_content_state: self.meta.content_state,
            selection: self.selection.clone(),
            is_dirty: self.meta.is_dirty(),
        }
    }
    fn trim(&mut self, limit: usize) {
        // Always retain at least the most recent transaction, including an oversized paste.
        while self.cost > limit && self.undo.len() > 1 {
            if let Some(first) = self.undo.pop_front() {
                self.cost = self.cost.saturating_sub(first.cost)
            }
        }
    }
    fn commit(&mut self, step: Step, limit: usize) {
        let cost = step.cost;
        self.redo.clear();
        self.install(step.after.clone());
        if step.typing
            && let Some(prev) = self.undo.back_mut()
            && prev.typing
            && prev.after.selection == step.before.selection
            && self.meta.saved_content_state != Some(prev.after.state)
            && prev.cost.saturating_add(step.cost) <= limit.min(4 << 20)
        {
            prev.after = step.after;
            prev.cost += step.cost;
        } else {
            self.undo.push_back(step);
        }
        self.cost = self.cost.saturating_add(cost);
        self.trim(limit);
    }
}

/// One engine per application. Snapshots can outlive the engine and cross threads.
pub struct CoreEngine {
    docs: HashMap<DocumentId, Document>,
    undo_limit: usize,
    guard_threshold: usize,
}
impl Default for CoreEngine {
    fn default() -> Self {
        Self {
            docs: HashMap::new(),
            undo_limit: 64 << 20,
            guard_threshold: 20 << 20,
        }
    }
}
impl CoreEngine {
    pub fn new() -> Self {
        Self::default()
    }
    /// Apply global resource preferences to both existing tabs and future opens.
    pub fn apply_editor_settings(&mut self, settings: &EditorSettings) {
        self.guard_threshold = (settings.large_file_guard_mb.clamp(1, 2048) as usize) << 20;
        self.set_undo_budget((settings.max_undo_memory_mb.clamp(4, 1024) as usize) << 20);
        for d in self.docs.values_mut() {
            d.guard_threshold = self.guard_threshold;
            d.sync();
        }
    }
    pub fn set_undo_budget(&mut self, bytes: usize) {
        self.undo_limit = bytes;
        for d in self.docs.values_mut() {
            d.trim(bytes);
            // Keep redo entries nearest the current state when reducing the budget.
            let mut available = bytes.saturating_sub(d.cost);
            let mut retain = 0;
            for step in d.redo.iter().rev() {
                if step.cost > available && (retain > 0 || !d.undo.is_empty()) {
                    break;
                }
                available = available.saturating_sub(step.cost);
                retain += 1;
            }
            d.redo.drain(..d.redo.len() - retain);
        }
    }
    fn doc(&self, id: DocumentId) -> EditorResult<&Document> {
        self.docs
            .get(&id)
            .ok_or_else(|| err(ErrorKind::DocumentNotFound(id)))
    }
    fn doc_mut(&mut self, id: DocumentId) -> EditorResult<&mut Document> {
        self.docs
            .get_mut(&id)
            .ok_or_else(|| err(ErrorKind::DocumentNotFound(id)))
    }
    fn register(&mut self, mut d: Document) -> DocumentMetadata {
        d.guard_threshold = self.guard_threshold;
        d.sync();
        let m = d.meta.clone();
        self.docs.insert(m.id, d);
        m
    }
    fn opened(
        &mut self,
        id: DocumentId,
        state: ContentStateId,
        path: PathBuf,
        loaded: Loaded,
    ) -> DocumentMetadata {
        let mut d = Document::empty(id, state, loaded.format.enc, LineEndingKind::Crlf);
        d.meta.display_name = name(&path);
        d.meta.path = Some(path);
        d.meta.is_read_only = loaded.readonly;
        d.stamp = Some(loaded.stamp);
        d.root = loaded.root;
        d.format = loaded.format;
        d.sync();
        self.register(d)
    }
    pub fn refresh_external_state(
        &mut self,
        id: DocumentId,
        cancel: &CancellationToken,
    ) -> EditorResult<ExternalFileState> {
        let d = self.doc_mut(id)?;
        if let Some(path) = &d.meta.path {
            d.meta.external_state = match disk::inspect(path, cancel) {
                Ok(None) => ExternalFileState::DeletedExternally,
                Ok(s) if s == d.stamp => ExternalFileState::Clean,
                Ok(_) => ExternalFileState::ModifiedExternally,
                Err(e) if e.kind == ErrorKind::Cancelled => return Err(e),
                Err(_) => ExternalFileState::Inaccessible,
            };
            if let Ok(m) = path.metadata() {
                d.meta.is_read_only = m.permissions().readonly();
            }
        }
        Ok(d.meta.external_state)
    }
    /// Re-decode a clean document only. A failed or cancelled reload leaves the old root intact.
    pub fn reload_with_encoding(
        &mut self,
        id: DocumentId,
        enc: TextEncoding,
        cancel: &CancellationToken,
    ) -> EditorResult<DocumentMetadata> {
        check(cancel)?;
        let d = self.doc_mut(id)?;
        if d.meta.is_dirty() || Arc::strong_count(&d.save_guard) > 1 {
            return Err(err(ErrorKind::ExternalConflict));
        }
        let path = d
            .meta
            .path
            .as_ref()
            .ok_or_else(|| err(ErrorKind::FileNotFound))?;
        let state = ContentStateId::next_unique();
        let loaded = codec::load(path, Some(enc), state, cancel, &mut |_, _, _| {})?;
        check(cancel)?;
        d.meta.saved_content_state = Some(state);
        d.meta.is_read_only = loaded.readonly;
        d.meta.external_state = ExternalFileState::Clean;
        d.format = loaded.format;
        d.stamp = Some(loaded.stamp);
        d.undo.clear();
        d.redo.clear();
        d.cost = 0;
        d.install(Version {
            root: loaded.root,
            state,
            selection: SelectionSet::default(),
        });
        Ok(d.meta.clone())
    }
    pub fn preview_file(
        path: &Path,
        enc: Option<TextEncoding>,
        cancel: &CancellationToken,
    ) -> EditorResult<(CoreSnapshot, EncodingConfidence)> {
        let state = ContentStateId::next_unique();
        let loaded = codec::load(path, enc, state, cancel, &mut |_, _, _| {})?;
        Ok((
            CoreSnapshot {
                id: DocumentId::next_unique(),
                state,
                revision: Revision(0),
                root: loaded.root,
            },
            loaded.format.confidence,
        ))
    }
    pub fn append_log_entry(
        &mut self,
        id: DocumentId,
        timestamp: &str,
    ) -> EditorResult<Option<EditOutcome>> {
        let snap = self.snapshot(id)?;
        let Some(r) = snap.line_byte_range(LineIndex(0)) else {
            return Ok(None);
        };
        if r.end != ByteOffset(4) {
            return Ok(None);
        }
        let mut first = vec![];
        snap.read_bytes(r, &mut first)?;
        if first != b".LOG" {
            return Ok(None);
        }
        let eol = match self.doc(id)?.meta.line_ending {
            LineEndingMode::Lf => "\n",
            LineEndingMode::Cr => "\r",
            LineEndingMode::Mixed { dominant } => dominant.as_str(),
            _ => "\r\n",
        };
        let p = ByteOffset(snap.byte_len());
        self.apply_edit_batch(EditBatch {
            doc_id: id,
            expected_revision: snap.revision(),
            edits: vec![TextEdit {
                range: p..p,
                replacement: format!("{eol}{timestamp}{eol}"),
            }],
            undo_policy: UndoGroupingPolicy::NewGroup,
            selection_before: self.doc(id)?.selection.clone(),
            selection_after: None,
        })
        .map(Some)
    }
}

impl DocumentEngine for CoreEngine {
    type Snapshot = CoreSnapshot;
    fn create_empty(&mut self, enc: TextEncoding, eol: LineEndingKind) -> DocumentMetadata {
        self.register(Document::empty(
            DocumentId::next_unique(),
            ContentStateId::next_unique(),
            enc,
            eol,
        ))
    }
    fn open_file(
        &mut self,
        path: &Path,
        enc: Option<TextEncoding>,
        cancel: &CancellationToken,
    ) -> EditorResult<DocumentMetadata> {
        check(cancel)?;
        let path = disk::absolute(path)?;
        let state = ContentStateId::next_unique();
        let loaded = codec::load(&path, enc, state, cancel, &mut |_, _, _| {})?;
        check(cancel)?;
        Ok(self.opened(DocumentId::next_unique(), state, path, loaded))
    }
    fn metadata(&self, id: DocumentId) -> EditorResult<DocumentMetadata> {
        Ok(self.doc(id)?.meta.clone())
    }
    fn snapshot(&self, id: DocumentId) -> EditorResult<CoreSnapshot> {
        Ok(self.doc(id)?.snapshot())
    }
    fn apply_edit_batch(&mut self, b: EditBatch) -> EditorResult<EditOutcome> {
        let limit = self.undo_limit;
        let d = self.doc_mut(b.doc_id)?;
        if b.expected_revision != d.meta.revision {
            return Err(err(ErrorKind::StaleRevision {
                expected: b.expected_revision,
                actual: d.meta.revision,
            }));
        }
        if d.meta.is_read_only {
            return Err(err(ErrorKind::ReadOnlyFile));
        }
        let snap = d.snapshot();
        if b.edits.is_empty() {
            return Ok(d.outcome());
        }
        let mut last = 0;
        let mut cost = 0usize;
        let mut caret = 0;
        let mut changes = false;
        for e in &b.edits {
            let r = snap.range(e.range.clone())?;
            if r.start < last {
                return Err(invalid());
            }
            caret += r.start - last + e.replacement.len();
            last = r.end;
            cost = cost.saturating_add(r.len() + e.replacement.len() + 16384);
            changes |= !r.is_empty() || !e.replacement.is_empty();
        }
        if !changes {
            return Ok(d.outcome());
        }
        let mut before = d.version();
        before.selection = snap.safe_selection(b.selection_before);
        let typing = b.undo_policy == UndoGroupingPolicy::MergeTyping
            && b.edits.len() == 1
            && b.edits[0].range.is_empty()
            && before.selection.primary == Selection::caret(b.edits[0].range.start)
            && !b.edits[0].replacement.contains(['\r', '\n']);
        let mut root = d.root.clone();
        for e in b.edits.iter().rev() {
            root = root.replace(
                e.range.start.0 as usize..e.range.end.0 as usize,
                &e.replacement,
            );
        }
        if root.stats().breaks() >= u32::MAX as usize {
            return Err(err(ErrorKind::UnsupportedFeature));
        }
        let after_snap = CoreSnapshot {
            root: root.clone(),
            ..snap
        };
        let selection = b.selection_after.unwrap_or_else(|| SelectionSet {
            primary: Selection::caret(ByteOffset(caret as u64)),
        });
        let selection = after_snap.safe_selection(selection);
        let after = Version {
            root,
            state: ContentStateId::next_unique(),
            selection,
        };
        d.commit(
            Step {
                before,
                after,
                cost,
                typing,
            },
            limit,
        );
        Ok(d.outcome())
    }
    fn undo(&mut self, id: DocumentId) -> EditorResult<Option<EditOutcome>> {
        let d = self.doc_mut(id)?;
        let Some(step) = d.undo.pop_back() else {
            return Ok(None);
        };
        d.cost = d.cost.saturating_sub(step.cost);
        d.install(step.before.clone());
        d.redo.push(step);
        Ok(Some(d.outcome()))
    }
    fn redo(&mut self, id: DocumentId) -> EditorResult<Option<EditOutcome>> {
        let limit = self.undo_limit;
        let d = self.doc_mut(id)?;
        let Some(step) = d.redo.pop() else {
            return Ok(None);
        };
        d.install(step.after.clone());
        d.cost = d.cost.saturating_add(step.cost);
        d.undo.push_back(step);
        d.trim(limit);
        Ok(Some(d.outcome()))
    }
    fn can_undo(&self, id: DocumentId) -> bool {
        self.docs.get(&id).is_some_and(|d| !d.undo.is_empty())
    }
    fn can_redo(&self, id: DocumentId) -> bool {
        self.docs.get(&id).is_some_and(|d| !d.redo.is_empty())
    }
    fn save(
        &mut self,
        id: DocumentId,
        opts: SaveOptions,
        cancel: &CancellationToken,
    ) -> EditorResult<SaveOutcome> {
        check(cancel)?;
        let plan = jobs::Plan::new(self.doc_mut(id)?, opts)?;
        let result = plan.execute(cancel, &mut |_, _, _| {});
        self.accept_save(id, result)
    }
    fn close(&mut self, id: DocumentId) -> EditorResult<()> {
        self.docs
            .remove(&id)
            .map(|_| ())
            .ok_or_else(|| err(ErrorKind::DocumentNotFound(id)))
    }
}
