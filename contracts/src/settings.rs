//! Versioned application settings schema, profile isolation, and live change notifications.
//! Mirrors `contracts/settings.md` (v0.2.0).

use crate::{LineEndingKind, ParagraphDirection, TextEncoding};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const SETTINGS_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FontStyle {
    Normal,
    Italic,
    Oblique,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OpenFileBehavior {
    NewTab,
    NewWindow,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StartupBehavior {
    RestorePreviousSession,
    NewWindow,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CodeModeDefault {
    Off,
    AutoByExtension,
    AlwaysOn,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PageOrientation {
    Portrait,
    Landscape,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppearanceSettings {
    pub theme: ThemeMode,
    pub font_family: String,
    pub font_size_pt: f32,
    pub font_weight: u16,
    pub font_style: FontStyle,
    pub focus_mode: bool,
    pub show_status_bar: bool,
    pub zoom_percent: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditorSettings {
    pub word_wrap: bool,
    pub default_encoding: TextEncoding,
    pub default_line_ending: LineEndingKind,
    pub paragraph_direction: ParagraphDirection,
    pub large_file_guard_mb: u32,
    pub max_undo_memory_mb: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabsAndSessionSettings {
    pub open_files_in: OpenFileBehavior,
    pub startup_behavior: StartupBehavior,
    pub recent_files_enabled: bool,
    pub recent_files_max: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalizationSettings {
    /// `"System"` or a BCP-47 tag (e.g. `"ar-SA"`, `"en-US"`).
    pub ui_language: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProofingSettings {
    pub spell_check_enabled: bool,
    pub autocorrect_enabled: bool,
    pub excluded_extensions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormattingSettings {
    pub markdown_formatting_enabled: bool,
    /// Must remain `false` by default — `.txt` files are never silently converted (`A3-06`).
    pub auto_convert_txt_to_markdown: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeveloperSettings {
    pub code_mode_default: CodeModeDefault,
    pub show_line_numbers_in_code_mode: bool,
    pub bracket_matching: bool,
    pub auto_indent: bool,
    pub tab_size: u8,
    pub insert_spaces: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageSetupSettings {
    pub paper_size: String,
    pub orientation: PageOrientation,
    pub margin_left_mm: f32,
    pub margin_right_mm: f32,
    pub margin_top_mm: f32,
    pub margin_bottom_mm: f32,
    pub header: String,
    pub footer: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacySettings {
    /// Strict opt-in guardrail (`A3-07`): zero network egress unless explicitly consented.
    pub external_ai_services_enabled: bool,
    pub telemetry_enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub schema_version: u32,
    pub appearance: AppearanceSettings,
    pub editor: EditorSettings,
    pub tabs_and_session: TabsAndSessionSettings,
    pub localization: LocalizationSettings,
    pub proofing: ProofingSettings,
    pub formatting: FormattingSettings,
    pub developer: DeveloperSettings,
    pub page_setup: PageSetupSettings,
    pub privacy: PrivacySettings,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            appearance: AppearanceSettings {
                theme: ThemeMode::System,
                font_family: "Consolas".to_owned(),
                font_size_pt: 11.0,
                font_weight: 400,
                font_style: FontStyle::Normal,
                focus_mode: false,
                show_status_bar: true,
                zoom_percent: 100,
            },
            editor: EditorSettings {
                word_wrap: true,
                default_encoding: TextEncoding::Utf8,
                default_line_ending: LineEndingKind::Crlf,
                paragraph_direction: ParagraphDirection::Auto,
                large_file_guard_mb: 20,
                max_undo_memory_mb: 64,
            },
            tabs_and_session: TabsAndSessionSettings {
                open_files_in: OpenFileBehavior::NewTab,
                startup_behavior: StartupBehavior::RestorePreviousSession,
                recent_files_enabled: true,
                recent_files_max: 10,
            },
            localization: LocalizationSettings {
                ui_language: "System".to_owned(),
            },
            proofing: ProofingSettings {
                spell_check_enabled: true,
                autocorrect_enabled: false,
                excluded_extensions: vec![
                    ".log", ".json", ".xml", ".yaml", ".yml", ".rs", ".cpp", ".h", ".py", ".js",
                    ".ts",
                ]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            },
            formatting: FormattingSettings {
                markdown_formatting_enabled: true,
                auto_convert_txt_to_markdown: false,
            },
            developer: DeveloperSettings {
                code_mode_default: CodeModeDefault::AutoByExtension,
                show_line_numbers_in_code_mode: true,
                bracket_matching: true,
                auto_indent: true,
                tab_size: 4,
                insert_spaces: false,
            },
            page_setup: PageSetupSettings {
                paper_size: "A4".to_owned(),
                orientation: PageOrientation::Portrait,
                margin_left_mm: 20.0,
                margin_right_mm: 20.0,
                margin_top_mm: 25.0,
                margin_bottom_mm: 25.0,
                header: "&f".to_owned(),
                footer: "Page &p".to_owned(),
            },
            privacy: PrivacySettings {
                external_ai_services_enabled: false,
                telemetry_enabled: false,
            },
        }
    }
}

impl AppSettings {
    /// Clamps numeric fields into safe UI/engine bounds so corrupt JSON never causes glitches.
    pub fn sanitize(&mut self) {
        self.schema_version = SETTINGS_SCHEMA_VERSION;
        self.appearance.font_size_pt = self.appearance.font_size_pt.clamp(6.0, 72.0);
        self.appearance.font_weight = self.appearance.font_weight.clamp(100, 900);
        self.appearance.zoom_percent = self.appearance.zoom_percent.clamp(10, 500);
        self.editor.large_file_guard_mb = self.editor.large_file_guard_mb.clamp(1, 2048);
        self.editor.max_undo_memory_mb = self.editor.max_undo_memory_mb.clamp(4, 1024);
        self.tabs_and_session.recent_files_max = self.tabs_and_session.recent_files_max.min(50);
        self.developer.tab_size = self.developer.tab_size.clamp(1, 16);
        self.formatting.auto_convert_txt_to_markdown = false;
    }
}

/// Partial update dispatched via `CommandId::SettingsApplyPatch`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SettingsPatch {
    pub theme: Option<ThemeMode>,
    pub font_family: Option<String>,
    pub font_size_pt: Option<f32>,
    pub word_wrap: Option<bool>,
    pub show_status_bar: Option<bool>,
    pub focus_mode: Option<bool>,
    pub zoom_percent: Option<u16>,
    pub ui_language: Option<String>,
    pub open_files_in: Option<OpenFileBehavior>,
    pub startup_behavior: Option<StartupBehavior>,
    pub recent_files_enabled: Option<bool>,
    pub spell_check_enabled: Option<bool>,
    pub autocorrect_enabled: Option<bool>,
    pub markdown_formatting_enabled: Option<bool>,
    pub code_mode_default: Option<CodeModeDefault>,
    pub large_file_guard_mb: Option<u32>,
}

impl SettingsPatch {
    pub fn apply_to(&self, settings: &mut AppSettings) {
        if let Some(v) = self.theme {
            settings.appearance.theme = v;
        }
        if let Some(v) = &self.font_family {
            settings.appearance.font_family = v.clone();
        }
        if let Some(v) = self.font_size_pt {
            settings.appearance.font_size_pt = v;
        }
        if let Some(v) = self.word_wrap {
            settings.editor.word_wrap = v;
        }
        if let Some(v) = self.show_status_bar {
            settings.appearance.show_status_bar = v;
        }
        if let Some(v) = self.focus_mode {
            settings.appearance.focus_mode = v;
        }
        if let Some(v) = self.zoom_percent {
            settings.appearance.zoom_percent = v;
        }
        if let Some(v) = &self.ui_language {
            settings.localization.ui_language = v.clone();
        }
        if let Some(v) = self.open_files_in {
            settings.tabs_and_session.open_files_in = v;
        }
        if let Some(v) = self.startup_behavior {
            settings.tabs_and_session.startup_behavior = v;
        }
        if let Some(v) = self.recent_files_enabled {
            settings.tabs_and_session.recent_files_enabled = v;
        }
        if let Some(v) = self.spell_check_enabled {
            settings.proofing.spell_check_enabled = v;
        }
        if let Some(v) = self.autocorrect_enabled {
            settings.proofing.autocorrect_enabled = v;
        }
        if let Some(v) = self.markdown_formatting_enabled {
            settings.formatting.markdown_formatting_enabled = v;
        }
        if let Some(v) = self.code_mode_default {
            settings.developer.code_mode_default = v;
        }
        if let Some(v) = self.large_file_guard_mb {
            settings.editor.large_file_guard_mb = v;
        }
        settings.sanitize();
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingsChangeEvent {
    pub version: u64,
    pub settings: AppSettings,
}

/// Isolated profile path resolution supporting `--profile-dir`, portable mode, and user AppData.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfilePaths {
    pub root: PathBuf,
    pub is_portable: bool,
}

impl ProfilePaths {
    /// Priority: (1) explicit `--profile-dir`, (2) `portable.flag` beside exe -> `exe_dir/data`,
    /// (3) `local_app_data/RustyNotepad`.
    pub fn resolve(cli_profile_dir: Option<&Path>, exe_dir: &Path, local_app_data: &Path) -> Self {
        if let Some(dir) = cli_profile_dir {
            return Self {
                root: dir.to_path_buf(),
                is_portable: false,
            };
        }
        if exe_dir.join("portable.flag").exists() {
            return Self {
                root: exe_dir.join("data"),
                is_portable: true,
            };
        }
        Self {
            root: local_app_data.join("RustyNotepad"),
            is_portable: false,
        }
    }

    pub fn settings_file(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    pub fn session_dir(&self) -> PathBuf {
        self.root.join("session")
    }

    pub fn user_dictionary_file(&self) -> PathBuf {
        self.root.join("user_dictionary.txt")
    }

    pub fn recent_files_file(&self) -> PathBuf {
        self.root.join("recent_files.json")
    }
}
