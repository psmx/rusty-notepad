//! Unified command bus, context, availability, and shortcuts catalog.
//! Mirrors `contracts/commands.md` (v0.2.0 — including Astra 2 #016 & Astra 3 #012 updates).

use crate::{
    DocumentId, LineEndingKind, MarkdownViewMode, ParagraphDirection, Revision, SettingsPatch,
    TextEncoding, UnicodeControlChar,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WindowId(pub u64);

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TabId(pub u64);

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ListKind {
    Bullet,
    Numbered,
    Task,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TableEditOp {
    InsertRowAbove,
    InsertRowBelow,
    InsertColLeft,
    InsertColRight,
    DeleteRow,
    DeleteCol,
}

/// Complete typed command catalog dispatched from menus, accelerators, context menus, and toolbars.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CommandId {
    // File & Window & Tabs
    FileNewTab,
    FileNewWindow,
    FileOpen,
    FileOpenRecent(usize),
    FileClearRecent,
    FileSave,
    FileSaveAs,
    FileSaveAll,
    FileReloadWithEncoding(TextEncoding),
    FileConvertEncoding(TextEncoding),
    FileConvertLineEnding(LineEndingKind),
    FilePageSetup,
    FilePrintPreview,
    FilePrint,
    TabClose,
    TabCloseOthers,
    TabCloseToRight,
    TabReopenClosed,
    TabNext,
    TabPrev,
    TabSelectIndex(u8),
    TabDetachToNewWindow,
    TabMoveToWindow(WindowId),
    TabRevealInExplorer,
    /// Closes active window only (`Alt+F4` / `Ctrl+Shift+W`, matching `KEY-11` & `TAB-winclose`).
    WindowClose,
    /// Menu `File -> Exit` (`TAB-exit`): closes all windows after handling unsaved drafts.
    AppExit,

    // Edit
    EditUndo,
    EditRedo,
    EditCut,
    EditCopy,
    EditPaste,
    EditPastePlain,
    EditDelete,
    EditSelectAll,
    EditInsertDateTime,
    EditGotoLine,
    EditToggleParagraphDirection(ParagraphDirection),
    EditToggleShowUnicodeControlChars,
    EditInsertUnicodeControlChar(UnicodeControlChar),
    EditImeReconvert,
    EditSearchWithBing,
    EditDefineWithBing,

    // Search
    SearchOpenFind,
    SearchOpenReplace,
    SearchFindNext,
    SearchFindPrev,
    SearchReplaceCurrent,
    SearchReplaceAll,
    SearchCloseBar,

    // View
    ViewZoomIn,
    ViewZoomOut,
    ViewZoomReset,
    ViewToggleWordWrap,
    ViewToggleStatusBar,
    ViewToggleFocusMode,
    ViewCycleFocusRegion,
    ViewOpenSettings,

    // Format / Markdown / Proofing
    FormatTogglePlainTextMode,
    MarkdownNewTab,
    MarkdownSetViewMode(MarkdownViewMode),
    MarkdownApplyHeading(u8),
    MarkdownToggleBold,
    MarkdownToggleItalic,
    MarkdownToggleStrikethrough,
    MarkdownToggleList(ListKind),
    MarkdownInsertLink,
    MarkdownEditLink,
    MarkdownRemoveLink,
    MarkdownClearFormatting,
    MarkdownTableInsert {
        rows: u16,
        cols: u16,
    },
    MarkdownTableEdit(TableEditOp),
    MarkdownImageInsertLocal,
    MarkdownImageInsertUrl,
    ProofingToggleSpellCheckGlobal,
    ProofingToggleSpellCheckDoc,
    ProofingAddToDictionary(String),
    ProofingRemoveFromDictionary(String),
    ProofingIgnoreOnce(String),
    ProofingIgnoreAll(String),
    ProofingDeleteRepeatedWord,

    // Developer (zero-cost for plain text)
    DevToggleCodeMode,
    DevSetLanguage(Option<String>),
    DevToggleLineNumbers,
    DevToggleBracketMatch,
    DevIndentSelection,
    DevOutdentSelection,
    DevResumeSuspendedFeatures,

    // Settings, Session Privacy, Help & Diagnostics
    SettingsApplyPatch(Box<SettingsPatch>),
    SettingsResetDefaults,
    SettingsWipeSessionSnapshots,
    HelpOpenAbout,
    HelpOpenShortcuts,
    DiagnosticsExportSnapshot,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandContext {
    pub window_id: WindowId,
    pub tab_id: Option<TabId>,
    pub doc_id: Option<DocumentId>,
    pub doc_revision: Option<Revision>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandAvailability {
    pub enabled: bool,
    pub checked: Option<bool>,
    pub visible: bool,
    pub label_key: String,
    pub shortcut_display: Option<String>,
}

/// Physical key + modifier binding independent of keyboard language (e.g. Arabic layout).
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ModifierKeys {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ShortcutBinding {
    pub virtual_key: u16,
    pub modifiers: ModifierKeys,
    pub display: String,
}
