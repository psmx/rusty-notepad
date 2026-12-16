# خط الأساس المرجعي للنظام وبيئة الاختبار — `docs/baseline.md`

- **تاريخ التوثيق:** 2026-12-16
- **المسؤول:** Neon
- **المرحلة:** المرحلة 0 — تثبيت المرجع قبل التنفيذ
- **سياسة سلامة بيانات المستخدم:** تم جمع كافة المعلومات أدناه بعمليات قراءة فقط (Read-Only) دون تعديل أي جلسة مفتوحة أو إعدادات أو ارتباطات ملفات تخص المستخدم.

---

## 1. إصدار نظام التشغيل والبيئة الإقليمية

| البند | القيمة المقاسة فعليًا |
| --- | --- |
| نظام التشغيل | Microsoft Windows 11 Pro |
| الإصدار العرضي (DisplayVersion) | `25H2` |
| رقم الإصدار والبناء (Version / Build.UBR) | `10.0.26200` (`26200.9974`) |
| المعمارية | `64-bit` (`x64`) |
| لغة واجهة النظام النشطة (`Get-UICulture`) | `en-US` — English (United States) |
| إعداد System Locale | `en-US` |
| الثقافة الحالية (`Get-Culture`) | `en-US` |
| لغات واجهة Windows المثبتة (`MUI\UILanguages`) | `en-US`، `ar-SA` |
| حزم تجربة اللغة (Language Experience Packs) | `Microsoft.LanguageExperiencePackar-SA` (`26100.146.257.0`) |
| قائمة لغات الإدخال للمستخدم (`Get-WinUserLanguageList`) | `en-US` (`0409:00000409`)، `ar-JO` — العربية (الأردن) (`2C01:00000401`) |
| خدمة إدارة الإدخال النصي (`TextInputManagementService`) | `Running` (`Automatic`) |

---

## 2. مواصفات الجهاز والعرض والطاقة

| البند | القيمة المقاسة فعليًا |
| --- | --- |
| المعالج (CPU) | Intel(R) Core(TM) i5-8365U @ 1.60GHz (4 أنوية / 8 خيوط منطقية) |
| الذاكرة العشوائية (RAM) | `15.82 GB` |
| التخزين | `SK hynix SC311 SATA 256GB` (`238.5 GB`، SSD SATA) |
| بطاقة الرسوميات | `Intel(R) UHD Graphics 620` (+ محول افتراضي: `MuMuPlayer Virtual Display Adapter`) |
| الشاشة الأساسية | `\\.\DISPLAY1` — دقة `1920x1080` (مساحة العمل `1920x1032`) |
| مقياس العرض (`AppliedDPI`) | `96 DPI` (`100%`) |
| خطة الطاقة النشطة | `Revision - Ultra Performance` (`6a93ec26-284d-4943-9fc4-c9616def55c6`) |

> **ملاحظة قياس الأداء (مهمة لبروتوكول Astra 1):** خطة الطاقة النشطة على الجهاز هي `Revision - Ultra Performance` (بيئة Windows مخصصة). يجب تثبيت وضع الطاقة نفسه وحجم النافذة نفسه دون مصحح أخطاء عند مقارنة النسخة الجديدة مع Windows Notepad المرجعي، وتوثيق خطة الطاقة مع كل مجموعة قياسات خام.

---

## 3. النسخة المرجعية المثبتة من Windows Notepad

| البند | القيمة المقاسة فعليًا |
| --- | --- |
| حزمة Microsoft Store (`AppxPackage`) | `Microsoft.WindowsNotepad` |
| الاسم الكامل للحزمة | `Microsoft.WindowsNotepad_11.2609.11.0_x64__8wekyb3d8bbwe` |
| إصدار التطبيق (`Notepad.exe`) | `11.2609.11.0` (`x64`، الحالة: `Ok`) |
| مسار التثبيت | `C:\Program Files\WindowsApps\Microsoft.WindowsNotepad_11.2609.11.0_x64__8wekyb3d8bbwe` |
| مسار الاسم المستعار التنفيذي (Execution Alias) | `%LOCALAPPDATA%\Microsoft\WindowsApps\notepad.exe` (موجود ونشط) |
| ملف `C:\WINDOWS\system32\notepad.exe` | موجود — `10.0.26100.8457` (يُعيد التوجيه لحزمة Store عبر Execution Alias) |
| ارتباط الامتداد `.txt` الحالي (`UserChoice\ProgId`) | `AppX4ztfk9wxr86nxmzzq47px0nh0e58b8fw` (Windows Notepad) — **ممنوع تعديله** |
| حالة مجلد بيانات Store Notepad | `LocalState` و`Settings\settings.dat` موجودان؛ `TabState` غير موجود حاليًا |
| موارد اللغات في `AppxManifest.xml` (المثبتة محليًا) | `EN-US`، `EN-GB` (اللغات الإضافية توزّع عبر حزم موارد/PRI وLanguage Packs؛ يُفصّلها Astra 3 في جرد اللغات) |
| امتدادات النظام المسجلة في الحزمة | `windows.protocol`، `windows.appExecutionAlias`، `windows.fileTypeAssociation`، `windows.comServer`، `windows.fileExplorerContextMenus`، `windows.desktopAppMigration` |

### المكونات التقنية المرصودة في حزمة Notepad المرجعية (فحص قراءة فقط)
- **محرك التحرير والواجهة في المرجع:** `Notepad.exe` + `NotepadXamlUI.dll` (WinUI / XAML Islands) + `riched20.dll` + `msptls.dll`.
- **سطح الميزات المرصود في ملفات الواجهة (`.xbf`) داخل الإصدار `11.2609.11.0`:**
  - التبويبات وشريط الحالة والملفات الأخيرة واستعادة الجلسة (`TabsBar`, `StatusBar`, `RecentFilesSettingSection`, `GhostFileSettingSection`, `OpenFileSettingSection`).
  - التنسيق والعرض (`FontSettingSection`, `ThemeSettingSection`, `WordWrapSettingSection`, `GotoDialogContent`, `FindReplaceDialog`).
  - التدقيق الإملائي والتصحيح التلقائي (`SpellCheckSettingSection`, `AutocorrectSettingSection`).
  - تنسيق Markdown / النص المنسق والجداول والروابط والصور (`FormattingToolbar`, `FormatSettingSection`, `FormattingTableCell`, `InsertTableDialog`, `LinkDialogContent`, `WebImageDialogContent`, `UnsafeLinkAlertDialog`, `StatusBarFormattingItem`).
  - أدوات الكتابة الذكية والحساب (`Cowriter*`, `RewriteAnswerStylePanel`, `SummarizeAnswerStylePanel`, `UserAvatar`, `KeepCowriterDialogContent`) — ميزات تعتمد على الحساب/الاشتراك/المنطقة ويوثّق Astra 3 حدودها ومصادرها.

---

## 4. حالة الميزات الاختيارية وقيود البيئة

| الميزة / الخدمة | الحالة المقاسة | الأثر على الاختبار والتنفيذ |
| --- | --- | --- |
| قدرات CBS المثبتة/المفهرسة | `Microsoft.Windows.Notepad.System`، `Language.Fonts.Arab`، `Language.Basic`، `Language.TextToSpeech`، `Print.Management.Console` | خطوط العربية وأساسيات اللغة متوفرة على النظام. |
| تعريف طابعة `Microsoft Print To PDF` | التعريف موجود في `Drivers\Version-4` | جاهز من ناحية التعريف. |
| خدمة الطباعة (`Spooler`) | **`Stopped` / `Disabled`** | **عائق بيئي موثق لـ `A2-06`:** استعلام `Get-Printer` والطباعة عبر `Microsoft Print To PDF` غير متاحين ما دامت خدمة `Spooler` معطّلة على هذا الجهاز. لا يُحتسب اختبار الطباعة ناجحًا قبل تشغيل `Spooler` في بيئة اختبار مسموح بها أو تفعيله بموافقة المستخدم، وإلا يُسجَّل `محجوب` مع السبب. |
| توقيع الشيفرة (`signtool`) وحزم MSIX (`makemsix`) | غير مثبتين محليًا | تُوثّق حالة التوقيع الفعلية (`غير موقّع` ما لم تتوفر شهادة) وتُجهز حزمة محمولة + مثبّت مستخدم أصلي في `N-08`/`N-09`. |

---

## 5. أدوات التطوير والبناء المتوفرة على الجهاز (تم التحقق فعليًا)

| الأداة | الحالة | الإصدار / التفاصيل |
| --- | --- | --- |
| `rustc` / `cargo` | متوفر (افتراضي نشط) | `1.100.0` — سلسلة `stable-x86_64-pc-windows-gnu` (مكتبات أساسية مخزنة محليًا في كاش Cargo تشمل `windows 0.62.2`، `encoding_rs`، `memchr`، `regex`، `unicode-segmentation`، `memmap2`، `rayon`، `serde_json`) |
| `g++` / `gcc` (WinLibs MinGW-W64 UCRT) | متوفر | `16.2.0` (`x86_64-ucrt-posix-seh`) مع ترويسات ومكتبات ربط Win32 / Direct2D / DirectWrite / DWM / UXTheme / UIAutomation / SpellCheck / IMM32 / Print (`libd2d1.a`, `libdwrite.a`, `libuiautomationcore.a`, إلخ) |
| `cmake` / `ninja` / `ctest` | متوفر | CMake `4.3.2`، Ninja `1.13.2`، CTest `4.3.2` |
| `git` | متوفر | `2.54.0.windows.1` |
| `python` / `node` / `go` | متوفر | متاحة لأدوات توليد ملفات الاختبار والسكربتات المساعِدة |
| MSVC (`cl`, `msbuild`, `vswhere`) وWindows SDK | **غير متوفر** | لا يوجد Visual Studio أو Build Tools أو `Windows Kits\10\Include` |
| `.NET SDK` | **غير متوفر** | توجد بيئات تشغيل Runtime فقط (6/8/9/10) دون SDK للبناء |

---

## 6. بروتوكول عزل بيانات المستخدم وملفات الاختبار المصطنعة

يلتزم جميع أعضاء الفريق (`Neon` و`Astra 1` و`Astra 2` و`Astra 3`) بالقواعد التالية طوال عمر المشروع:

1. **ملفات اختبار مصطنعة فقط:** تُولَّد ملفات الاختبار والقياس عبر السكربت الموحد `integration/fixtures/generate_fixtures.py` داخل مجلد مؤقت معزول (افتراضيًا `%TEMP%\neon-notepad-fixtures`، أو مسار يحدده المختبر داخل مجلد مؤقت)، ولا تُحفظ الملفات الضخمة (10 MB / 100 MB / 1 GB) داخل المستودع.
2. **ملف تعريف تجريبي معزول للتطبيق الجديد:** يدعم التطبيق معامل `--profile-dir <path>` ووضعًا محمولًا بحيث تُكتب الإعدادات وجلسات الاستعادة والقاموس الشخصي وسجلات التشخيص داخل `%TEMP%\neon-notepad-test-profile` أثناء الاختبار والقياس.
3. **حماية جلسات المستخدم وWindows Notepad المرجعي:**
   - يُمنع تعديل أو حذف محتويات `%LOCALAPPDATA%\Packages\Microsoft.WindowsNotepad_8wekyb3d8bbwe`.
   - يُمنع تغيير ارتباطات الملفات (`.txt`, `.md`, `.log`, إلخ) في سجل النظام (`UserChoice`).
   - عند تشغيل Windows Notepad المرجعي لأغراض القياس، يُمرَّر مسار ملف اختبار مصطنع محدد فقط، ويُغلق التبويب/النافذة التجريبية فقط دون إنهاء جلسات المستخدم الأخرى بشكل عشوائي.
