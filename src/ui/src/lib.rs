//! Native editor and headless controller. The host owns service construction and settings persistence.
use contracts::*;
pub use notepad_contracts as contracts;
use std::path::{Path, PathBuf};
mod access;
mod chrome;
mod native;
mod overlays;
mod platform;
mod popup;
mod printing;
mod sessions;
mod theme;
mod tools;
#[cfg(windows)]
mod updates;
mod view;

#[derive(Clone)]
struct Tab {
    // Only a single, non-linebreaking revision may reuse untouched visible layouts.
    local_edit: Option<(Revision, Revision, u32)>,
    language: Option<String>,
    spell: bool,
    markdown: bool,
    show_line_numbers: bool,
    pending_encoding: Option<TextEncoding>,
    pending_eol: Option<LineEndingKind>,
    id: DocumentId,
    sel: Selection,
    top: u32,
    offset: u32,
    scroll_x: f32,
    scroll_y: f32,
    direction: ParagraphDirection,
}

impl Tab {
    fn new(id: DocumentId, direction: ParagraphDirection) -> Self {
        Self {
            local_edit: None,
            language: None,
            spell: false,
            markdown: false,
            show_line_numbers: false,
            pending_encoding: None,
            pending_eol: None,
            id,
            sel: Selection::default(),
            top: 0,
            offset: 0,
            scroll_x: 0.0,
            scroll_y: 0.0,
            direction,
        }
    }
}

#[derive(Clone, Debug)]
pub enum CloseChoice {
    Cancel,
    Discard,
    Save(Option<PathBuf>),
}

type Launcher = Box<dyn Fn(Option<&Path>) -> EditorResult<()>>;
type LocaleLoader<L> = Box<dyn Fn(&str) -> Option<L>>;
pub(crate) type WindowPlacement = (i32, i32, u32, u32, bool);
type PendingOpen<E> = Box<dyn FnMut(&mut E) -> Option<EditorResult<DocumentMetadata>>>;
pub struct UiApp<E: DocumentEngine, L: LocalizationService, S: SearchService> {
    saved_session: std::cell::RefCell<Option<SessionSnapshot>>,
    window_placement: std::cell::Cell<Option<WindowPlacement>>,
    recovery: Option<sessions::Recovery<E>>,
    tools: tools::Tools<E::Snapshot>,
    engine: E,
    locale: L,
    locale_loader: Option<LocaleLoader<L>>,
    search: S,
    settings: AppSettings,
    tabs: Vec<Tab>,
    active: usize,
    launcher: Option<Launcher>,
    pending: std::collections::VecDeque<(PathBuf, PendingOpen<E>)>,
    recent: Vec<PathBuf>,
    closed: Vec<PathBuf>,
}

fn error(kind: ErrorKind) -> EditorError {
    EditorError::new(kind, None)
}

fn invalid() -> EditorError {
    error(ErrorKind::InvalidEditRange)
}

fn same_path(a: &Path, b: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Globalization::{CSTR_EQUAL, CompareStringOrdinal};
    let a: Vec<_> = a.as_os_str().encode_wide().collect();
    let b: Vec<_> = b.as_os_str().encode_wide().collect();
    unsafe { CompareStringOrdinal(&a, &b, true) == CSTR_EQUAL }
}

fn eol(mode: LineEndingMode) -> LineEndingKind {
    match mode {
        LineEndingMode::Crlf => LineEndingKind::Crlf,
        LineEndingMode::Lf => LineEndingKind::Lf,
        LineEndingMode::Cr => LineEndingKind::Cr,
        LineEndingMode::Mixed { dominant } => dominant,
    }
}

pub fn encoding_name(e: TextEncoding) -> String {
    match e {
        TextEncoding::Utf8 => "UTF-8".into(),
        TextEncoding::Utf8Bom => "UTF-8 BOM".into(),
        TextEncoding::Utf16Le => "UTF-16 LE".into(),
        TextEncoding::Utf16Be => "UTF-16 BE".into(),
        TextEncoding::CodePage(cp) => format!("Windows-{cp}"),
    }
}

pub fn line_ending_name(
    mode: LineEndingMode,
    override_eol: Option<LineEndingKind>,
) -> &'static str {
    let effective = override_eol.unwrap_or_else(|| eol(mode));
    match (mode, override_eol) {
        (LineEndingMode::Mixed { .. }, None) => "Mixed (CRLF/LF)",
        _ => match effective {
            LineEndingKind::Crlf | LineEndingKind::None => "Windows (CRLF)",
            LineEndingKind::Lf => "Unix (LF)",
            LineEndingKind::Cr => "Macintosh (CR)",
        },
    }
}

impl<E: DocumentEngine, L: LocalizationService, S: SearchService> UiApp<E, L, S> {
    pub fn new(mut engine: E, locale: L, search: S, settings: AppSettings) -> Self {
        let editor = &settings.editor;
        let doc = engine.create_empty(editor.default_encoding, editor.default_line_ending);
        let tabs = vec![Tab::new(doc.id, editor.paragraph_direction)];
        Self {
            saved_session: Default::default(),
            window_placement: std::cell::Cell::new(None),
            recovery: None,
            tools: Default::default(),
            engine,
            locale,
            locale_loader: None,
            search,
            settings,
            tabs,
            active: 0,
            launcher: None,
            pending: Default::default(),
            recent: vec![],
            closed: vec![],
        }
    }

    pub fn with_locale_loader(mut self, f: impl Fn(&str) -> Option<L> + 'static) -> Self {
        self.locale_loader = Some(Box::new(f));
        self
    }

    pub fn set_ui_language(&mut self, tag: &str) -> bool {
        self.settings.localization.ui_language = tag.to_owned();
        if let Some(loader) = &self.locale_loader
            && let Some(next) = loader(tag)
        {
            self.locale = next;
            return true;
        }
        false
    }

    pub fn can_undo(&self) -> bool {
        self.engine.can_undo(self.id())
    }

    pub fn can_redo(&self) -> bool {
        self.engine.can_redo(self.id())
    }

    pub(crate) fn set_window_placement(&self, x: i32, y: i32, w: u32, h: u32, maximized: bool) {
        if w >= 320 && h >= 200 {
            self.window_placement.set(Some((x, y, w, h, maximized)));
        }
    }

    pub(crate) fn saved_window_placement(&self) -> Option<WindowPlacement> {
        self.window_placement.get()
    }

    pub fn settings(&self) -> &AppSettings {
        &self.settings
    }

    pub fn apply_settings(&mut self, s: AppSettings) {
        self.settings = s;
        if !self.settings.tabs_and_session.recent_files_enabled {
            self.recent.clear()
        }
    }

    pub fn active_index(&self) -> usize {
        self.active
    }

    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    pub fn activate(&mut self, index: usize) -> bool {
        if index >= self.tabs.len() {
            return false;
        }
        self.active = index;
        true
    }

    pub fn reorder(&mut self, from: usize, to: usize) -> bool {
        if from >= self.tabs.len() || to >= self.tabs.len() {
            return false;
        }
        let id = self.id();
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        self.active = self.tabs.iter().position(|t| t.id == id).unwrap_or(0);
        true
    }

    fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    pub fn id(&self) -> DocumentId {
        self.tab().id
    }

    pub fn metadata(&self) -> EditorResult<DocumentMetadata> {
        self.engine.metadata(self.id())
    }

    pub fn snapshot(&self) -> EditorResult<E::Snapshot> {
        self.engine.snapshot(self.id())
    }

    pub fn selection(&self) -> Selection {
        self.tab().sel
    }

    pub fn new_tab(&mut self) -> DocumentId {
        let e = &self.settings.editor;
        let id = self
            .engine
            .create_empty(e.default_encoding, e.default_line_ending)
            .id;
        self.tabs.push(Tab::new(id, e.paragraph_direction));
        self.active = self.tabs.len() - 1;
        id
    }

    fn remember(&mut self, p: &Path) {
        let cfg = &self.settings.tabs_and_session;
        if cfg.recent_files_enabled {
            self.recent.retain(|x| x != p);
            self.recent.insert(0, p.into());
            self.recent.truncate(cfg.recent_files_max)
        }
    }

    pub fn recent(&self) -> &[PathBuf] {
        &self.recent
    }

    /// The host starts the worker. Poll only on the UI thread, preserving argument order.
    pub fn queue_open(
        &mut self,
        path: PathBuf,
        poll: impl FnMut(&mut E) -> Option<EditorResult<DocumentMetadata>> + 'static,
    ) {
        self.pending.push_back((path, Box::new(poll)));
    }
    pub fn poll_open(&mut self) -> Option<EditorResult<DocumentId>> {
        let (_, poll) = self.pending.front_mut()?;
        let result = poll(&mut self.engine)?;
        let (path, _) = self.pending.pop_front()?;
        Some(result.and_then(|doc| self.attach_open(&path, doc)))
    }
    pub fn open(&mut self, path: &Path) -> EditorResult<DocumentId> {
        let absolute = std::path::absolute(path).map_err(|_| error(ErrorKind::IoFailure))?;
        let path = absolute.as_path();
        for (i, t) in self.tabs.iter().enumerate() {
            if self
                .engine
                .metadata(t.id)?
                .path
                .as_deref()
                .is_some_and(|p| same_path(p, path))
            {
                self.active = i;
                return Ok(t.id);
            }
        }
        let doc = self
            .engine
            .open_file(path, None, &CancellationToken::none())?;
        self.attach_open(path, doc)
    }
    fn attach_open(&mut self, path: &Path, doc: DocumentMetadata) -> EditorResult<DocumentId> {
        // A user may have opened the same file or started typing while the worker ran.
        for (i, t) in self.tabs.iter().enumerate() {
            if self
                .engine
                .metadata(t.id)?
                .path
                .as_deref()
                .is_some_and(|p| same_path(p, path))
            {
                self.engine.close(doc.id)?;
                self.active = i;
                return Ok(t.id);
            }
        }
        let old = self.metadata()?;
        let replace =
            self.tabs.len() == 1 && old.path.is_none() && !old.is_dirty() && old.byte_len == 0;
        let mut tab = Tab::new(doc.id, self.settings.editor.paragraph_direction);
        tab.markdown = self.settings.formatting.markdown_formatting_enabled
            && path.extension().is_some_and(|ext| {
                ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown")
            });
        if self.settings.developer.code_mode_default == CodeModeDefault::AutoByExtension
            && !tab.markdown
        {
            tab.language = self.detected(&doc.display_name);
            if tab.language.is_some() && self.settings.developer.show_line_numbers_in_code_mode {
                tab.show_line_numbers = true;
            }
        }
        if replace && self.engine.close(old.id).is_ok() {
            self.tabs[0] = tab
        } else {
            self.tabs.push(tab);
            self.active = self.tabs.len() - 1;
        }
        self.remember(path);
        let snap = self.snapshot()?;
        if !doc.is_read_only
            && snap.line_byte_range(LineIndex(0)) == Some(ByteOffset(0)..ByteOffset(4))
        {
            let mut prefix = vec![];
            snap.read_bytes(ByteOffset(0)..ByteOffset(4), &mut prefix)?;
            if prefix == b".LOG" {
                self.tab_mut().sel = Selection::caret(ByteOffset(snap.byte_len()));
                let nl = eol(doc.line_ending).as_str();
                self.insert_text(&format!("{nl}{}{nl}", platform::timestamp()))?;
            }
        }
        Ok(doc.id)
    }

    pub fn save_as(&mut self, path: &Path) -> EditorResult<SaveOutcome> {
        self.save_to(Some(path.into()))
    }

    pub fn save(&mut self) -> EditorResult<SaveOutcome> {
        self.save_to(None)
    }

    fn save_to(&mut self, target_path: Option<PathBuf>) -> EditorResult<SaveOutcome> {
        let target_encoding = self.tab().pending_encoding;
        let target_line_ending = self.tab().pending_eol;
        let saved = self.engine.save(
            self.id(),
            SaveOptions {
                target_path,
                target_encoding,
                target_line_ending,
                ..Default::default()
            },
            &CancellationToken::none(),
        )?;
        if let SaveOutcome::Saved { path, .. } = &saved {
            self.tab_mut().pending_encoding = None;
            self.tab_mut().pending_eol = None;
            self.remember(path)
        }
        Ok(saved)
    }

    pub fn set_line_ending(&mut self, kind: LineEndingKind) -> EditorResult<()> {
        let snap = self.snapshot()?;
        let line_count = snap.line_count();
        let mut edits = Vec::new();
        let nl = kind.as_str();
        for i in 0..line_count {
            let li = LineIndex(i);
            if let Some(cur) = snap.line_ending_at(li)
                && cur != kind
                && let Some(r) = snap.line_byte_range(li)
            {
                let end_len = cur.as_str().len() as u64;
                edits.push(TextEdit {
                    range: r.end..ByteOffset(r.end.0 + end_len),
                    replacement: nl.to_owned(),
                });
            }
        }
        if !edits.is_empty() {
            let m = self.metadata()?;
            let batch = EditBatch {
                doc_id: m.id,
                expected_revision: m.revision,
                edits,
                undo_policy: UndoGroupingPolicy::AtomicTransaction("Convert line endings".into()),
                selection_before: SelectionSet {
                    primary: self.selection(),
                },
                selection_after: None,
            };
            let out = self.engine.apply_edit_batch(batch)?;
            self.tab_mut().sel = out.selection.primary;
            self.tab_mut().local_edit = None;
        }
        self.tab_mut().pending_eol = Some(kind);
        Ok(())
    }

    pub fn set_encoding(&mut self, encoding: TextEncoding) {
        self.tab_mut().pending_encoding = Some(encoding);
    }

    // Calling close on the final document keeps the controller usable with a new blank tab.
    pub fn close_tab(&mut self, choice: CloseChoice) -> EditorResult<bool> {
        let m = self.metadata()?;
        if m.is_dirty() {
            match choice {
                CloseChoice::Cancel => return Ok(false),
                CloseChoice::Discard => {}
                CloseChoice::Save(p) => {
                    if p.is_none() && m.path.is_none() {
                        return Ok(false);
                    }
                    let saved = self.save_to(p)?;
                    if !matches!(saved, SaveOutcome::Saved { saved_state, .. } if saved_state == m.content_state)
                        || self.metadata()?.is_dirty()
                    {
                        return Ok(false);
                    }
                }
            }
        }
        self.engine.close(m.id)?;
        if let Some(path) = m.path {
            self.closed.push(path);
            if self.closed.len() > 32 {
                self.closed.remove(0);
            }
        }
        self.tabs.remove(self.active);
        if self.tabs.is_empty() {
            self.new_tab();
        } else {
            self.active = self.active.min(self.tabs.len() - 1)
        }
        Ok(true)
    }

    pub fn select(&mut self, s: Selection) -> EditorResult<()> {
        let snap = self.snapshot()?;
        if ![s.active, s.anchor]
            .iter()
            .all(|&p| p.0 <= snap.byte_len() && snap.byte_to_line_utf16(p).is_some())
        {
            return Err(invalid());
        }
        self.tab_mut().sel = s;
        Ok(())
    }

    pub fn selected_text(&self) -> EditorResult<String> {
        let mut text = String::new();
        self.snapshot()?
            .visit_utf8_chunks(self.selection().ordered_range(), &mut |s| {
                text.push_str(s);
                true
            })?;
        Ok(text)
    }

    pub fn insert_text(&mut self, text: &str) -> EditorResult<()> {
        self.replace(
            self.selection().ordered_range(),
            text,
            UndoGroupingPolicy::NewGroup,
        )
    }

    fn replace(
        &mut self,
        range: std::ops::Range<ByteOffset>,
        text: &str,
        undo_policy: UndoGroupingPolicy,
    ) -> EditorResult<()> {
        let m = self.metadata()?;
        if m.is_read_only {
            return Err(error(ErrorKind::ReadOnlyFile));
        }
        if range.is_empty() && text.is_empty() {
            return Ok(());
        }
        let changed = if text.contains(['\r', '\n']) {
            None
        } else {
            let s = self.snapshot()?;
            let a = s.byte_to_line_utf16(range.start);
            let b = if range.is_empty() {
                a
            } else {
                s.byte_to_line_utf16(range.end)
            };
            a.zip(b)
                .filter(|(a, b)| a.line == b.line)
                .map(|(a, _)| a.line.0)
        };
        let pos = ByteOffset(range.start.0 + text.len() as u64);
        let batch = EditBatch {
            doc_id: m.id,
            expected_revision: m.revision,
            edits: vec![TextEdit {
                range,
                replacement: text.into(),
            }],
            undo_policy,
            selection_before: SelectionSet {
                primary: self.selection(),
            },
            selection_after: Some(SelectionSet {
                primary: Selection::caret(pos),
            }),
        };
        let result = self.engine.apply_edit_batch(batch)?;
        self.tab_mut().local_edit = changed.map(|line| (m.revision, result.new_revision, line));
        self.tab_mut().sel = result.selection.primary;
        Ok(())
    }

    pub fn undo(&mut self) -> EditorResult<bool> {
        let r = self.engine.undo(self.id())?;
        self.history(r)
    }

    pub fn redo(&mut self) -> EditorResult<bool> {
        let r = self.engine.redo(self.id())?;
        self.history(r)
    }

    fn history(&mut self, r: Option<EditOutcome>) -> EditorResult<bool> {
        if let Some(out) = r {
            self.tab_mut().sel = out.selection.primary;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub fn find(&mut self, text: &str, backwards: bool) -> EditorResult<Option<SearchMatch>> {
        let q = SearchQuery {
            pattern: text.into(),
            mode: SearchMode::PlainText,
            case_sensitive: false,
            whole_word: false,
            wrap_around: true,
            direction: if backwards {
                SearchDirection::Backward
            } else {
                SearchDirection::Forward
            },
        };
        self.find_query(&q, &CancellationToken::none())
    }

    pub fn find_query(
        &mut self,
        q: &SearchQuery,
        cancel: &CancellationToken,
    ) -> EditorResult<Option<SearchMatch>> {
        if q.pattern.is_empty() {
            return Ok(None);
        }
        let snap = self.snapshot()?;
        let r = self.selection().ordered_range();
        let origin = if q.direction == SearchDirection::Backward {
            r.start
        } else {
            r.end
        };
        let found = self.search.find_next(&snap, q, origin, cancel)?;
        if cancel.is_cancelled() {
            return Err(error(ErrorKind::Cancelled));
        }
        if let Some(hit) = &found {
            if hit.doc_id != self.id() || hit.revision != snap.revision() {
                return Err(error(ErrorKind::StaleRevision {
                    expected: hit.revision,
                    actual: snap.revision(),
                }));
            }
            self.select(Selection {
                anchor: hit.byte_range.start,
                active: hit.byte_range.end,
            })?;
        }
        Ok(found)
    }

    pub fn replace_all(
        &mut self,
        q: &SearchQuery,
        replacement: &str,
        cancel: &CancellationToken,
    ) -> EditorResult<usize> {
        if q.pattern.is_empty() {
            return Ok(0);
        }
        let (mut batch, count) =
            self.search
                .build_replace_all_batch(&self.snapshot()?, q, replacement, cancel)?;
        if cancel.is_cancelled() {
            return Err(error(ErrorKind::Cancelled));
        }
        if count > 0 {
            if batch.doc_id != self.id() {
                return Err(invalid());
            }
            batch.selection_before = SelectionSet {
                primary: self.selection(),
            };
            let result = self.engine.apply_edit_batch(batch)?;
            self.tab_mut().sel = result.selection.primary;
        }
        Ok(count)
    }

    pub fn with_window_launcher(
        mut self,
        f: impl Fn(Option<&Path>) -> EditorResult<()> + 'static,
    ) -> Self {
        self.launcher = Some(Box::new(f));
        self
    }

    fn launch_window(&self, path: Option<&Path>) -> EditorResult<()> {
        if let Some(f) = &self.launcher {
            return f(path);
        }
        let mut process = std::process::Command::new(
            std::env::current_exe().map_err(|_| error(ErrorKind::IoFailure))?,
        );
        if let Some(p) = path {
            process.arg(p);
        }
        let mut args = std::env::args_os().skip(1);
        while let Some(arg) = args.next() {
            if arg == "--profile-dir"
                && let Some(dir) = args.next()
            {
                process.arg(arg).arg(dir);
                break;
            }
        }
        process.spawn().map_err(|_| error(ErrorKind::IoFailure))?;
        Ok(())
    }

    pub fn goto_line(&mut self, line: u32) -> EditorResult<()> {
        let r = self
            .snapshot()?
            .line_byte_range(LineIndex(line.checked_sub(1).ok_or_else(invalid)?))
            .ok_or_else(invalid)?;
        self.tab_mut().sel = Selection::caret(r.start);
        Ok(())
    }

    pub(crate) fn status_data(&self) -> EditorResult<chrome::StatusData> {
        let m = self.metadata()?;
        let s = self.snapshot()?;
        let sel = self.selection();
        let tab = self.tab();
        let p = s.byte_to_line_utf16(sel.active).ok_or_else(invalid)?;
        let count = |b| {
            s.byte_to_utf16_doc_offset(b)
                .map(|v| v.0)
                .ok_or_else(invalid)
        };
        let total = count(ByteOffset(s.byte_len()))?;
        let selected = count(sel.active)?.abs_diff(count(sel.anchor)?);
        let line_col = theme::clean_ui_text(&self.locale.format(
            "status.line_col",
            &[
                ("line", &(p.line.0 + 1).to_string()),
                ("col", &(p.col.0 + 1).to_string()),
            ],
        ));
        let chars = if selected > 0 {
            format!(
                "{selected} of {}",
                theme::clean_ui_text(&self.locale.format_plural("status.char_count", total, &[]))
            )
        } else {
            theme::clean_ui_text(&self.locale.format_plural("status.char_count", total, &[]))
        };
        let zoom = format!("{}%", self.settings.appearance.zoom_percent);
        let line_ending = line_ending_name(m.line_ending, tab.pending_eol).to_owned();
        let encoding = encoding_name(tab.pending_encoding.unwrap_or(m.encoding));
        let mode_badge = if let Some(lang) = &tab.language {
            Some(lang.to_uppercase())
        } else if tab.markdown {
            Some("Markdown".to_owned())
        } else {
            None
        };
        let notice = if m.byte_len > self.settings.editor.large_file_guard_mb as u64 * 1024 * 1024 {
            Some(theme::clean_ui_text(
                &self.locale.text("notice.syntax.suspended"),
            ))
        } else {
            None
        };
        Ok(chrome::StatusData {
            line_col,
            chars,
            zoom,
            line_ending,
            encoding,
            mode_badge,
            notice,
        })
    }

    pub fn status(&self) -> EditorResult<String> {
        let d = self.status_data()?;
        Ok(format!(
            "  {}     {}     {}     {}     {}  ",
            d.line_col, d.chars, d.zoom, d.encoding, d.line_ending
        ))
    }
}
