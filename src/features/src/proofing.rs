use crate::{contracts::*, lines::*};
use std::{
    collections::{BTreeSet, HashSet},
    fs,
    io::Write,
    ops::Range,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

#[cfg(windows)]
mod windows_api;
#[cfg(windows)]
use windows_api::Checker;
#[cfg(not(windows))]
struct Checker;
#[cfg(not(windows))]
impl Checker {
    fn open(_: &str) -> EditorResult<Self> {
        Err(err(ErrorKind::SpellCheckerUnavailable))
    }
    fn suggest(&self, _: &str) -> EditorResult<Vec<String>> {
        Err(err(ErrorKind::SpellCheckerUnavailable))
    }
    fn inspect(&self, _: &str, _: &CancellationToken) -> EditorResult<Vec<(u32, u32)>> {
        Err(err(ErrorKind::SpellCheckerUnavailable))
    }
}

type Words = BTreeSet<String>;
fn io(e: std::io::Error) -> EditorError {
    let mut error = err(ErrorKind::IoFailure);
    error.os_error = e.raw_os_error().map(|v| v as u32);
    error
}
fn read_words(file: &Path) -> EditorResult<Words> {
    match fs::read_to_string(file) {
        Ok(text) => Ok(text
            .lines()
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
            .collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Words::new()),
        Err(e) => Err(io(e)),
    }
}
fn valid(word: &str) -> bool {
    !word.trim().is_empty() && word.len() <= 4096 && !word.contains(['\0', '\r', '\n'])
}

pub struct WindowsProofing {
    file: PathBuf,
    words: Mutex<Option<Arc<Words>>>,
    pub enabled: bool,
    pub autocorrect: bool,
    pub limit_bytes: u64,
    disabled: HashSet<DocumentId>,
    excluded: HashSet<String>,
    ignored: HashSet<(DocumentId, String)>,
}
impl WindowsProofing {
    pub fn new(profile_dir: impl AsRef<Path>) -> Self {
        Self {
            file: profile_dir.as_ref().join("user_dictionary.txt"),
            words: Mutex::default(),
            enabled: true,
            autocorrect: false,
            limit_bytes: DEFAULT_LIMIT,
            disabled: HashSet::new(),
            excluded: HashSet::new(),
            ignored: HashSet::new(),
        }
    }
    pub fn exclude_extension(&mut self, ext: &str) {
        self.excluded
            .insert(ext.trim_start_matches('.').to_ascii_lowercase());
    }
    pub fn configure_document(&mut self, id: DocumentId, path: &Path, enabled: bool) {
        let skip = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|s| self.excluded.contains(&s.to_ascii_lowercase()));
        if !enabled || skip {
            self.disabled.insert(id);
        } else {
            self.disabled.remove(&id);
        }
    }
    pub fn ignore_all(&mut self, id: DocumentId, word: &str) {
        self.ignored.insert((id, word.to_lowercase()));
    }
    pub fn close_document(&mut self, id: DocumentId) {
        self.disabled.remove(&id);
        self.ignored.retain(|(d, _)| *d != id);
    }
    fn dictionary(&self) -> EditorResult<Arc<Words>> {
        let mut cache = self
            .words
            .lock()
            .map_err(|_| err(ErrorKind::InternalInvariant))?;
        if let Some(words) = cache.as_ref() {
            return Ok(words.clone());
        }
        let words = Arc::new(read_words(&self.file)?);
        *cache = Some(words.clone());
        Ok(words)
    }
    pub fn contains(&self, word: &str) -> EditorResult<bool> {
        Ok(self.dictionary()?.contains(&word.to_lowercase()))
    }
    pub fn set_dictionary_word(&self, word: &str, include: bool) -> EditorResult<()> {
        if !valid(word) {
            return Err(err(ErrorKind::InvalidEditRange));
        }
        let mut cache = self
            .words
            .lock()
            .map_err(|_| err(ErrorKind::InternalInvariant))?;
        let mut words = read_words(&self.file)?;
        let word = word.trim().to_lowercase();
        if include {
            words.insert(word);
        } else {
            words.remove(&word);
        }
        if let Some(parent) = self.file.parent() {
            fs::create_dir_all(parent).map_err(io)?;
        }
        let tmp = self
            .file
            .with_extension(format!("{}.tmp", std::process::id()));
        let mut f = fs::File::create_new(&tmp).map_err(io)?;
        let result = (|| -> std::io::Result<()> {
            for word in &words {
                writeln!(&mut f, "{word}")?
            }
            f.sync_all()?;
            drop(f);
            fs::rename(&tmp, &self.file)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result.map_err(io)?;
        *cache = Some(Arc::new(words));
        Ok(())
    }
    pub fn correction(
        &self,
        id: DocumentId,
        tag: &str,
        word: &str,
    ) -> EditorResult<Option<String>> {
        if !self.enabled
            || !self.autocorrect
            || self.disabled.contains(&id)
            || self.ignored.contains(&(id, word.to_lowercase()))
            || self.contains(word)?
        {
            return Ok(None);
        }
        let candidates = self.suggestions(tag, word)?;
        Ok(if candidates.len() == 1 {
            candidates.into_iter().next()
        } else {
            None
        })
    }
}

impl ProofingService for WindowsProofing {
    fn availability(&self, tag: &str) -> SpellCheckAvailability {
        if !self.enabled {
            return SpellCheckAvailability::Disabled;
        }
        match Checker::open(tag) {
            Ok(_) => SpellCheckAvailability::Available,
            Err(e) if e.os_error.is_some() => SpellCheckAvailability::Disabled,
            Err(_) => SpellCheckAvailability::LanguagePackMissing(tag.into()),
        }
    }
    fn suggestions(&self, tag: &str, word: &str) -> EditorResult<Vec<String>> {
        if !self.enabled || !valid(word) || self.contains(word)? {
            return Ok(vec![]);
        }
        Checker::open(tag)?.suggest(word)
    }
    fn check_lines<S: DocumentSnapshotReader>(
        &self,
        s: &S,
        tag: &str,
        lines: Range<LineIndex>,
        stamp: JobStamp,
        token: &CancellationToken,
    ) -> EditorResult<Vec<SpellDiagnostic>> {
        validate(s, &lines, stamp, JobKind::SpellCheck, token)?;
        if !self.enabled
            || self.disabled.contains(&stamp.doc_id)
            || s.byte_len() >= self.limit_bytes
            || lines.is_empty()
        {
            return Ok(vec![]);
        }
        let checker = Checker::open(tag)?;
        let words = self.dictionary()?;
        let mut out = Vec::new();
        for n in lines.start.0..lines.end.0 {
            let line = LineIndex(n);
            let text = read(s, line, token)?;
            let wide: Vec<_> = text.encode_utf16().collect();
            for (start, len) in checker.inspect(&text, token)? {
                let Some(slice) = wide.get(start as usize..start.saturating_add(len) as usize)
                else {
                    continue;
                };
                let Ok(word) = String::from_utf16(slice) else {
                    continue;
                };
                let lower = word.to_lowercase();
                if !word.is_empty()
                    && !words.contains(&lower)
                    && !self.ignored.contains(&(stamp.doc_id, lower))
                {
                    out.push(SpellDiagnostic {
                        stamp,
                        line,
                        utf16_start: start,
                        utf16_len: len,
                        word,
                    });
                }
            }
        }
        poll(token)?;
        Ok(out)
    }
}
