//! Document identity, revision & content-state tracking, encoding, edits, I/O, and session restore.
//! Mirrors `contracts/document.md` (v0.2.0).

use crate::{
    ByteOffset, CancellationToken, EditorResult, LineEndingKind, LineIndex, LineUtf16Pos,
    LineViewportSlice, MoveBias, SelectionSet, Utf16Offset,
};
use serde::{Deserialize, Serialize};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Monotonically unique per-session document identifier (never reused; `0` reserved for none).
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct DocumentId(pub u64);

static NEXT_DOC_ID: AtomicU64 = AtomicU64::new(1);

impl DocumentId {
    pub fn next_unique() -> Self {
        Self(NEXT_DOC_ID.fetch_add(1, Ordering::Relaxed))
    }
}

/// Strictly increasing mutation counter (`+1` on every edit, undo, redo, or reload).
#[derive(
    Debug, Copy, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Revision(pub u64);

impl Revision {
    #[inline]
    pub const fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

/// Content equivalence identity independent of `Revision` (Astra 1 #013).
/// New edits allocate a new `ContentStateId`; Undo/Redo restores the target node's ID so
/// `is_dirty = (current_content_state != saved_content_state)` stays exact even across
/// Undo back to the saved state and concurrent async saves of older snapshots.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ContentStateId(pub u64);

static NEXT_STATE_ID: AtomicU64 = AtomicU64::new(1);

impl ContentStateId {
    pub fn next_unique() -> Self {
        Self(NEXT_STATE_ID.fetch_add(1, Ordering::Relaxed))
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextEncoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    /// Windows code page identifier (e.g. `1256` Arabic, `1252` Western).
    CodePage(u32),
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EncodingConfidence {
    ExactBom,
    ValidUtf8,
    Detected,
    Ambiguous,
    ManualOverride,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LineEndingMode {
    Crlf,
    Lf,
    Cr,
    Mixed { dominant: LineEndingKind },
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ExternalFileState {
    Clean,
    ModifiedExternally,
    DeletedExternally,
    Inaccessible,
}

/// Programming / formatting mode for a document.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DocumentMode {
    PlainText,
    Markdown,
    Code(String),
}

/// Paragraph reading direction — strictly independent from UI localization direction (`A3-03`).
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ParagraphDirection {
    Auto,
    Ltr,
    Rtl,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SuspendedFeature {
    SyntaxHighlighting,
    SpellCheck,
    MarkdownPreview,
    WordWrap,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LargeFileStatus {
    Inactive,
    Active {
        suspended_features: Vec<SuspendedFeature>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentMetadata {
    pub id: DocumentId,
    pub revision: Revision,
    pub content_state: ContentStateId,
    pub saved_content_state: Option<ContentStateId>,
    pub path: Option<PathBuf>,
    pub display_name: String,
    pub encoding: TextEncoding,
    pub encoding_confidence: EncodingConfidence,
    pub line_ending: LineEndingMode,
    pub has_trailing_newline: bool,
    pub is_read_only: bool,
    pub external_state: ExternalFileState,
    pub byte_len: u64,
    pub line_count: u32,
    pub doc_mode: DocumentMode,
    pub paragraph_dir: ParagraphDirection,
    pub large_file_guard: LargeFileStatus,
}

impl DocumentMetadata {
    /// Exact dirty calculation independent of `Revision` increments from Undo/Redo.
    #[inline]
    pub fn is_dirty(&self) -> bool {
        match self.saved_content_state {
            Some(saved) => self.content_state != saved,
            None => self.byte_len > 0 || self.revision.0 > 0,
        }
    }
}

/// Lossy conversion warning produced before saving into a narrow encoding (`A1-04`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LossyEncodingReport {
    pub target_encoding: TextEncoding,
    pub unrepresentable_count: u64,
    pub first_samples: Vec<char>,
}

/// Single replacement edit in canonical UTF-8 byte coordinates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextEdit {
    pub range: Range<ByteOffset>,
    pub replacement: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UndoGroupingPolicy {
    MergeTyping,
    NewGroup,
    AtomicTransaction(String),
}

/// Optimistically concurrency-checked edit transaction (`A1-07`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditBatch {
    pub doc_id: DocumentId,
    pub expected_revision: Revision,
    pub edits: Vec<TextEdit>,
    pub undo_policy: UndoGroupingPolicy,
    pub selection_before: SelectionSet,
    pub selection_after: Option<SelectionSet>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditOutcome {
    pub doc_id: DocumentId,
    pub new_revision: Revision,
    pub new_content_state: ContentStateId,
    pub selection: SelectionSet,
    pub is_dirty: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SaveOptions {
    pub target_path: Option<PathBuf>,
    pub target_encoding: Option<TextEncoding>,
    pub target_line_ending: Option<LineEndingKind>,
    pub force_overwrite: bool,
    pub allow_lossy: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved {
        path: PathBuf,
        bytes_written: u64,
        saved_state: ContentStateId,
        atomic_replace: bool,
    },
    LossyBlocked(LossyEncodingReport),
}

/// Immutable, thread-safe read contract implemented by `notepad-core` snapshots (`DocumentSnapshot`).
pub trait DocumentSnapshotReader: Send + Sync {
    fn id(&self) -> DocumentId;
    fn revision(&self) -> Revision;
    fn content_state(&self) -> ContentStateId;
    fn byte_len(&self) -> u64;
    fn line_count(&self) -> u32;

    /// Byte range of `line` excluding its line terminator.
    fn line_byte_range(&self, line: LineIndex) -> Option<Range<ByteOffset>>;
    fn line_ending_at(&self, line: LineIndex) -> Option<LineEndingKind>;

    /// Append bytes in `range` into `out` without copying the full document.
    fn read_bytes(&self, range: Range<ByteOffset>, out: &mut Vec<u8>) -> EditorResult<()>;

    /// Streaming UTF-8 chunk visit for search, printing, and syntax lexing.
    fn visit_utf8_chunks(
        &self,
        range: Range<ByteOffset>,
        visitor: &mut dyn FnMut(&str) -> bool,
    ) -> EditorResult<()>;

    /// Offset conversions (strict `Option` semantics per `contracts/offsets_and_text.md` v0.2.0).
    fn byte_to_line_utf16(&self, offset: ByteOffset) -> Option<LineUtf16Pos>;
    fn line_utf16_to_byte(&self, pos: LineUtf16Pos) -> Option<ByteOffset> {
        self.line_utf16_to_byte_biased(pos, MoveBias::Backward)
    }
    fn line_utf16_to_byte_biased(&self, pos: LineUtf16Pos, bias: MoveBias) -> Option<ByteOffset>;
    fn byte_to_utf16_doc_offset(&self, offset: ByteOffset) -> Option<Utf16Offset>;
    fn utf16_doc_offset_to_byte(&self, offset: Utf16Offset) -> Option<ByteOffset>;
    fn clamp_to_valid_caret(&self, offset: ByteOffset, bias: MoveBias) -> ByteOffset;

    /// Returns a bounded UTF-16 slice for DirectWrite. Returns `None` if `line >= line_count`,
    /// `max_bytes == 0`, or `max_bytes` cannot fit the first grapheme cluster on a non-empty remainder.
    fn line_viewport_slice(
        &self,
        line: LineIndex,
        approx_utf16_start: u32,
        max_bytes: usize,
    ) -> Option<LineViewportSlice>;
}

/// Core mutable document lifecycle contract implemented by `notepad-core`.
pub trait DocumentEngine {
    type Snapshot: DocumentSnapshotReader + Clone + 'static;

    fn create_empty(&mut self, encoding: TextEncoding, eol: LineEndingKind) -> DocumentMetadata;
    fn open_file(
        &mut self,
        path: &Path,
        encoding_override: Option<TextEncoding>,
        cancel: &CancellationToken,
    ) -> EditorResult<DocumentMetadata>;
    fn metadata(&self, id: DocumentId) -> EditorResult<DocumentMetadata>;
    fn snapshot(&self, id: DocumentId) -> EditorResult<Self::Snapshot>;
    fn apply_edit_batch(&mut self, batch: EditBatch) -> EditorResult<EditOutcome>;
    fn undo(&mut self, id: DocumentId) -> EditorResult<Option<EditOutcome>>;
    fn redo(&mut self, id: DocumentId) -> EditorResult<Option<EditOutcome>>;
    fn can_undo(&self, _id: DocumentId) -> bool {
        true
    }
    fn can_redo(&self, _id: DocumentId) -> bool {
        true
    }
    fn save(
        &mut self,
        id: DocumentId,
        options: SaveOptions,
        cancel: &CancellationToken,
    ) -> EditorResult<SaveOutcome>;
    fn close(&mut self, id: DocumentId) -> EditorResult<()>;
}

/// Serializable session restore snapshot (`A1-06`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTabSnapshot {
    pub path: Option<PathBuf>,
    pub draft_file: Option<PathBuf>,
    pub display_name: String,
    pub encoding: TextEncoding,
    pub doc_mode: DocumentMode,
    pub paragraph_dir: ParagraphDirection,
    pub selection: SelectionSet,
    pub scroll_line: LineIndex,
    pub scroll_x_px: i32,
    pub is_dirty: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionWindowSnapshot {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
    pub active_tab: usize,
    pub tabs: Vec<SessionTabSnapshot>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSnapshot {
    pub schema_version: u32,
    pub windows: Vec<SessionWindowSnapshot>,
}

pub trait SessionStore {
    fn save_session(&self, snapshot: &SessionSnapshot) -> EditorResult<()>;
    fn load_session(&self) -> EditorResult<Option<SessionSnapshot>>;
    fn wipe_all_local_snapshots(&self) -> EditorResult<()>;
}
