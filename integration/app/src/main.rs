#![cfg_attr(not(test), windows_subsystem = "windows")]
//! `RustyNotepad` composition root (`integration/app`).
//! Wires `notepad-core`, `notepad-features`, and `notepad-ui`
//! through `notepad-contracts` into the native Windows `RustyNotepad.exe` binary.

pub mod cli;
pub mod perf_log;
pub mod settings_store;

use cli::LaunchArgs;
use notepad_contracts::{CancellationToken, EditorError, ErrorKind, PerfMilestone, ProfilePaths};
use notepad_core::{CoreEngine, FileSessionStore};
use notepad_features::{
    CatalogLocalization, FeatureMarkdown, FeatureSearchEngine, FeatureSyntaxEngine, WindowsProofing,
};
use notepad_ui::UiApp;
use perf_log::PerfLogger;
use settings_store::{load_settings, save_settings};
use std::path::PathBuf;
use std::process::Command;

fn resolve_profile(args: &LaunchArgs) -> ProfilePaths {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    let local_app_data = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    ProfilePaths::resolve(args.profile_dir.as_deref(), &exe_dir, &local_app_data)
}

fn run_app() -> Result<(), String> {
    let args = LaunchArgs::parse(std::env::args_os());
    let perf_path = args
        .perf_log
        .clone()
        .or_else(|| std::env::var_os("RUSTY_PERF_LOG").map(PathBuf::from));
    let mut perf = PerfLogger::open(perf_path.as_deref());
    perf.record(PerfMilestone::ProcessStart, None, None, None);

    let profile = resolve_profile(&args);
    let loaded = load_settings(&profile);
    let mut settings = loaded.settings;
    if let Some(lang) = &args.language_override {
        settings.localization.ui_language = lang.clone();
    }

    let system_locale = CatalogLocalization::system_locale();
    let i18n = CatalogLocalization::new(&settings.localization.ui_language, &system_locale)
        .map_err(|e| format!("Failed to initialize localization catalog: {e}"))?;

    let mut engine = CoreEngine::new();
    engine.apply_editor_settings(&settings.editor);

    let guard_bytes = settings.editor.large_file_guard_mb as u64 * 1024 * 1024;

    let mut proofing = WindowsProofing::new(&profile.root);
    proofing.enabled = settings.proofing.spell_check_enabled;
    proofing.autocorrect = settings.proofing.autocorrect_enabled;
    proofing.limit_bytes = guard_bytes;
    for ext in &settings.proofing.excluded_extensions {
        proofing.exclude_extension(ext);
    }

    let markdown_limit = guard_bytes;
    let session_dir = profile.session_dir();
    let capture_store = FileSessionStore::new(&session_dir);
    let restore_store = FileSessionStore::new(&session_dir);

    let cli_profile_for_child = args.profile_dir.clone();
    let lang_for_child = args.language_override.clone();

    let system_locale_for_reload = system_locale.clone();
    let mut app = UiApp::new(engine, i18n, FeatureSearchEngine, settings)
        .with_locale_loader(move |pref| {
            CatalogLocalization::new(pref, &system_locale_for_reload).ok()
        })
        .with_syntax(FeatureSyntaxEngine::new(guard_bytes))
        .with_proofing(proofing)
        .with_markdown(FeatureMarkdown {
            limit_bytes: markdown_limit,
        })
        .with_formatter(move |snap, sel, cmd, cancel| {
            FeatureMarkdown {
                limit_bytes: markdown_limit,
            }
            .format_command(snap, sel, cmd, cancel)
        })
        .with_session_store(FileSessionStore::new(&session_dir))
        .with_recovery(
            move |e, id, sel, line, x| capture_store.capture_tab(e, id, sel, line, x),
            move |e, tab, cancel| restore_store.restore_tab(e, tab, cancel),
        )
        .with_window_launcher(move |file| {
            let exe = std::env::current_exe()
                .map_err(|e| EditorError::new(ErrorKind::IoFailure, Some(e.to_string())))?;
            let mut cmd = Command::new(exe);
            cmd.arg("--new-window");
            if let Some(dir) = &cli_profile_for_child {
                cmd.arg("--profile-dir").arg(dir);
            }
            if let Some(lang) = &lang_for_child {
                cmd.arg("--lang").arg(lang);
            }
            if let Some(path) = file {
                cmd.arg(path);
            }
            cmd.spawn()
                .map(|_| ())
                .map_err(|e| EditorError::new(ErrorKind::IoFailure, Some(e.to_string())))
        });

    if args.files.is_empty() && !args.smoke_only && !args.force_new_window {
        let _ = app.restore_session(&CancellationToken::none());
    } else {
        let mut queued = false;
        for file in &args.files {
            let Ok(path) = std::path::absolute(file) else {
                continue;
            };
            let Ok(info) = path.metadata() else { continue };
            if !args.smoke_only && (queued || info.len() >= 100 * 1024 * 1024) {
                queued = true;
                let mut job: Option<notepad_core::OpenJob> = None;
                app.queue_open(path.clone(), move |engine| {
                    if let Some(running) = job.as_ref() {
                        if !running.is_finished() {
                            return None;
                        }
                        return Some(engine.finish_open(job.take()?));
                    }
                    match engine.open_document_async(&path, None, CancellationToken::none(), |_| {})
                    {
                        Ok(started) => {
                            job = Some(started);
                            None
                        }
                        Err(e) => Some(Err(e)),
                    }
                });
            } else {
                let _ = app.open(&path);
            }
        }
    }

    perf.record(PerfMilestone::WindowCreated, None, None, None);
    let run_result = if args.smoke_only {
        app.smoke_window()
    } else {
        app.run()
    };
    perf.record(PerfMilestone::FirstFramePainted, None, None, None);

    let _ = save_settings(&profile, app.settings());
    run_result.map_err(|e| format!("UI runtime error: {e}"))
}

fn main() {
    if let Err(err) = run_app() {
        eprintln!("{err}");
        std::process::exit(1);
    }
}
