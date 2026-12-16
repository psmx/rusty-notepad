# عقد الأوامر والاختصارات — `contracts/commands.md`

- **المسؤول عن العقد:** Neon
- **المستهلكون:** Astra 2 (`src/ui`)، Astra 3 (`src/features`)، Neon (`integration`)

---

## 1. نموذج تنفيذ الأوامر (`CommandBus`)

كل تفاعل مستخدم (قائمة، اختصار لوحة مفاتيح، قائمة سياق، شريط أدوات، شريط حالة، أو سطر أوامر) يُترجم إلى `CommandInvocation` موحد بدل استدعاء منطق عشوائي داخل معالجات نوافذ Win32:

```text
struct CommandContext {
    window_id: WindowId,
    tab_id: Option<TabId>,
    doc_id: Option<DocumentId>,
    doc_revision: Option<Revision>,
}

struct CommandAvailability {
    enabled: bool,
    checked: Option<bool>,          // لأوامر التبديل مثل Word Wrap / Status Bar
    visible: bool,
    label_key: &'static str,        // مفتاح ترجمة من contracts/localization.md
    shortcut_display: Option<String>,
}
```

- تُستعلم `query_availability(cmd, ctx)` لتحديث حالة القوائم قبل فتحها (`WM_INITMENUPOPUP`) ولـ UI Automation.
- جميع الاختصارات تُعرّف في جدول بيانات قابل للفحص والمقارنة التلقائية بجدول `docs/parity.md`، وتراعي تخطيطات لوحة المفاتيح غير اللاتينية (مثل العربية: `Ctrl+C` / `Ctrl+V` / `Ctrl+S` تعمل بالمفتاح الفيزيائي `VK_C` / `VK_V` / `VK_S` حتى عندما تكون لوحة المفاتيح على العربية!).

---

## 2. كتالوج الأوامر الأساسي (`CommandId`)

### أ. الملف والتبويبات والنوافذ (`File` / `Window`)
- `FileNewTab` (`Ctrl+N` / `Ctrl+T` — يُحسم بعد الفحص الحي لـ `KEY-1`/`KEY-2`)، `FileNewWindow` (`Ctrl+Shift+N`)
- `FileOpen` (`Ctrl+O`)، `FileOpenRecent(usize)`، `FileClearRecent`
- `FileSave` (`Ctrl+S`)، `FileSaveAs` (`Ctrl+Shift+S`)، `FileSaveAll` (`Ctrl+Alt+S`)
- `FileReloadWithEncoding(TextEncoding)`، `FileConvertEncoding(TextEncoding)`، `FileConvertLineEnding(LineEndingKind)`
- `FilePageSetup`، `FilePrintPreview`، `FilePrint` (`Ctrl+P`)
- `TabClose` (`Ctrl+W`)، `TabCloseOthers`، `TabCloseToRight`، `TabReopenClosed` (`Ctrl+Shift+T`)
- `TabNext` (`Ctrl+Tab`)، `TabPrev` (`Ctrl+Shift+Tab`)، `TabSelectIndex(u8)` (`Ctrl+1..9`)
- `TabDetachToNewWindow`، `TabMoveToWindow(WindowId)`، `TabRevealInExplorer`
- `WindowClose` (`Ctrl+Shift+W` و`Alt+F4` — يغلق النافذة النشطة فقط، ولا ينهي التطبيق إلا إذا كانت آخر نافذة، مطابقًا لـ `KEY-11` و`TAB-winclose`)
- `AppExit` (أمر القائمة `ملف -> خروج` `TAB-exit` — يعالج المسودات في جميع النوافذ ويغلق التطبيق بالكامل)

### ب. التحرير (`Edit`)
- `EditUndo` (`Ctrl+Z`)، `EditRedo` (`Ctrl+Y` و`Ctrl+Shift+Z`)
- `EditCut` (`Ctrl+X`)، `EditCopy` (`Ctrl+C`)، `EditPaste` (`Ctrl+V`)، `EditPastePlain` (`Ctrl+Shift+V`)، `EditDelete` (`Del`)
- `EditSelectAll` (`Ctrl+A`)
- `EditInsertDateTime` (`F5`) — وفق تنسيق التاريخ والوقت لإعدادات النظام، ويُستخدم أيضًا في سلوك `.LOG`
- `EditGotoLine` (`Ctrl+G`)
- `EditToggleParagraphDirection(ParagraphDirection)` (`Ctrl+RightShift` / `Ctrl+LeftShift` واختيار القائمة السياقية لـ RTL/LTR)
- `EditToggleShowUnicodeControlChars` و`EditInsertUnicodeControlChar(UnicodeControlChar)` (تغطي رموز BiDi والتحكم المرجعية: `LRM`, `RLM`, `ZWJ`, `ZWNJ`, `LRE`, `RLE`, `LRO`, `RLO`, `PDF`, `NADS`, `NODS`, `ASS`, `ISS`, `AAFS`, `IAFS`, `RS`, `US`)
- `EditImeReconvert` (إعادة تحويل IME للغات المدعومة)
- `EditSearchWithBing` (`Ctrl+E`) و`EditDefineWithBing` (مقيّدة بسياسة عدم الإرسال التلقائي ووضوح إجراء المستخدم)

### ج. البحث والاستبدال (`Search`)
- `SearchOpenFind` (`Ctrl+F`)، `SearchOpenReplace` (`Ctrl+H`)
- `SearchFindNext` (`F3`)، `SearchFindPrev` (`Shift+F3`)
- `SearchReplaceCurrent`، `SearchReplaceAll`
- `SearchCloseBar` (`Esc`)

### د. العرض والمظهر (`View`)
- `ViewZoomIn` (`Ctrl++` / `Ctrl+WheelUp`)، `ViewZoomOut` (`Ctrl+-` / `Ctrl+WheelDown`)، `ViewZoomReset` (`Ctrl+0`)
- `ViewToggleWordWrap` (`Alt+Z`)
- `ViewToggleStatusBar`
- `ViewToggleFocusMode`
- `ViewCycleFocusRegion` (`F6`)
- `ViewOpenSettings`

### هـ. التنسيق وMarkdown والتدقيق (`Format` & `Proofing` — اختياري ومعزول عن النص الصريح)
- `FormatTogglePlainTextMode` (فصل واضح للنص الصريح؛ لا تحويل تلقائي لملفات `.txt`)
- `MarkdownNewTab`
- `MarkdownSetViewMode(MarkdownViewMode)` (`Source | Formatted | Preview`)
- `MarkdownApplyHeading(u8)` (`1..=6` أو `0` للمتن)، `MarkdownToggleBold` (`Ctrl+B`)، `MarkdownToggleItalic` (`Ctrl+I`)، `MarkdownToggleStrikethrough` (`Ctrl+Shift+X`)، `MarkdownToggleList(ListKind)` (`Bullet | Numbered | Task`)، `MarkdownInsertLink` (`Ctrl+K`)، `MarkdownEditLink`، `MarkdownRemoveLink`، `MarkdownClearFormatting` (`Ctrl+Space`)
- `MarkdownTableInsert(rows, cols)` وعمليات الصفوف والأعمدة (`RowUp`, `RowDown`, `ColLeft`, `ColRight`, `RowDelete`, `ColDelete`)
- `MarkdownImageInsertLocal`، `MarkdownImageInsertUrl` (مع تنبيه الثقة وعدم التحميل التلقائي دون موافقة)
- `ProofingToggleSpellCheckGlobal`، `ProofingToggleSpellCheckDoc`، `ProofingAddToDictionary(String)`، `ProofingRemoveFromDictionary(String)`، `ProofingIgnoreOnce(String)`، `ProofingIgnoreAll(String)`، `ProofingDeleteRepeatedWord`

### و. أدوات المبرمجين (`Developer` — اختياري وبكلفة صفرية على النص العادي)
- `DevToggleCodeMode`
- `DevSetLanguage(Option<LanguageId>)` (`Auto` أو اختيار يدوي)
- `DevToggleLineNumbers`
- `DevToggleBracketMatch`
- `DevIndentSelection` / `DevOutdentSelection`
- `DevResumeSuspendedFeatures` (استئناف يدوي بعد تنبيه الملف الضخم)

### ز. الإعدادات والمرجع والتشخيص
- `SettingsApplyPatch(SettingsPatch)` (تربط كافة تغييرات الإعدادات عبر حافلة الأوامر لتُبث عبر `SettingsChangeEvent` إلى جميع النوافذ)
- `SettingsResetDefaults`
- `SettingsWipeSessionSnapshots` (مسح جميع نسخ استعادة الجلسة المحلية بوضوح — `A1-06`)
- `HelpOpenAbout`، `HelpOpenShortcuts`، `DiagnosticsExportSnapshot`

> **ملاحظة توسعة:** أي أمر إضافي يكتشفه `Astra 2` أو `Astra 3` في جرد Windows Notepad `11.2609.11.0` يُضاف هنا عبر `طلب تعديل عقد` في `ai_handoff.md` ويُسجَّل مقابله في `docs/parity.md`.
