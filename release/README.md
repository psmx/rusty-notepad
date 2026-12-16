# Rusty Notepad — دليل الاستخدام والبناء

محرر نصوص أصلي سريع وخفيف لنظام Windows (64-bit) مبني بلغة Rust الصرفة وواجهات Windows الأصلية (Win32 / DWM / Direct2D / DirectWrite)، مع دعم كامل للعربية والاتجاهين (RTL/LTR)، وحفظ آمن مطابق بالبايتات للترميزات ونهايات الأسطر، وأدوات اختيارية للمبرمجين بكلفة صفرية على مستخدم النص العادي.

## التثبيت والتشغيل
- **المثبّت الأصلي (`RustyNotepadSetup-v<ver>-win64.exe`):**
  - تشغيل تفاعلي: انقر نقرًا مزدوجًا واتبع الواجهة العربية/الإنجليزية لاختيار مجلد التثبيت والاختصارات والتسجيل في «فتح باستخدام» (دون تغيير المحرر الافتراضي لملفات `.txt`).
  - تشغيل صامت: `RustyNotepadSetup-v<ver>-win64.exe /S /D="C:\Path\To\RustyNotepad"`
  - الإزالة: عبر إعدادات Windows (التطبيقات المثبّتة) أو `uninstall.exe` — يحتفظ تلقائيًا بملفاتك الشخصية وإعداداتك في `%LOCALAPPDATA%\RustyNotepad`.
- **النسخة المحمولة (`RustyNotepad-v<ver>-win64-portable.zip`):**
  - فك الضغط في أي مجلد وشغّل `RustyNotepad.exe`. وجود ملف `portable.flag` يحفظ الإعدادات داخل مجلد `data\` المجاور للتطبيق.

## خيارات سطر الأوامر
- `RustyNotepad.exe [ملف1] [ملف2 ...]` — فتح ملف أو عدة ملفات (يدعم المسارات العربية والمسافات).
- `--profile-dir <path>` — استخدام مجلد ملف تعريف وإعدادات معزول.
- `--lang <ar-SA|en-US|System>` — تحديد لغة الواجهة.
- `--new-window` — فتح في نافذة جديدة.
- `--perf-log <path>` — كتابة سجل محطات الأداء (`JSONL` بوحدة ميكروثانية) لأغراض القياس.

## البناء من المصدر
المتطلبات: Rust (`stable-x86_64-pc-windows-gnu` أو `msvc`, edition `2024`).
```powershell
cargo test --workspace --offline
cargo clippy --workspace --all-targets --offline -- -D warnings
cargo build --release --offline -p notepad-app --bin RustyNotepad
.\release\build_release.ps1 -Version 1.0.1
```
