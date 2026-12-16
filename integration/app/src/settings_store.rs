//! Resilient, isolated `AppSettings` JSON persistence (`contracts/settings.md`).
//! Backs up corrupt JSON without crashing and writes atomically via temp-file swap.

use notepad_contracts::{AppSettings, EditorError, EditorResult, ErrorKind, ProfilePaths};
use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq)]
pub struct LoadedSettings {
    pub settings: AppSettings,
    pub recovered_from_corrupt_backup: Option<PathBuf>,
}

/// Loads `settings.json` from `paths`. Missing file returns defaults; corrupt JSON is
/// preserved under `settings.json.corrupt.<timestamp>` and defaults are returned safely.
pub fn load_settings(paths: &ProfilePaths) -> LoadedSettings {
    let target = paths.settings_file();
    let Ok(bytes) = fs::read(&target) else {
        let mut defaults = AppSettings::default();
        defaults.sanitize();
        return LoadedSettings {
            settings: defaults,
            recovered_from_corrupt_backup: None,
        };
    };

    let json_bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
    match serde_json::from_slice::<AppSettings>(json_bytes) {
        Ok(mut parsed) => {
            parsed.sanitize();
            LoadedSettings {
                settings: parsed,
                recovered_from_corrupt_backup: None,
            }
        }
        Err(_) => {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let backup = paths.root.join(format!("settings.json.corrupt.{stamp}"));
            let backup_saved = fs::rename(&target, &backup).is_ok().then_some(backup);
            let mut defaults = AppSettings::default();
            defaults.sanitize();
            LoadedSettings {
                settings: defaults,
                recovered_from_corrupt_backup: backup_saved,
            }
        }
    }
}

/// Writes `settings.json` cleanly via a flushed sibling temporary file.
pub fn save_settings(paths: &ProfilePaths, settings: &AppSettings) -> EditorResult<()> {
    fs::create_dir_all(&paths.root)
        .map_err(|e| EditorError::new(ErrorKind::IoFailure, Some(e.to_string())))?;

    let mut clean = settings.clone();
    clean.sanitize();
    let payload = serde_json::to_vec_pretty(&clean)
        .map_err(|e| EditorError::new(ErrorKind::InternalInvariant, Some(e.to_string())))?;

    let target = paths.settings_file();
    let tmp = paths
        .root
        .join(format!("settings.json.tmp.{}", std::process::id()));

    {
        let mut f = File::create(&tmp)
            .map_err(|e| EditorError::new(ErrorKind::IoFailure, Some(e.to_string())))?;
        f.write_all(&payload)
            .map_err(|e| EditorError::new(ErrorKind::IoFailure, Some(e.to_string())))?;
        f.sync_all()
            .map_err(|e| EditorError::new(ErrorKind::IoFailure, Some(e.to_string())))?;
    }

    // Windows safe replace: move old file to .bak before renaming tmp, restoring on failure.
    let bak = paths
        .root
        .join(format!("settings.json.bak.{}", std::process::id()));
    let had_existing = target.exists();
    if had_existing {
        let _ = fs::remove_file(&bak);
        fs::rename(&target, &bak)
            .map_err(|e| EditorError::new(ErrorKind::IoFailure, Some(e.to_string())))?;
    }

    match fs::rename(&tmp, &target) {
        Ok(()) => {
            if had_existing {
                let _ = fs::remove_file(&bak);
            }
            Ok(())
        }
        Err(err) => {
            if had_existing {
                let _ = fs::rename(&bak, &target);
            }
            let _ = fs::remove_file(&tmp);
            Err(EditorError::new(
                ErrorKind::IoFailure,
                Some(err.to_string()),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_profile(tag: &str) -> ProfilePaths {
        let root = std::env::temp_dir().join(format!(
            "rusty-app-settings-test-{tag}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        ProfilePaths {
            root,
            is_portable: false,
        }
    }

    #[test]
    fn roundtrip_and_corrupt_backup() {
        let p = temp_profile("rt");
        let mut s = AppSettings::default();
        s.localization.ui_language = "ar-SA".into();
        s.appearance.zoom_percent = 125;
        save_settings(&p, &s).unwrap();

        let loaded = load_settings(&p);
        assert!(loaded.recovered_from_corrupt_backup.is_none());
        assert_eq!(loaded.settings.localization.ui_language, "ar-SA");
        assert_eq!(loaded.settings.appearance.zoom_percent, 125);

        // Corrupt the settings file and verify graceful recovery + backup creation
        fs::write(p.settings_file(), b"{ not valid json").unwrap();
        let recovered = load_settings(&p);
        let bak = recovered
            .recovered_from_corrupt_backup
            .expect("backup created");
        assert!(bak.exists());
        assert_eq!(recovered.settings, AppSettings::default());

        let _ = fs::remove_dir_all(&p.root);
    }
}
