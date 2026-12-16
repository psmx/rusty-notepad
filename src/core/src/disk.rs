use crate::{check, contracts::*, err};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::SystemTime,
};

pub(crate) fn io_error(e: io::Error) -> EditorError {
    let os = e.raw_os_error();
    let kind = match (e.kind(), os) {
        (io::ErrorKind::NotFound, _) => ErrorKind::FileNotFound,
        (io::ErrorKind::AlreadyExists, _) => ErrorKind::ExternalConflict,
        (io::ErrorKind::PermissionDenied, _) => ErrorKind::AccessDenied,
        (io::ErrorKind::StorageFull, _) | (_, Some(112 | 39)) => ErrorKind::DiskFull,
        (_, Some(206)) => ErrorKind::PathTooLong,
        _ => ErrorKind::IoFailure,
    };
    let mut error = err(kind);
    error.os_error = os.map(|n| n as u32);
    error
}
pub(crate) fn absolute(path: &Path) -> EditorResult<PathBuf> {
    if path.file_name().is_none() {
        return Err(err(ErrorKind::AccessDenied));
    }
    std::path::absolute(path).map_err(io_error)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fingerprint {
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub hash: [u8; 32],
}
impl Fingerprint {
    pub fn from(meta: &fs::Metadata, hash: Sha256) -> Self {
        Self {
            size: meta.len(),
            modified: meta.modified().ok(),
            hash: hash.finalize().into(),
        }
    }
}
pub(crate) fn inspect(
    path: &Path,
    cancel: &CancellationToken,
) -> EditorResult<Option<Fingerprint>> {
    check(cancel)?;
    let mut f = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io_error(e)),
    };
    let meta = f.metadata().map_err(io_error)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0; 65536];
    loop {
        check(cancel)?;
        let n = f.read(&mut buf).map_err(io_error)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(Some(Fingerprint::from(&meta, hash)))
}

static NEXT: AtomicU64 = AtomicU64::new(1);
struct Temporary(PathBuf, bool);
impl Drop for Temporary {
    fn drop(&mut self) {
        if self.1 {
            let _ = fs::remove_file(&self.0);
        }
    }
}
pub(crate) struct Writer {
    file: io::BufWriter<File>,
    hash: Sha256,
    pub count: u64,
}
impl Writer {
    pub fn put(&mut self, bytes: &[u8]) -> EditorResult<()> {
        self.file.write_all(bytes).map_err(io_error)?;
        self.hash.update(bytes);
        self.count += bytes.len() as u64;
        Ok(())
    }
}

/// A same-directory temporary is always closed before the guard tries to remove it.
/// A fresh destination uses a no-clobber hard link so a late creator wins safely.
pub(crate) fn atomic(
    path: &Path,
    expected: Option<&Fingerprint>,
    force: bool,
    cancel: &CancellationToken,
    write: impl FnOnce(&mut Writer) -> EditorResult<()>,
) -> EditorResult<Fingerprint> {
    check(cancel)?;
    let parent = path.parent().ok_or_else(|| err(ErrorKind::AccessDenied))?;
    let target = || match fs::symlink_metadata(path) {
        Ok(m) if !m.is_file() => Err(err(ErrorKind::AccessDenied)),
        Ok(m) if m.permissions().readonly() => Err(err(ErrorKind::ReadOnlyFile)),
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(io_error(e)),
    };
    if target()? && expected.is_none() && !force {
        return Err(err(ErrorKind::ExternalConflict));
    }
    let (mut tmp, file) = loop {
        check(cancel)?;
        let name = parent.join(format!(
            ".rusty-{}-{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match File::create_new(&name) {
            Ok(f) => break (Temporary(name, true), f),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(io_error(e)),
        }
    };
    let mut out = Writer {
        file: io::BufWriter::with_capacity(65536, file),
        hash: Sha256::new(),
        count: 0,
    };
    write(&mut out)?;
    check(cancel)?;
    out.file.flush().map_err(io_error)?;
    out.file.get_ref().sync_all().map_err(io_error)?;
    drop(out.file);
    let meta = fs::metadata(&tmp.0).map_err(io_error)?;
    let stamp = Fingerprint::from(&meta, out.hash);
    let exists = target()?;
    if !force {
        if let Some(old) = expected {
            let current = inspect(path, cancel)?.ok_or_else(|| err(ErrorKind::ExternalDeleted))?;
            if current != *old {
                return Err(err(ErrorKind::ExternalConflict));
            }
        } else if exists {
            return Err(err(ErrorKind::ExternalConflict));
        }
    }
    // CommitPoint: no cancellation checks or fallible accounting after successful publication.
    check(cancel)?;
    if exists {
        fs::rename(&tmp.0, path).map_err(io_error)?;
        tmp.1 = false;
    } else {
        let link = fs::hard_link(&tmp.0, path);
        publish_new(&mut tmp, path, link)?;
    }
    Ok(stamp)
}

fn publish_new(tmp: &mut Temporary, path: &Path, link: io::Result<()>) -> EditorResult<()> {
    match link {
        Ok(()) => Ok(()),
        Err(e)
            if e.kind() == io::ErrorKind::Unsupported
                || matches!(e.raw_os_error(), Some(1 | 50)) =>
        {
            // FAT/exFAT and some network shares lack hard links. On Windows, persist_noclobber
            // calls MoveFileExW without REPLACE_EXISTING, preserving a concurrent creator.
            let staged = tempfile::TempPath::try_from_path(tmp.0.clone()).map_err(io_error)?;
            tmp.1 = false;
            staged
                .persist_noclobber(path)
                .map_err(|e| io_error(e.error))
        }
        Err(e) => Err(io_error(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_link_support_uses_no_clobber_rename() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        for code in [1, 50] {
            let mut tmp = Temporary(dir.path().join("tmp"), true);
            fs::write(&tmp.0, b"new").unwrap();
            publish_new(&mut tmp, &target, Err(io::Error::from_raw_os_error(code))).unwrap();
            assert_eq!(fs::read(&target).unwrap(), b"new");
            let mut next = Temporary(dir.path().join("tmp2"), true);
            fs::write(&next.0, b"later").unwrap();
            let error = publish_new(&mut next, &target, Err(io::ErrorKind::Unsupported.into()))
                .unwrap_err();
            assert_eq!(error.kind, ErrorKind::ExternalConflict);
            assert_eq!(fs::read(&target).unwrap(), b"new");
            fs::remove_file(&target).unwrap();
        }
    }
    #[test]
    fn failed_write_keeps_original() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        fs::write(&target, b"old").unwrap();
        let error = atomic(&target, None, true, &CancellationToken::none(), |w| {
            w.put(b"partial")?;
            Err(err(ErrorKind::DiskFull))
        })
        .unwrap_err();
        assert_eq!(error.kind, ErrorKind::DiskFull);
        assert_eq!(fs::read(&target).unwrap(), b"old");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
