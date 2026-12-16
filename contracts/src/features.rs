//! Feature service interfaces: Search/Regex, Syntax Highlighting, Proofing, Markdown, Optional AI.
//! Mirrors `contracts/features.md` (v0.2.0).

use crate::{
    ByteOffset, CancellationToken, DocumentId, DocumentSnapshotReader, EditBatch, EditorResult,
    JobStamp, LineIndex, LineUtf16Pos, Revision,
};
use serde::{Deserialize, Serialize};
use std::ops::Range;

// ---- Search & Replace (`A3-01`, `A3-04`) ----

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SearchMode {
    PlainText,
    Regex { timeout_ms: u32 },
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SearchDirection {
    Forward,
    Backward,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchQuery {
    pub pattern: String,
    pub mode: SearchMode,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub wrap_around: bool,
    pub direction: SearchDirection,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchMatch {
    pub doc_id: DocumentId,
    pub revision: Revision,
    pub byte_range: Range<ByteOffset>,
    pub line_pos: LineUtf16Pos,
    pub utf16_len: u32,
}

pub trait SearchService: Send + Sync {
    fn find_next<S: DocumentSnapshotReader>(
        &self,
        snapshot: &S,
        query: &SearchQuery,
        origin: ByteOffset,
        cancel: &CancellationToken,
    ) -> EditorResult<Option<SearchMatch>>;

    fn find_all<S: DocumentSnapshotReader>(
        &self,
        snapshot: &S,
        query: &SearchQuery,
        cancel: &CancellationToken,
    ) -> EditorResult<Vec<SearchMatch>>;

    /// Single-pass bounded match collection returning `(matches, truncated)` so live Find
    /// highlighting stays O(N) and never freezes on documents with thousands of hits.
    fn find_bounded<S: DocumentSnapshotReader>(
        &self,
        snapshot: &S,
        query: &SearchQuery,
        limit: usize,
        cancel: &CancellationToken,
    ) -> EditorResult<(Vec<SearchMatch>, bool)> {
        let mut all = self.find_all(snapshot, query, cancel)?;
        let truncated = all.len() > limit;
        all.truncate(limit);
        Ok((all, truncated))
    }

    /// Builds a single atomic `EditBatch` stamped with `snapshot.revision()` so stale replaces fail safely.
    fn build_replace_all_batch<S: DocumentSnapshotReader>(
        &self,
        snapshot: &S,
        query: &SearchQuery,
        replacement: &str,
        cancel: &CancellationToken,
    ) -> EditorResult<(EditBatch, usize)>;
}

// ---- Syntax Highlighting & Programmer Mode (`A3-08`, `A3-09`) ----

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TokenKind {
    Plain,
    Keyword,
    Type,
    Function,
    String,
    Number,
    Comment,
    Operator,
    Punctuation,
    Attribute,
    Tag,
    Variable,
    Constant,
    Heading,
    Emphasis,
    Strong,
    CodeInline,
    Link,
    Invalid,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HighlightSpan {
    /// UTF-16 offset relative to the start of the full line (never slice-relative).
    pub utf16_start: u32,
    pub utf16_len: u32,
    pub kind: TokenKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineHighlights {
    pub stamp: JobStamp,
    pub line: LineIndex,
    pub spans: Vec<HighlightSpan>,
}

pub trait SyntaxService: Send + Sync {
    fn detect_language(&self, file_name: Option<&str>, first_line: Option<&str>) -> Option<String>;
    fn supported_languages(&self) -> Vec<String>;
    fn highlight_lines<S: DocumentSnapshotReader>(
        &self,
        snapshot: &S,
        language_id: &str,
        lines: Range<LineIndex>,
        stamp: JobStamp,
        cancel: &CancellationToken,
    ) -> EditorResult<Vec<LineHighlights>>;
}

// ---- Spellcheck & Proofing (`A3-05`) ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellDiagnostic {
    pub stamp: JobStamp,
    pub line: LineIndex,
    pub utf16_start: u32,
    pub utf16_len: u32,
    pub word: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpellCheckAvailability {
    Available,
    LanguagePackMissing(String),
    Disabled,
}

pub trait ProofingService: Send + Sync {
    fn availability(&self, language_tag: &str) -> SpellCheckAvailability;
    fn check_lines<S: DocumentSnapshotReader>(
        &self,
        snapshot: &S,
        language_tag: &str,
        lines: Range<LineIndex>,
        stamp: JobStamp,
        cancel: &CancellationToken,
    ) -> EditorResult<Vec<SpellDiagnostic>>;
    fn suggestions(&self, language_tag: &str, word: &str) -> EditorResult<Vec<String>>;
}

// ---- Markdown (`A3-06`) ----

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MarkdownViewMode {
    Source,
    Formatted,
    Preview,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkdownPreviewBlock {
    pub source_line: LineIndex,
    pub kind: String,
    pub plain_text: String,
}

pub trait MarkdownService: Send + Sync {
    fn render_preview<S: DocumentSnapshotReader>(
        &self,
        snapshot: &S,
        cancel: &CancellationToken,
    ) -> EditorResult<Vec<MarkdownPreviewBlock>>;
}
