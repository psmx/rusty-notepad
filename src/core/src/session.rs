//! Profile-local recovery. Drafts are immutable and published before the manifest.
use super::*;
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};
static SEQ: AtomicU64 = AtomicU64::new(1);

pub struct FileSessionStore {
    dir: PathBuf,
    enabled: bool,
}
fn draft_name(path: &Path) -> bool {
    let Some(s) = path.to_str() else { return false };
    s.strip_prefix("rusty-draft-")
        .and_then(|s| s.strip_suffix(".utf8"))
        .is_some_and(|s| {
            let mut fields = s.split('-');
            (0..3).all(|_| {
                fields
                    .next()
                    .is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
            }) && fields.next().is_none()
        })
}
fn validate(s: &SessionSnapshot) -> EditorResult<()> {
    for w in &s.windows {
        if w.active_tab >= w.tabs.len().max(1)
            || w.tabs.iter().any(|t| {
                (t.is_dirty && t.draft_file.is_none())
                    || t.draft_file.as_deref().is_some_and(|p| !draft_name(p))
            })
        {
            return Err(invalid());
        }
    }
    Ok(())
}
impl FileSessionStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            enabled: true,
        }
    }
    pub fn set_enabled(&mut self, enabled: bool) -> EditorResult<()> {
        self.enabled = enabled;
        if !enabled {
            self.wipe_all_local_snapshots()?
        }
        Ok(())
    }
    fn manifest(&self) -> PathBuf {
        self.dir.join("rusty-session.json")
    }
    /// Returns only a relative token. Never resolve a draft outside this profile.
    pub fn save_draft(&self, snap: &CoreSnapshot) -> EditorResult<PathBuf> {
        if !self.enabled {
            return Err(err(ErrorKind::UnsupportedFeature));
        }
        fs::create_dir_all(&self.dir).map_err(disk::io_error)?;
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let name = PathBuf::from(format!(
            "rusty-draft-{}-{time}-{}.utf8",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        disk::atomic(
            &self.dir.join(&name),
            None,
            false,
            &CancellationToken::none(),
            |out| {
                let mut result = Ok(());
                snap.root.visit(0..snap.root.len(), &mut |s| {
                    result = out.put(s.as_bytes());
                    result.is_ok()
                });
                result
            },
        )?;
        Ok(name)
    }
    pub fn load_draft(&self, name: &Path) -> EditorResult<String> {
        if !self.enabled || !draft_name(name) {
            return Err(invalid());
        }
        let path = self.dir.join(name);
        if !fs::symlink_metadata(&path)
            .map_err(disk::io_error)?
            .is_file()
        {
            return Err(err(ErrorKind::AccessDenied));
        }
        fs::read_to_string(path).map_err(disk::io_error)
    }
    fn wipe_files(&self) -> EditorResult<()> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(disk::io_error(e)),
        };
        for entry in entries {
            let entry = entry.map_err(disk::io_error)?;
            let file = PathBuf::from(entry.file_name());
            if draft_name(&file) || file == Path::new("rusty-session.json") {
                fs::remove_file(entry.path()).map_err(disk::io_error)?
            }
        }
        Ok(())
    }
}
impl SessionStore for FileSessionStore {
    fn save_session(&self, s: &SessionSnapshot) -> EditorResult<()> {
        if !self.enabled {
            return Ok(());
        }
        validate(s)?;
        let previous = self.load_session()?;
        for tab in s.windows.iter().flat_map(|w| &w.tabs) {
            if let Some(file) = &tab.draft_file
                && !fs::symlink_metadata(self.dir.join(file))
                    .map_err(disk::io_error)?
                    .is_file()
            {
                return Err(invalid());
            }
        }
        let bytes = serde_json::to_vec(s).map_err(|_| invalid())?;
        fs::create_dir_all(&self.dir).map_err(disk::io_error)?;
        disk::atomic(
            &self.manifest(),
            None,
            true,
            &CancellationToken::none(),
            |out| out.put(&bytes),
        )?;
        // Collect only drafts superseded by this manifest. A concurrent or interrupted
        // writer may still own other staged drafts in the same profile.
        if let Some(previous) = previous {
            let keep: std::collections::HashSet<_> = s
                .windows
                .iter()
                .flat_map(|w| &w.tabs)
                .filter_map(|t| t.draft_file.as_ref())
                .collect();
            for file in previous
                .windows
                .iter()
                .flat_map(|w| &w.tabs)
                .filter_map(|t| t.draft_file.as_ref())
            {
                if !keep.contains(file) {
                    let _ = fs::remove_file(self.dir.join(file));
                }
            }
        }
        Ok(())
    }
    fn load_session(&self) -> EditorResult<Option<SessionSnapshot>> {
        if !self.enabled {
            return Ok(None);
        }
        let data = match fs::read(self.manifest()) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            result => result.map_err(disk::io_error)?,
        };
        let s = serde_json::from_slice(&data).map_err(|_| invalid())?;
        validate(&s)?;
        Ok(Some(s))
    }
    fn wipe_all_local_snapshots(&self) -> EditorResult<()> {
        self.wipe_files()
    }
}

impl FileSessionStore {
    /// Capture UI-owned positions along with the engine's immutable content.
    pub fn capture_tab(
        &self,
        engine: &CoreEngine,
        id: DocumentId,
        selection: SelectionSet,
        scroll_line: LineIndex,
        scroll_x_px: i32,
    ) -> EditorResult<SessionTabSnapshot> {
        if !self.enabled {
            return Err(err(ErrorKind::UnsupportedFeature));
        }
        let m = engine.metadata(id)?;
        let is_dirty = m.is_dirty();
        let draft_file = if is_dirty {
            Some(self.save_draft(&engine.snapshot(id)?)?)
        } else {
            None
        };
        Ok(SessionTabSnapshot {
            path: m.path,
            draft_file,
            display_name: m.display_name,
            encoding: m.encoding,
            doc_mode: m.doc_mode,
            paragraph_dir: m.paragraph_dir,
            selection,
            scroll_line,
            scroll_x_px,
            is_dirty,
        })
    }
    /// A restored draft never silently overwrites a file that might have changed while closed.
    /// Return clamped view state alongside the fresh document identity.
    pub fn restore_tab(
        &self,
        engine: &mut CoreEngine,
        tab: &SessionTabSnapshot,
        cancel: &CancellationToken,
    ) -> EditorResult<(DocumentMetadata, SessionTabSnapshot)> {
        check(cancel)?;
        if !self.enabled {
            return Err(err(ErrorKind::UnsupportedFeature));
        }
        let id = if let Some(token) = &tab.draft_file {
            let raw = self.load_draft(token)?;
            check(cancel)?;
            let mut doc = Document::empty(
                DocumentId::next_unique(),
                ContentStateId::next_unique(),
                tab.encoding,
                LineEndingKind::Crlf,
            );
            let mut rest = raw.as_str();
            while !rest.is_empty() {
                check(cancel)?;
                let cut = rest.floor_char_boundary(rest.len().min(65536));
                doc.root = doc.root.join(Rope::from_str(&rest[..cut]));
                rest = &rest[cut..];
            }
            check(cancel)?;
            if doc.root.stats().breaks() >= u32::MAX as usize {
                return Err(err(ErrorKind::UnsupportedFeature));
            }
            doc.meta.path = tab.path.clone();
            doc.meta.display_name = tab.display_name.clone();
            doc.meta.saved_content_state = Some(ContentStateId::next_unique());
            if let Some(p) = &tab.path {
                doc.meta.external_state = match p.try_exists() {
                    Ok(true) => ExternalFileState::ModifiedExternally,
                    Ok(false) => ExternalFileState::DeletedExternally,
                    Err(_) => ExternalFileState::Inaccessible,
                };
            }
            doc.sync();
            engine.register(doc).id
        } else if tab.is_dirty {
            return Err(invalid());
        } else if let Some(path) = &tab.path {
            engine.open_file(path, Some(tab.encoding), cancel)?.id
        } else {
            engine.create_empty(tab.encoding, LineEndingKind::Crlf).id
        };
        let doc = engine.doc_mut(id)?;
        doc.meta.doc_mode = tab.doc_mode.clone();
        doc.meta.paragraph_dir = tab.paragraph_dir;
        let mut view = tab.clone();
        let snap = doc.snapshot();
        view.selection = snap.safe_selection(tab.selection.clone());
        view.scroll_line = LineIndex(tab.scroll_line.0.min(snap.line_count() - 1));
        view.scroll_x_px = tab.scroll_x_px.max(0);
        view.is_dirty = doc.meta.is_dirty();
        doc.selection = view.selection.clone();
        Ok((doc.meta.clone(), view))
    }
}
