//! The host supplies draft IO, so this crate never resolves recovery paths or writes files.
use super::*;
type Capture<E> =
    Box<dyn Fn(&E, DocumentId, SelectionSet, LineIndex, i32) -> EditorResult<SessionTabSnapshot>>;
type Restore<E> = Box<
    dyn Fn(
        &mut E,
        &SessionTabSnapshot,
        &CancellationToken,
    ) -> EditorResult<(DocumentMetadata, SessionTabSnapshot)>,
>;
pub(super) struct Recovery<E> {
    capture: Capture<E>,
    restore: Restore<E>,
}
impl<E: DocumentEngine, L: LocalizationService, S: SearchService> UiApp<E, L, S> {
    pub fn with_recovery(
        mut self,
        capture: impl Fn(
            &E,
            DocumentId,
            SelectionSet,
            LineIndex,
            i32,
        ) -> EditorResult<SessionTabSnapshot>
        + 'static,
        restore: impl Fn(
            &mut E,
            &SessionTabSnapshot,
            &CancellationToken,
        ) -> EditorResult<(DocumentMetadata, SessionTabSnapshot)>
        + 'static,
    ) -> Self {
        self.recovery = Some(Recovery {
            capture: Box::new(capture),
            restore: Box::new(restore),
        });
        self
    }
    pub fn checkpoint(&self) -> EditorResult<bool> {
        if self.settings.tabs_and_session.startup_behavior
            != StartupBehavior::RestorePreviousSession
        {
            return Ok(false);
        }
        let (Some(store), Some(adapter)) = (self.session_store(), &self.recovery) else {
            return Ok(false);
        };
        // Never supersede drafts this controller did not load, including from another instance.
        if std::env::args_os().skip(1).any(|a| a == "--new-window") {
            return Ok(false);
        }
        let previous = store.load_session()?;
        if previous != *self.saved_session.borrow() {
            return Ok(false);
        }
        let mut tabs = Vec::new();
        for t in &self.tabs {
            let mut snap = (adapter.capture)(
                &self.engine,
                t.id,
                SelectionSet { primary: t.sel },
                LineIndex(t.top),
                t.scroll_x.round() as i32,
            )?;
            snap.paragraph_dir = t.direction;
            snap.doc_mode = if let Some(l) = &t.language {
                DocumentMode::Code(l.clone())
            } else if t.markdown {
                DocumentMode::Markdown
            } else {
                DocumentMode::PlainText
            };
            tabs.push(snap);
        }
        let (wx, wy, ww, wh, wmax) = self
            .window_placement
            .get()
            .unwrap_or((0, 0, 1120, 740, false));
        let next = SessionSnapshot {
            schema_version: 1,
            windows: vec![SessionWindowSnapshot {
                x: wx,
                y: wy,
                width: ww,
                height: wh,
                maximized: wmax,
                active_tab: self.active,
                tabs,
            }],
        };
        if store.load_session()? != previous {
            return Ok(false);
        }
        store.save_session(&next)?;
        *self.saved_session.borrow_mut() = Some(next);
        Ok(true)
    }
    /// Only replace the initial untouched scratch tab. Roll back every opened tab on error.
    pub fn restore_session(&mut self, cancel: &CancellationToken) -> EditorResult<usize> {
        if self.settings.tabs_and_session.startup_behavior
            != StartupBehavior::RestorePreviousSession
            || self.tabs.len() != 1
        {
            return Ok(0);
        }
        let original = self.metadata()?;
        if original.is_dirty() || original.path.is_some() {
            return Ok(0);
        }
        let (Some(store), Some(adapter)) = (self.session_store(), &self.recovery) else {
            return Ok(0);
        };
        let Some(session) = store.load_session()? else {
            return Ok(0);
        };
        if session.schema_version != 1 || session.windows.len() != 1 {
            return Err(error(ErrorKind::UnsupportedFeature));
        }
        let window = &session.windows[0];
        if window.tabs.is_empty() {
            return Ok(0);
        }
        if window.active_tab >= window.tabs.len() {
            return Err(invalid());
        }
        let mut restored = Vec::new();
        let result = (|| {
            for t in &window.tabs {
                if cancel.is_cancelled() {
                    return Err(error(ErrorKind::Cancelled));
                }
                let (m, view) = (adapter.restore)(&mut self.engine, t, cancel)?;
                let mut tab = Tab::new(m.id, view.paragraph_dir);
                tab.sel = view.selection.primary;
                tab.top = view.scroll_line.0;
                tab.scroll_x = view.scroll_x_px.max(0) as f32;
                match view.doc_mode {
                    DocumentMode::Code(lang) => tab.language = Some(lang),
                    DocumentMode::Markdown => tab.markdown = true,
                    _ => {}
                }
                restored.push(tab);
            }
            self.engine.close(original.id)
        })();
        if let Err(e) = result {
            for t in restored {
                let _ = self.engine.close(t.id);
            }
            return Err(e);
        }
        self.active = window.active_tab;
        self.tabs = restored;
        if window.width >= 320 && window.height >= 200 {
            self.window_placement.set(Some((
                window.x,
                window.y,
                window.width,
                window.height,
                window.maximized,
            )));
        }
        *self.saved_session.borrow_mut() = Some(session);
        Ok(self.tabs.len())
    }
    pub fn clear_session(&self) -> EditorResult<()> {
        self.session_store()
            .ok_or_else(|| error(ErrorKind::UnsupportedFeature))?
            .wipe_all_local_snapshots()?;
        *self.saved_session.borrow_mut() = None;
        Ok(())
    }
}
