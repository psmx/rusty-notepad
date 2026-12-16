# اختصارات لوحة المفاتيح — Rusty Notepad Keyboard Shortcuts (v1.0.1)

جميع الاختصارات التالية مربوطة ومختبرة فعليًا في `src/ui/src/native.rs` وتعمل وفق رمز المفتاح الفيزيائي حتى عندما تكون لوحة المفاتيح بالعربية.

## الملف والتبويبات والنوافذ
| الاختصار | الأمر (العربية) | Action (English) |
| --- | --- | --- |
| `Ctrl+N` / `Ctrl+T` | علامة تبويب جديدة | New tab |
| `Ctrl+Shift+N` | نافذة جديدة | New window |
| `Ctrl+O` | فتح ملف (أو عدة ملفات) | Open file(s) |
| `Ctrl+S` | حفظ | Save |
| `Ctrl+Shift+S` | حفظ باسم | Save as |
| `Ctrl+Alt+S` | حفظ الكل | Save all |
| `Ctrl+P` | طباعة | Print |
| `Ctrl+W` | إغلاق علامة التبويب | Close tab |
| `Ctrl+Shift+T` | إعادة فتح آخر تبويب مغلق | Reopen closed tab |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | التبويب التالي / السابق | Next / Previous tab |
| `Ctrl+1` .. `Ctrl+9` | الانتقال المباشر لتبويب | Select tab 1..9 |
| `Ctrl+Shift+W` / `Alt+F4` | إغلاق النافذة النشطة | Close active window |

## التحرير والتنقل والبحث والعرض
| الاختصار | الأمر (العربية) | Action (English) |
| --- | --- | --- |
| `Ctrl+Z` / `Ctrl+Y` (`Ctrl+Shift+Z`) | تراجع / إعادة | Undo / Redo |
| `Ctrl+X` / `Ctrl+C` / `Ctrl+V` | قص / نسخ / لصق | Cut / Copy / Paste |
| `Ctrl+Shift+V` | لصق كنص صريح | Paste plain text |
| `Delete` / `Backspace` | حذف عنقود المحارف التالي/السابق | Delete next / previous grapheme |
| `Ctrl+A` | تحديد الكل | Select all |
| `Home` / `End` | بداية / نهاية السطر | Start / end of line |
| `Ctrl+Home` / `Ctrl+End` | بداية / نهاية المستند | Start / end of document |
| `Ctrl+Left` / `Ctrl+Right` | الانتقال بحد الكلمة (مع `Shift` للتحديد) | Word navigation (+ `Shift` select) |
| `Ctrl+F` / `Ctrl+H` | فتح البحث / الاستبدال | Open Find / Replace bar |
| `F3` / `Shift+F3` | النتيجة التالية / السابقة | Find next / previous |
| `Esc` | إغلاق شريط البحث أو المعاينة | Close search bar / preview |
| `Ctrl+G` | الانتقال إلى سطر | Go to line |
| `F5` | إدراج الوقت والتاريخ | Insert time and date |
| `Ctrl+RightShift` / `Ctrl+LeftShift` | اتجاه الفقرة يمين لليسار / يسار لليمين | Paragraph RTL / LTR |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` / `Ctrl+Wheel` | تكبير / تصغير / استعادة `100%` | Zoom in / out / reset |
| `Alt+Z` | تبديل التفاف النص | Toggle word wrap |
| `F11` | وضع التركيز | Toggle focus mode |
| `F6` | تبديل التركيز بين مناطق النافذة | Cycle window regions |
| `Ctrl+B` / `Ctrl+I` / `Ctrl+Shift+X` | عريض / مائل / شطب (في وضع Markdown فقط) | Bold / Italic / Strikethrough (Markdown mode only) |
