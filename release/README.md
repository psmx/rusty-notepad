# Neon Notepad — دليل الاستخدام والبناء

محرر نصوص أصلي سريع وخفيف لنظام Windows (64-bit) مبني بلغة Rust وواجهات Windows الأصلية (Win32 / Direct2D / DirectWrite)، مع دعم كامل للعربية والاتجاهين (RTL/LTR)، وحفظ آمن مطابق بالبايتات للترميزات ونهايات الأسطر، وأدوات اختيارية للمبرمجين بكلفة صفرية على مستخدم النص العادي.

## التثبيت والتشغيل
- **المثبّت الأصلي (`NeonNotepadSetup-v<ver>-win64.exe`):**
  - تشغيل تفاعلي: انقر نقرًا مزدوجًا واتبع الواجهة العربية/الإنجليزية لاختيار مجلد التثبيت والاختصارات والتسجيل في «فتح باستخدام» (دون تغيير المحرر الافتراضي لملفات `.txt`).
  - تشغيل صامت: `NeonNotepadSetup-v<ver>-win64.exe /S /D="C:\Path\To\NeonNotepad"`
  - الإزالة: عبر إعدادات Windows (التطبيقات المثبّتة) أو `uninstall.exe` — يحتفظ تلقائيًا بملفاتك الشخصية وإعداداتك في `%LOCALAPPDATA%\NeonNotepad`.
- **النسخة المحمولة (`NeonNotepad-v<ver>-win64-portable.zip`):**
  - فك الضغط في أي مجلد وشغّل `NeonNotepad.exe`. وجود ملف `portable.flag` يحفظ الإعدادات داخل مجلد `data\` المجاور للتطبيق.

## خيارات سطر الأوامر
- `NeonNotepad.exe [ملف1] [ملف2 ...]` — فتح ملف أو عدة ملفات (يدعم المسارات العربية والمسافات).
- `--profile-dir <path>` — استخدام مجلد ملف تعريف وإعدادات معزول.
- `--lang <ar-SA|en-US|System>` — تحديد لغة الواجهة.
- `--new-window` — فتح في نافذة جديدة.
- `--perf-log <path>` — كتابة سجل محطات الأداء (`JSONL` بوحدة ميكروثانية) لأغراض القياس.

## البناء من المصدر
المتطلبات: Rust (`stable-x86_64-pc-windows-gnu`, edition `2024`).
```powershell
cargo test --workspace --offline
cargo clippy --workspace --all-targets --offline -- -D warnings
cargo build --release --offline -p notepad-app --bin NeonNotepad
.\release\build_release.ps1 -Version 0.1.0
```
