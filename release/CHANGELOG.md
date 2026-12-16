# Changelog — Rusty Notepad

## v1.0.1 (2026-12-16) — Rusty Notepad Clean Branding Release
- Removed all remaining internal `Neon` / `NeonNotepad` identifiers from license files, temp/session paths, comments, environment variables, and release documentation.

## v1.0.0 (2026-12-16) — First Public Release (`Rusty Notepad`)
- **Rebranded & shipped as Rusty Notepad v1.0.0** (`RustyNotepad.exe`, `RustyNotepadSetup-v1.0.0-win64.exe`, `RustyNotepad-v1.0.0-win64-portable.zip`, `RustyNotepad-v1.0.0-source.zip`).
- **1-by-1 Windows 11 Fluent UI in 100% Pure Rust (`Win32` + `DWM` + `Direct2D` + `DirectWrite`):**
  - Integrated rounded titlebar tabs, unsaved `•` dot morphing to `×`, drag-to-reorder, middle-click close, `+` new tab, native caption buttons, and DWM Dark/Light/High-Contrast chrome (`DWMWCP_ROUND`).
  - Native DWM-rounded Fluent popup menus (`File`, `Edit`, `View`, editor context menu with all 17 Unicode control chars, tab context menu, clickable status bar pickers).
  - Floating Find & Replace card (`Ctrl+F` / `Ctrl+H`) with live match counter, active + passive match highlights, and `Aa` / `ab` / `.*` / `Wrap` toggles.
  - In-window Settings page (`⚙`) with instant Dark/Light/System theme switching, interactive Font picker + centered live preview, Word wrap, Status bar, Startup/Open-file preferences, and developer/proofing toggles.
  - Pure-Rust multi-resolution Windows 11 Notepad icon embedded in `RustyNotepad.exe`, `RustyNotepadSetup.exe`, and `uninstall.exe`.
- **Head-to-Head Verified Performance vs. Windows 11 Notepad (`11.2609.11.0`):**
  - `3.99 MiB` single binary vs `17.61 MiB` (`258` MSIX files) — **4.4× smaller**.
  - `31.34 ms` vs `193.58 ms` blank startup — **6.2× faster**, with `37.32 MiB` vs `119.07 MiB` idle RAM (**3.2× less**).
  - `93.02 ms` vs `3,624.32 ms` on `10 MiB` file (**39.0× faster**); `735.55 ms` vs `17,939.82 ms` on `50 MiB` file (**24.4× faster**).

## v0.2.0 (2026-12-16) — واجهة Windows 11 Notepad مطابقة 1-by-1 بلغة Rust بالكامل
- **إعادة بناء واجهة المستخدم بالكامل بلغة Rust الصرفة (`Direct2D` + `DirectWrite` + `DWM` + `Win32`)** دون أي عناصر Win95/Win32 تقليدية (`BUTTON`/`STATIC`/`EDIT`/`SetMenu`/`WS_VSCROLL`):
  - شريط عنوان مدمج مع تبويبات Windows 11 المستديرة (`TabView` مع منحنيات سفلية ناعمة، نقطة تعديل `•` تتحول لزر إغلاق `×` عند المرور، سحب لإعادة الترتيب، إغلاق بزر الفأرة الأوسط، زر `+`، وأزرار النافذة الأصلية `—` `□` `×`) وسمة DWM داكنة/فاتحة وزوايا دائرية (`DWMWCP_ROUND`).
  - قوائم منبثقة مخصصة بأسلوب Windows 11 Fluent (`RustyNotepad.FluentMenu.v1`) بظل وزوايا DWM في الوضع الداكن والفاتح (`File`, `Edit`, `View`, قائمة سياق المحرر مع محارف التحكم Unicode الـ17، قائمة سياق التبويب، وقوائم اختيار نهاية السطر والترميز والتكبير من شريط الحالة).
  - شريط بحث واستبدال عائم في أعلى يمين المحرر (`Ctrl+F` / `Ctrl+H`) مع عدّاد مطابقات حي وتظليل جميع المطابقات الظاهرة وأزرار `Aa` / `ab` / `.*` / `Wrap`.
  - صفحة إعدادات Windows 11 مدمجة داخل النافذة (`⚙` / `View -> Settings`): تبديل المظهر فوريًا (`Light` / `Dark` / `System`)، اختيار الخط والحجم والنمط مع معاينة حيّة، تبديل التفاف الأسطر وشريط الحالة وخيارات البدء والتدقيق وأرقام الأسطر وتلوين الكود.
  - حوارات Fluent حديثة للانتقال إلى سطر (`Ctrl+G`) وتأكيد الحفظ (`Save` / `Don't save` / `Cancel`) وحول التطبيق، وشريط تمرير Fluent نحيف، وشريط حالة نظيف تمامًا بدون مربعات `[FSI]`/`[PDI]`.
  - توليد وتضمين أيقونة Windows 11 Notepad متعددة الدقة بلغة Rust الصرفة عبر `integration/app/build.rs`.
  - دعم `Ctrl+Backspace` و`Ctrl+Delete` وتحديد الكلمة بالنقر المزدوج والسطر بالنقر الثلاثي وتجاهل UTF-8 BOM في `settings.json`.

## v0.1.0 (2026-12-16) — نسخة تجريبية محلية أولى (Experimental Local Preview)

### محرك النص والملفات وسلامة البيانات (`notepad-core` — Astra 1)
- بنية نص **Persistent AVL Rope** مع فهرسة أسطر وإزاحات UTF-8/UTF-16 وواجهات قراءة مستقرة (`CoreSnapshot`) وتاريخ تراجع محدود الذاكرة (`max_undo_memory_mb`).
- دعم كامل للترميزات (`UTF-8`، `UTF-8 BOM`، `UTF-16 LE/BE`، صفحات رموز Windows `1250`–`1258` و`874`) ونهايات الأسطر (`CRLF`، `LF`، `CR`، `Mixed`) مع مطابقة تامة بالبايتات عند الحفظ دون تعديل، ومعاينة فك الترميز وتحذير فقد المحارف.
- حفظ ذري آمن بملف مؤقت مع التحقق المزدوج (SHA-256 + الحجم + زمن التعديل) ومقاومة الفشل وانقطاع العملية، وتبديل آمن `persist_noclobber` على أنظمة الملفات التي لا تدعم الروابط الصلبة.
- استعادة الجلسة (`FileSessionStore`) للمسودات غير المحفوظة والمؤشر والتحديد والتمرير مع خيار المسح والتعطيل الصريح.

### واجهة Windows الأصلية (`notepad-ui` — Astra 2)
- نافذة Windows أصلية (`Win32` + `Direct2D` + `DirectWrite`) بدون أطر ويب ثقيلة؛ إعادة رسم جزئية للسطر المتغير فقط عند الكتابة (`typing-final-release.csv`: وسيط `5.38 ms`، `p95 = 6.83 ms` على `10 MiB` عند الخمول).
- تبويبات في الأعلى مع دعم السحب وإعادة الترتيب وإعادة فتح المغلق (`Ctrl+Shift+T`) وإفلات الملفات (`WM_DROPFILES`) وفتح عدة نوافذ.
- شريط بحث واستبدال قابل للإغلاق مع خيارات مطابقة الحالة (`Match Case`) والكلمة الكاملة (`Whole Word`) والتعبيرات المنتظمة (`Regex`) والانتقال لسطر (`Ctrl+G`) والوقت والتاريخ (`F5`) وسلوك `.LOG` الدقيق.
- شريط حالة (السطر/العمود، عدد المحارف، التحديد، التكبير، الترميز، نهاية السطر، وضع اللغة/الملف الكبير)، إعدادات الخط والمظهر (`System`/`Light`/`Dark` + التباين العالي) ووضع التركيز (`F11`)، وإعداد الصفحة ومعاينة الطباعة والطباعة، ودعم مبدئي لـ `UI Automation` (`IValueProvider` للقراءة حتى `16 MiB`) و`IMM32`.

### اللغات والبحث وأدوات المبرمجين (`notepad-features` — Astra 3)
- توطين كامل للعربية (`ar-SA` RTL) والإنجليزية (`en-US` LTR) بـ `191` مفتاحًا (`0` مفاتيح مفقودة في الكود)، واكتشاف لغة النظام (`CatalogLocalization::system_locale()`)، وسجل `manifest.json` لـ 86 لغة مرجعية مع `12` مفتاحًا مسودة لـ 83 لغة ورجوع نظيف للإنجليزية.
- محرك بحث متدفق (`memchr` + KMP للبحث الدقيق) وتعبيرات منتظمة خطية (**Ordered Thompson NFA**) بمهلة زمنية وإلغاء وتقدم صحيح على المطابقات الفارغة (مختبر على `100 MiB`).
- وضع برمجة اختياري بكلفة صفرية على النص العادي: 17 حزمة قواعد JSON كسولة التحميل (`JSON`, `HTML`, `CSS`, `JS`, `TS`, `Python`, `C`, `C++`, `C#`, `Rust`, `Java`, `SQL`, `PowerShell`, `Bash`, `XML`, `YAML`, `Markdown`) مع نقاط حفظ كل 64 سطرًا وتطابق أقواس وإزاحة تلقائية وقابلية توسعة عبر `register_pack`، وحارس ملفات كبيرة (`20 MiB`).
- دعم Markdown (مصدر ومعاينة وتنسيق آمن دون تحويل تلقائي لملفات `.txt`)، وتكامل `WindowsProofing` (`ISpellCheckerFactory` + قاموس شخصي واستثناءات امتدادات)، وحارس خصوصية صارم `WritingTools` يمنع أي إرسال خارجي دون موافقة صريحة.

### الدمج والتثبيت والإصدار (`integration/app` و`release/installer` — Neon)
- تطبيق `NeonNotepad.exe` (`3.70 MiB` فقط في Release) مع سطر أوامر يدعم المسارات العربية والمسافات والملفات المتعددة و`--profile-dir` و`--lang` و`--new-window` و`--perf-log`، والوضع المحمول عبر `portable.flag`.
- مثبّت Windows أصلي مستقل **`NeonNotepadSetup-v0.1.0-win64.exe`** (واجهة عربية RTL وإنجليزية LTR + وضع صامت `/S`) مع **`uninstall.exe`** يزيل ملفات التطبيق فقط ويحفظ ملفات المستخدم وإعداداته، ويسجّل التطبيق في `HKCU` ضمن «فتح باستخدام» دون المساس بارتباط `.txt` الافتراضي.
