//! Optional feature adapters are created by the composition root. No parser or COM dependency here.
use super::*;
use std::{
    ops::Range,
    sync::{Arc, mpsc},
};
type Syntax<S> = Arc<
    dyn Fn(
            &S,
            &str,
            Range<LineIndex>,
            JobStamp,
            &CancellationToken,
        ) -> EditorResult<Vec<LineHighlights>>
        + Send
        + Sync,
>;
type Spell<S> = Arc<
    dyn Fn(
            &S,
            &str,
            Range<LineIndex>,
            JobStamp,
            &CancellationToken,
        ) -> EditorResult<Vec<SpellDiagnostic>>
        + Send
        + Sync,
>;
type Markdown<S> = Box<dyn Fn(&S, &CancellationToken) -> EditorResult<Vec<MarkdownPreviewBlock>>>;
type Detect = Box<dyn Fn(&str) -> Option<String>>;
type Format<S> =
    Box<dyn Fn(&S, SelectionSet, CommandId, &CancellationToken) -> EditorResult<EditBatch>>;
pub(super) struct Tools<S> {
    syntax: Option<Syntax<S>>,
    detect: Option<Detect>,
    spell: Option<Spell<S>>,
    markdown: Option<Markdown<S>>,
    format: Option<Format<S>>,
    pub store: Option<Box<dyn SessionStore>>,
}
impl<S> Default for Tools<S> {
    fn default() -> Self {
        Self {
            syntax: None,
            spell: None,
            markdown: None,
            format: None,
            detect: None,
            store: None,
        }
    }
}
#[derive(Default)]
pub(super) struct Marks {
    pub syntax: Vec<LineHighlights>,
    pub spelling: Vec<SpellDiagnostic>,
}
#[derive(PartialEq)]
struct Key(DocumentId, Revision, Range<LineIndex>, Option<String>, bool);
#[derive(Default)]
pub(super) struct Worker {
    key: Option<Key>,
    seq: u64,
    pending: Option<(CancellationSource, mpsc::Receiver<EditorResult<Marks>>)>,
    pub marks: Marks,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.clear()
    }
}
impl Worker {
    fn clear(&mut self) {
        if let Some((cancel, _)) = self.pending.take() {
            cancel.cancel();
        }
        self.marks = Marks::default();
        self.key = None;
    }
    pub fn poll(&mut self) -> EditorResult<bool> {
        let Some((_, rx)) = &self.pending else {
            return Ok(false);
        };
        match rx.try_recv() {
            Ok(v) => {
                self.pending = None;
                self.marks = v?;
                Ok(true)
            }
            Err(mpsc::TryRecvError::Empty) => Ok(false),
            Err(_) => {
                self.pending = None;
                Err(error(ErrorKind::InternalInvariant))
            }
        }
    }
    pub fn update<E: DocumentEngine, L: LocalizationService, S: SearchService>(
        &mut self,
        app: &UiApp<E, L, S>,
        snap: &E::Snapshot,
        visible: u32,
    ) {
        let tab = app.tab();
        if (tab.language.is_none() && !tab.spell)
            || snap.byte_len() > app.settings.editor.large_file_guard_mb as u64 * 1024 * 1024
        {
            if self.key.is_some() {
                self.clear()
            }
            return;
        }
        let range = LineIndex(tab.top)
            ..LineIndex(
                tab.top
                    .saturating_add(visible.max(48))
                    .min(snap.line_count()),
            );
        let key = Key(
            snap.id(),
            snap.revision(),
            range.clone(),
            tab.language.clone(),
            tab.spell,
        );
        if self.key.as_ref() == Some(&key) {
            return;
        }
        self.clear();
        self.key = Some(key);
        self.seq += 1;
        let (tx, rx) = mpsc::channel();
        let source = CancellationSource::new();
        let token = source.token();
        self.pending = Some((source, rx));
        let snapshot = snap.clone();
        let syntax = app.tools.syntax.clone();
        let proof = app.tools.spell.clone();
        let tag = app.locale.active_locale().to_owned();
        let language = tab.language.clone();
        let spell = tab.spell;
        let seq = self.seq;
        // Each revision owns a separate receiver. A closed receiver cannot publish stale decorations.
        std::thread::spawn(move || {
            let process = || -> EditorResult<Marks> {
                let mut marks = Marks::default();
                let mut stamp = JobStamp {
                    doc_id: snapshot.id(),
                    revision: snapshot.revision(),
                    job_seq: seq,
                    kind: JobKind::SyntaxHighlight,
                };
                if let (Some(service), Some(lang)) = (syntax, language) {
                    marks.syntax = service(&snapshot, &lang, range.clone(), stamp, &token)?;
                    marks
                        .syntax
                        .retain(|l| l.stamp == stamp && range.contains(&l.line));
                }
                if spell && let Some(service) = proof {
                    stamp.kind = JobKind::SpellCheck;
                    marks.spelling = match service(&snapshot, &tag, range.clone(), stamp, &token) {
                        Ok(v) => v,
                        Err(e) if e.kind == ErrorKind::Cancelled => return Err(e),
                        Err(_) => Vec::new(),
                    };
                    marks
                        .spelling
                        .retain(|d| d.stamp == stamp && range.contains(&d.line));
                }
                Ok(marks)
            };
            let _ = tx.send(process());
        });
    }
}
impl<E: DocumentEngine, L: LocalizationService, S: SearchService> UiApp<E, L, S> {
    pub fn with_syntax(mut self, service: impl SyntaxService + 'static) -> Self {
        let s = Arc::new(service);
        let detect = s.clone();
        self.tools.detect = Some(Box::new(move |name| {
            detect.detect_language(Some(name), None)
        }));
        self.tools.syntax = Some(Arc::new(move |snp, lang, range, stamp, c| {
            s.highlight_lines(snp, lang, range, stamp, c)
        }));
        self
    }
    pub fn with_proofing(mut self, service: impl ProofingService + 'static) -> Self {
        self.tools.spell = Some(Arc::new(move |snp, tag, r, stamp, c| {
            service.check_lines(snp, tag, r, stamp, c)
        }));
        self
    }
    pub fn with_markdown(mut self, service: impl MarkdownService + 'static) -> Self {
        self.tools.markdown = Some(Box::new(move |s, c| service.render_preview(s, c)));
        self
    }
    pub fn with_formatter(
        mut self,
        f: impl Fn(&E::Snapshot, SelectionSet, CommandId, &CancellationToken) -> EditorResult<EditBatch>
        + 'static,
    ) -> Self {
        self.tools.format = Some(Box::new(f));
        self
    }
    pub fn with_session_store(mut self, store: impl SessionStore + 'static) -> Self {
        self.tools.store = Some(Box::new(store));
        self
    }
    pub fn session_store(&self) -> Option<&dyn SessionStore> {
        self.tools.store.as_deref()
    }
    pub(super) fn detected(&self, name: &str) -> Option<String> {
        self.tools.detect.as_ref().and_then(|f| f(name))
    }
    pub fn markdown_preview(
        &self,
        c: &CancellationToken,
    ) -> EditorResult<Vec<MarkdownPreviewBlock>> {
        let f = self
            .tools
            .markdown
            .as_ref()
            .ok_or_else(|| error(ErrorKind::UnsupportedFeature))?;
        f(&self.snapshot()?, c)
    }
    pub fn format_markdown(&mut self, cmd: CommandId) -> EditorResult<()> {
        if !self.tab().markdown {
            return Err(error(ErrorKind::UnsupportedFeature));
        }
        if let Some(format) = &self.tools.format {
            let batch = format(
                &self.snapshot()?,
                SelectionSet {
                    primary: self.selection(),
                },
                cmd,
                &CancellationToken::none(),
            )?;
            if batch.doc_id != self.id() {
                return Err(invalid());
            }
            let result = self.engine.apply_edit_batch(batch)?;
            self.tab_mut().sel = result.selection.primary;
            return Ok(());
        }
        let marker = match cmd {
            CommandId::MarkdownToggleBold => "**",
            CommandId::MarkdownToggleItalic => "*",
            CommandId::MarkdownToggleStrikethrough => "~~",
            _ => return Err(error(ErrorKind::UnsupportedFeature)),
        };
        let text = self.selected_text()?;
        let inner = text
            .strip_prefix(marker)
            .and_then(|v| v.strip_suffix(marker));
        let replacement = inner
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{marker}{text}{marker}"));
        let start = self.selection().ordered_range().start;
        self.insert_text(&replacement)?;
        self.select(Selection {
            anchor: start,
            active: ByteOffset(start.0 + replacement.len() as u64),
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use notepad_features::{CatalogLocalization, FeatureSearchEngine, FeatureSyntaxEngine};
    #[test]
    fn unavailable_spelling_keeps_syntax_and_stale_results_are_dropped() {
        let mut app = UiApp::new(
            notepad_core::CoreEngine::new(),
            CatalogLocalization::new("en-US", "en-US").unwrap(),
            FeatureSearchEngine,
            AppSettings::default(),
        )
        .with_syntax(FeatureSyntaxEngine::default());
        app.tools.spell = Some(Arc::new(|_, _, _, _, _| {
            Err(error(ErrorKind::SpellCheckerUnavailable))
        }));
        let mut worker = Worker::default();
        app.insert_text("{\"key\": 42}").unwrap();
        worker.update(&app, &app.snapshot().unwrap(), 1);
        assert!(worker.pending.is_none());
        app.tab_mut().language = Some("json".to_owned());
        app.tab_mut().spell = true;
        worker.update(&app, &app.snapshot().unwrap(), 1);
        app.insert_text(" ").unwrap();
        let snapshot = app.snapshot().unwrap();
        worker.update(&app, &snapshot, 1);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !worker.poll().unwrap() {
            assert!(std::time::Instant::now() < until);
            std::thread::sleep(std::time::Duration::from_millis(5))
        }
        assert!(
            worker
                .marks
                .syntax
                .iter()
                .any(|l| l.stamp.revision == snapshot.revision() && !l.spans.is_empty())
        );
        assert!(worker.marks.spelling.is_empty());
        app.new_tab();
        worker.update(&app, &app.snapshot().unwrap(), 1);
        assert!(worker.marks.syntax.is_empty());
    }
}
