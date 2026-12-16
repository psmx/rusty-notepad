# Rusty Notepad Keyboard Shortcuts (v1.1.0)

All shortcuts below are wired by physical key code in `src/ui/src/native.rs` and work seamlessly across English and Arabic keyboard layouts.

## Files, Tabs & Windows
| Shortcut | English | العربية |
|---|---|---|
| `Ctrl+N` / `Ctrl+T` | New tab | علامة تبويب جديدة |
| `Ctrl+Shift+N` | New window | نافذة جديدة |
| `Ctrl+O` | Open file(s) | فتح ملف (أو عدة ملفات) |
| `Ctrl+S` | Save | حفظ |
| `Ctrl+Shift+S` | Save as | حفظ باسم |
| `Ctrl+Alt+S` | Save all | حفظ الكل |
| `Ctrl+P` | Print | طباعة |
| `Ctrl+W` | Close tab | إغلاق علامة التبويب |
| `Ctrl+Shift+T` | Reopen closed tab | إعادة فتح آخر تبويب مغلق |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / Previous tab | التبويب التالي / السابق |
| `Ctrl+1` .. `Ctrl+9` | Switch to tab 1..9 | الانتقال المباشر لتبويب |
| `Ctrl+Shift+W` / `Alt+F4` | Close window | إغلاق النافذة |

## Editing & Navigation
| Shortcut | English | العربية |
|---|---|---|
| `Ctrl+Z` / `Ctrl+Y` (`Ctrl+Shift+Z`) | Undo / Redo | تراجع / إعادة |
| `Ctrl+X` / `Ctrl+C` / `Ctrl+V` | Cut / Copy / Paste | قص / نسخ / لصق |
| `Ctrl+Shift+V` | Paste plain text | لصق كنص صريح |
| `Delete` / `Backspace` | Delete next / previous grapheme | حذف المحرف التالي / السابق |
| `Ctrl+Backspace` / `Ctrl+Delete` | Delete word left / right | حذف الكلمة السابقة / التالية |
| `Ctrl+A` | Select all (preserves scroll) | تحديد الكل (مع ثبات التمرير) |
| `Home` / `End` | Start / end of line | بداية / نهاية السطر |
| `Ctrl+Home` / `Ctrl+End` | Start / end of document | بداية / نهاية المستند |
| `Ctrl+Left` / `Ctrl+Right` | Jump word left / right (`+Shift` select) | الانتقال بحد الكلمة (مع `Shift` للتحديد) |
| `Ctrl+G` | Go to line | الانتقال إلى سطر |
| `F5` | Insert time and date | إدراج الوقت والتاريخ |
| `Ctrl+RightShift` / `Ctrl+LeftShift` | Paragraph RTL / LTR direction | اتجاه الفقرة يمين لليسار / يسار لليمين |

## Search, View & Formatting
| Shortcut | English | العربية |
|---|---|---|
| `Ctrl+F` / `Ctrl+H` | Open Find / Replace bar | فتح شريط البحث / الاستبدال |
| `Enter` / `Shift+Enter` (in Find) | Find next / previous | النتيجة التالية / السابقة |
| `Up` / `Down` (in Find) | Jump previous / next match | الانتقال بين المطابقات |
| `F3` / `Shift+F3` | Find next / previous | النتيجة التالية / السابقة |
| `Esc` | Close Find bar, modal, Settings, or preview | إغلاق البحث أو النافذة أو الإعدادات أو المعاينة |
| `Alt+F` / `Alt+E` / `Alt+V` | Open File / Edit / View menu | فتح قائمة ملف / تحرير / عرض |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` / `Ctrl+Wheel` | Zoom in / out / reset `100%` | تكبير / تصغير / استعادة `100%` |
| `Alt+Z` | Toggle word wrap | تبديل التفاف النص |
| `F11` | Toggle focus mode | وضع التركيز |
| `Ctrl+B` / `Ctrl+I` / `Ctrl+Shift+X` | Bold / Italic / Strikethrough (Markdown) | عريض / مائل / شطب (وضع Markdown) |
