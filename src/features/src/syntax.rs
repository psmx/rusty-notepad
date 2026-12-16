use crate::{contracts::*, lines::*};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ops::Range,
    sync::{Arc, Mutex},
};
mod lexer;
use lexer::{Mode, lex};

type Entry = (
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
    &'static str,
);
const INDEX: &[Entry] = &[
    (
        "json",
        &["json", "ipynb"],
        &[],
        include_str!("../grammars/json.json"),
    ),
    (
        "html",
        &["html", "htm"],
        &[],
        include_str!("../grammars/html.json"),
    ),
    ("css", &["css"], &[], include_str!("../grammars/css.json")),
    (
        "javascript",
        &["js", "mjs", "cjs"],
        &["node", "nodejs"],
        include_str!("../grammars/javascript.json"),
    ),
    (
        "typescript",
        &["ts", "mts", "cts"],
        &[],
        include_str!("../grammars/typescript.json"),
    ),
    (
        "python",
        &["py", "pyw", "pyi"],
        &["python", "python3"],
        include_str!("../grammars/python.json"),
    ),
    ("c", &["c"], &[], include_str!("../grammars/c.json")),
    (
        "cpp",
        &["cpp", "cxx", "cc", "hpp", "hxx", "hh"],
        &[],
        include_str!("../grammars/cpp.json"),
    ),
    (
        "csharp",
        &["cs", "csx"],
        &[],
        include_str!("../grammars/csharp.json"),
    ),
    ("rust", &["rs"], &[], include_str!("../grammars/rust.json")),
    (
        "java",
        &["java"],
        &[],
        include_str!("../grammars/java.json"),
    ),
    ("sql", &["sql"], &[], include_str!("../grammars/sql.json")),
    (
        "powershell",
        &["ps1", "psm1", "psd1"],
        &["pwsh", "powershell"],
        include_str!("../grammars/powershell.json"),
    ),
    (
        "bash",
        &["sh", "bash"],
        &["bash", "sh"],
        include_str!("../grammars/bash.json"),
    ),
    (
        "xml",
        &["xml", "xaml", "svg"],
        &[],
        include_str!("../grammars/xml.json"),
    ),
    (
        "yaml",
        &["yaml", "yml"],
        &[],
        include_str!("../grammars/yaml.json"),
    ),
    (
        "markdown",
        &["md", "markdown"],
        &[],
        include_str!("../grammars/markdown.json"),
    ),
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Grammar {
    id: String,
    extensions: Vec<String>,
    #[serde(default)]
    interpreters: Vec<String>,
    #[serde(default)]
    keywords: HashSet<String>,
    #[serde(default)]
    comment: Option<String>,
    #[serde(default)]
    block: Option<[String; 2]>,
    #[serde(default)]
    insensitive: bool,
}

#[derive(Clone)]
struct Checkpoints {
    revision: Revision,
    states: BTreeMap<u32, Mode>,
}

pub struct FeatureSyntaxEngine {
    limit: u64,
    external: Vec<Arc<Grammar>>,
    loaded: Mutex<HashMap<String, Arc<Grammar>>>,
    cache: Mutex<HashMap<(DocumentId, String), Checkpoints>>,
}
impl Default for FeatureSyntaxEngine {
    fn default() -> Self {
        Self::new(DEFAULT_LIMIT)
    }
}
impl FeatureSyntaxEngine {
    pub fn new(limit_bytes: u64) -> Self {
        Self {
            limit: limit_bytes,
            external: vec![],
            loaded: Mutex::default(),
            cache: Mutex::default(),
        }
    }
    pub fn suspended<S: DocumentSnapshotReader>(&self, s: &S) -> bool {
        s.byte_len() >= self.limit
    }
    pub fn loaded_count(&self) -> usize {
        self.loaded.lock().map_or(0, |m| m.len())
    }
    pub fn register_pack(&mut self, json: &str) -> EditorResult<()> {
        let invalid = || err(ErrorKind::UnsupportedFeature);
        if json.len() > 256 * 1024 {
            return Err(invalid());
        }
        let mut g: Grammar = serde_json::from_str(json).map_err(|_| invalid())?;
        if g.insensitive {
            g.keywords = g
                .keywords
                .into_iter()
                .map(|k| k.to_ascii_lowercase())
                .collect();
        }
        if g.id.is_empty()
            || !g
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
            || self.supported_languages().contains(&g.id)
            || g.extensions.is_empty()
            || g.comment
                .iter()
                .chain(g.block.iter().flatten())
                .any(|s| s.is_empty() || s.len() > 32 || s.contains(['\r', '\n']))
            || g.extensions.iter().any(|e| {
                e.is_empty()
                    || e.eq_ignore_ascii_case("h")
                    || e.contains(['/', '\\', '.'])
                    || self
                        .detect_language(Some(&format!("x.{e}")), None)
                        .is_some()
                    || e.eq_ignore_ascii_case("txt")
            })
        {
            return Err(invalid());
        }
        self.external.push(Arc::new(g));
        Ok(())
    }
    fn grammar(&self, id: &str) -> EditorResult<Arc<Grammar>> {
        let mut entries = self
            .loaded
            .lock()
            .map_err(|_| err(ErrorKind::InternalInvariant))?;
        if let Some(g) = entries.get(id) {
            return Ok(g.clone());
        }
        let g = if let Some(g) = self.external.iter().find(|g| g.id == id) {
            g.clone()
        } else {
            let source = INDEX
                .iter()
                .find(|e| e.0 == id)
                .ok_or_else(|| err(ErrorKind::UnsupportedFeature))?
                .3;
            Arc::new(serde_json::from_str(source).map_err(|_| err(ErrorKind::InternalInvariant))?)
        };
        entries.insert(id.into(), g.clone());
        Ok(g)
    }
    pub fn close_document(&self, id: DocumentId) {
        if let Ok(mut m) = self.cache.lock() {
            m.retain(|(d, _), _| *d != id)
        }
    }
    /// Only carry checkpoints for a known edit to the exact cached revision.
    pub fn edited(&self, id: DocumentId, old: Revision, new: Revision, first_changed: LineIndex) {
        if let Ok(mut m) = self.cache.lock() {
            for ((doc, _), entry) in m.iter_mut() {
                if *doc == id && entry.revision == old && new > old {
                    entry.states.retain(|n, _| *n <= first_changed.0);
                    entry.revision = new;
                }
            }
        }
    }
    pub fn auto_indent(&self, id: &str, prefix: &str, unit: &str) -> String {
        let mut indent: String = prefix
            .chars()
            .take_while(|c| matches!(c, ' ' | '\t'))
            .collect();
        if id != "plaintext"
            && (prefix.trim_end().ends_with(['{', '[', '('])
                || matches!(id, "python" | "yaml") && prefix.trim_end().ends_with(':'))
            && unit.chars().all(|c| matches!(c, ' ' | '\t'))
        {
            indent.push_str(unit)
        }
        indent
    }
    /// Both the input and return columns are relative to the complete line.
    pub fn matching_bracket<S: DocumentSnapshotReader>(
        &self,
        s: &S,
        id: &str,
        at: LineUtf16Pos,
        token: &CancellationToken,
    ) -> EditorResult<Option<LineUtf16Pos>> {
        poll(token)?;
        if id == "plaintext" || self.suspended(s) {
            return Ok(None);
        }
        let g = self.grammar(id)?;
        let mut mode = Mode::default();
        let mut stack = Vec::new();
        for n in 0..s.line_count() {
            let line = LineIndex(n);
            let text = read(s, line, token)?;
            let spans = lex(&g, &text, &mut mode, token)?;
            let mut units = text.encode_utf16().enumerate();
            for span in spans
                .into_iter()
                .filter(|t| t.kind == TokenKind::Punctuation)
            {
                let pos = LineUtf16Pos {
                    line,
                    col: LineUtf16Col(span.utf16_start),
                };
                let Some((_, ch)) = units.find(|(n, _)| *n == span.utf16_start as usize) else {
                    break;
                };
                let close = match ch as u8 {
                    b'(' => b')',
                    b'[' => b']',
                    b'{' => b'}',
                    b')' | b']' | b'}' => {
                        if let Some((expected, open)) = stack.pop() {
                            if expected == ch as u8 {
                                if open == at {
                                    return Ok(Some(pos));
                                }
                                if pos == at {
                                    return Ok(Some(open));
                                }
                            } else {
                                stack.clear()
                            }
                        }
                        continue;
                    }
                    _ => continue,
                };
                stack.push((close, pos));
            }
        }
        Ok(None)
    }
}

impl SyntaxService for FeatureSyntaxEngine {
    fn detect_language(&self, name: Option<&str>, first: Option<&str>) -> Option<String> {
        let ext = name
            .and_then(|p| p.rsplit(['/', '\\']).next()?.rsplit_once('.').map(|x| x.1))
            .unwrap_or("");
        if ext.eq_ignore_ascii_case("txt") || ext.eq_ignore_ascii_case("h") {
            return None;
        }
        if let Some(e) = INDEX
            .iter()
            .find(|e| e.1.iter().any(|x| ext.eq_ignore_ascii_case(x)))
        {
            return Some(e.0.into());
        }
        if let Some(e) = self
            .external
            .iter()
            .find(|e| e.extensions.iter().any(|x| ext.eq_ignore_ascii_case(x)))
        {
            return Some(e.id.clone());
        }
        let line = first?.strip_prefix("#!")?;
        if line.len() > 256 {
            return None;
        }
        let mut it = line.split_ascii_whitespace();
        let mut cmd = it.next()?.rsplit('/').next()?;
        if cmd == "env" {
            cmd = it.next()?;
            if cmd == "-S" {
                cmd = it.next()?;
            }
        }
        INDEX
            .iter()
            .find(|e| e.2.contains(&cmd))
            .map(|e| e.0.into())
            .or_else(|| {
                self.external
                    .iter()
                    .find(|g| g.interpreters.iter().any(|x| x == cmd))
                    .map(|g| g.id.clone())
            })
    }
    fn supported_languages(&self) -> Vec<String> {
        std::iter::once("plaintext".into())
            .chain(INDEX.iter().map(|e| e.0.into()))
            .chain(self.external.iter().map(|e| e.id.clone()))
            .collect()
    }
    fn highlight_lines<S: DocumentSnapshotReader>(
        &self,
        s: &S,
        id: &str,
        lines: Range<LineIndex>,
        stamp: JobStamp,
        cancel: &CancellationToken,
    ) -> EditorResult<Vec<LineHighlights>> {
        validate(s, &lines, stamp, JobKind::SyntaxHighlight, cancel)?;
        if id == "plaintext" || self.suspended(s) || lines.is_empty() {
            return Ok(vec![]);
        }
        let g = self.grammar(id)?;
        let key = (s.id(), id.to_owned());
        let lock = || {
            self.cache
                .lock()
                .map_err(|_| err(ErrorKind::InternalInvariant))
        };
        let (first, mut mode) = lock()?
            .get(&key)
            .filter(|v| v.revision == stamp.revision)
            .and_then(|v| v.states.range(..=lines.start.0).next_back())
            .map(|(n, m)| (*n, m.clone()))
            .unwrap_or_default();
        let mut updates = BTreeMap::new();
        let mut out = Vec::new();
        for n in first..lines.end.0 {
            let line = LineIndex(n);
            let text = read(s, line, cancel)?;
            let spans = lex(&g, &text, &mut mode, cancel)?;
            if n >= lines.start.0 {
                out.push(LineHighlights { stamp, line, spans });
            }
            if (n + 1) % 64 == 0 || n + 1 == lines.end.0 {
                updates.insert(n + 1, mode.clone());
            }
        }
        poll(cancel)?;
        let mut cache = lock()?;
        if cache.len() >= 32 && !cache.contains_key(&key) {
            cache.clear()
        }
        let entry = cache.entry(key).or_insert_with(|| Checkpoints {
            revision: stamp.revision,
            states: BTreeMap::new(),
        });
        if entry.revision < stamp.revision {
            entry.states.clear();
            entry.revision = stamp.revision;
        }
        if entry.revision == stamp.revision {
            entry.states.extend(updates);
            while entry.states.len() > 4096 {
                entry.states.pop_first();
            }
        }
        Ok(out)
    }
}
