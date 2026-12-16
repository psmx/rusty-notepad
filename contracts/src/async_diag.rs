//! Cooperative cancellation, stale-result rejection, unified errors, and diagnostics.
//! Mirrors `contracts/diagnostics_and_async.md` (v0.2.0).

use crate::{DocumentId, Revision};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Owner handle that cancels all cloned `CancellationToken`s.
#[derive(Debug, Default)]
pub struct CancellationSource {
    flag: Arc<AtomicBool>,
}

impl CancellationSource {
    pub fn new() -> Self {
        Self {
            flag: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn token(&self) -> CancellationToken {
        CancellationToken {
            flag: Arc::clone(&self.flag),
        }
    }

    pub fn cancel(&self) {
        self.flag.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::Acquire)
    }
}

/// Lock-free cooperative cancellation token passed to every background job.
#[derive(Debug, Clone, Default)]
pub struct CancellationToken {
    flag: Arc<AtomicBool>,
}

impl CancellationToken {
    pub fn none() -> Self {
        Self::default()
    }

    #[inline]
    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::Acquire)
    }
}

/// Category of background job tracked per document for stale-result rejection.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum JobKind {
    FileOpen,
    FileSave,
    Search,
    SyntaxHighlight,
    SpellCheck,
    MarkdownParse,
    PrintLayout,
}

/// Immutable stamp attached to every asynchronous job request and result.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct JobStamp {
    pub doc_id: DocumentId,
    pub revision: Revision,
    pub kind: JobKind,
    pub job_seq: u64,
}

/// Envelope pairing a background computation payload with its stamp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobResult<T> {
    pub stamp: JobStamp,
    pub payload: T,
}

/// Tracks the latest dispatched sequence per `(DocumentId, JobKind)` and rejects stale results.
/// Enforces Astra 1's rule (#013): any result with `job_seq < latest_dispatched_job_seq`
/// is rejected immediately even before the newer job completes.
#[derive(Debug, Default)]
pub struct JobGate {
    next_seq: u64,
    latest: HashMap<(DocumentId, JobKind), u64>,
}

impl JobGate {
    pub fn new() -> Self {
        Self::default()
    }

    /// Issue a fresh monotonic stamp for a newly dispatched background job.
    pub fn dispatch(&mut self, doc_id: DocumentId, revision: Revision, kind: JobKind) -> JobStamp {
        self.next_seq = self.next_seq.saturating_add(1);
        let seq = self.next_seq;
        self.latest.insert((doc_id, kind), seq);
        JobStamp {
            doc_id,
            revision,
            kind,
            job_seq: seq,
        }
    }

    /// Invalidate all tracked jobs for a closed document so late results can never apply.
    pub fn close_document(&mut self, doc_id: DocumentId) {
        self.latest.retain(|&(id, _), _| id != doc_id);
    }

    /// Returns `true` iff `stamp` is the latest dispatched job for `(doc_id, kind)`
    /// AND matches `current_revision` (when `require_exact_revision` is true).
    pub fn accept(
        &self,
        stamp: JobStamp,
        current_revision: Option<Revision>,
        require_exact_revision: bool,
    ) -> bool {
        let Some(&latest_seq) = self.latest.get(&(stamp.doc_id, stamp.kind)) else {
            return false;
        };
        if stamp.job_seq < latest_seq {
            return false;
        }
        let Some(cur_rev) = current_revision else {
            return false;
        };
        !(require_exact_revision && stamp.revision != cur_rev)
    }
}

/// Progress update emitted by long-running operations (file open/save/search).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressEvent {
    pub stamp: JobStamp,
    pub bytes_done: u64,
    pub total_bytes: Option<u64>,
}

/// Unified typed error taxonomy across all modules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorKind {
    Cancelled,
    StaleRevision {
        expected: Revision,
        actual: Revision,
    },
    DocumentNotFound(DocumentId),
    InvalidEditRange,
    FileNotFound,
    AccessDenied,
    ReadOnlyFile,
    ExternalConflict,
    ExternalDeleted,
    DiskFull,
    PathTooLong,
    IoFailure,
    EncodingAmbiguous,
    LossyEncodingBlocked,
    RegexSyntaxError,
    RegexTimeout,
    PrinterUnavailable,
    SpellCheckerUnavailable,
    NetworkDisabledOrOffline,
    UnsupportedFeature,
    InternalInvariant,
}

/// User-facing & diagnostic error carrying an explicit localization key (never hardcoded UI prose).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditorError {
    pub kind: ErrorKind,
    pub i18n_key: String,
    pub os_error: Option<u32>,
    pub detail: Option<String>,
    pub recoverable: bool,
}

impl EditorError {
    pub fn new(kind: ErrorKind, detail: Option<String>) -> Self {
        let i18n_key = Self::default_i18n_key(&kind).to_owned();
        let recoverable = !matches!(kind, ErrorKind::InternalInvariant);
        Self {
            kind,
            i18n_key,
            os_error: None,
            detail,
            recoverable,
        }
    }

    pub fn with_os_error(mut self, code: u32) -> Self {
        self.os_error = Some(code);
        self
    }

    pub const fn default_i18n_key(kind: &ErrorKind) -> &'static str {
        match kind {
            ErrorKind::Cancelled => "error.job.cancelled",
            ErrorKind::StaleRevision { .. } => "error.job.stale_revision",
            ErrorKind::DocumentNotFound(_) => "error.document.not_found",
            ErrorKind::InvalidEditRange => "error.document.invalid_range",
            ErrorKind::FileNotFound => "error.io.file_not_found",
            ErrorKind::AccessDenied => "error.io.access_denied",
            ErrorKind::ReadOnlyFile => "error.io.read_only",
            ErrorKind::ExternalConflict => "error.io.external_conflict",
            ErrorKind::ExternalDeleted => "error.io.external_deleted",
            ErrorKind::DiskFull => "error.io.disk_full",
            ErrorKind::PathTooLong => "error.io.path_too_long",
            ErrorKind::IoFailure => "error.io.failure",
            ErrorKind::EncodingAmbiguous => "error.encoding.ambiguous",
            ErrorKind::LossyEncodingBlocked => "error.encoding.lossy",
            ErrorKind::RegexSyntaxError => "error.search.regex_syntax",
            ErrorKind::RegexTimeout => "error.search.regex_timeout",
            ErrorKind::PrinterUnavailable => "error.print.unavailable",
            ErrorKind::SpellCheckerUnavailable => "error.spelling.unavailable",
            ErrorKind::NetworkDisabledOrOffline => "error.network.offline",
            ErrorKind::UnsupportedFeature => "error.feature.unsupported",
            ErrorKind::InternalInvariant => "error.app.internal",
        }
    }
}

impl fmt::Display for EditorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} ({})", self.kind, self.i18n_key)?;
        if let Some(code) = self.os_error {
            write!(f, " [os={code}]")?;
        }
        if let Some(detail) = &self.detail {
            write!(f, ": {detail}")?;
        }
        Ok(())
    }
}

impl std::error::Error for EditorError {}

pub type EditorResult<T> = Result<T, EditorError>;

/// Severity of a diagnostic event (never stores user document text!).
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiagnosticLevel {
    Trace,
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticEntry {
    pub timestamp_us: u64,
    pub level: DiagnosticLevel,
    pub area: String,
    pub doc_id: Option<DocumentId>,
    pub revision: Option<Revision>,
    pub code: String,
}

/// Bounded in-memory diagnostic ring buffer (capacity 1000). Never records document text.
#[derive(Debug)]
pub struct DiagnosticRingBuffer {
    cap: usize,
    entries: VecDeque<DiagnosticEntry>,
}

impl DiagnosticRingBuffer {
    pub const DEFAULT_CAPACITY: usize = 1000;

    pub fn new(cap: usize) -> Self {
        let cap = cap.max(1);
        Self {
            cap,
            entries: VecDeque::with_capacity(cap),
        }
    }

    pub fn push(&mut self, entry: DiagnosticEntry) {
        if self.entries.len() == self.cap {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    pub fn entries(&self) -> &VecDeque<DiagnosticEntry> {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl Default for DiagnosticRingBuffer {
    fn default() -> Self {
        Self::new(Self::DEFAULT_CAPACITY)
    }
}

/// Standard performance milestone names for `--perf-log` JSONL instrumentation.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PerfMilestone {
    ProcessStart,
    WindowCreated,
    FirstFramePainted,
    InputReady,
    FileOpenStart,
    FileVisible,
    FileFullyIndexed,
    KeystrokeToPaintUs,
    SearchStart,
    SearchComplete,
    SaveStart,
    SaveComplete,
    MemorySample,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerfEvent {
    pub milestone: PerfMilestone,
    pub qpc_ticks: i64,
    pub qpc_freq_hz: i64,
    pub value: Option<u64>,
    pub doc_id: Option<DocumentId>,
    pub revision: Option<Revision>,
}
