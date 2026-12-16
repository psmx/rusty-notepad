# عقد الإعدادات وملف التعريف — `contracts/settings.md`

- **المسؤول عن العقد:** Neon
- **المستهلكون:** الجميع (`src/core`، `src/ui`، `src/features`، `integration`)

---

## 1. مسار التخزين وعزل ملف التعريف

1. **الأولوية في تحديد مجلد البيانات (`profile_dir`):**
   - معامل سطر الأوامر `--profile-dir <path>` (إلزامي في جميع الاختبارات والقياسات الآلية).
   - الوضع المحمول (Portable Mode): وجود ملف `portable.flag` بجوار الملف التنفيذي -> `exe_dir/data/`.
   - الوضع العادي المثبّت: `%LOCALAPPDATA%\NeonNotepad\`.
2. **حفظ ذري وآمن:** تُكتب `settings.json` عبر ملف مؤقت (`settings.json.tmp`) ثم استبدال ذري؛ وإذا وُجدت `settings.json` تالفة، يُحتفظ بنسخة احتياطية `settings.json.corrupt.<timestamp>` ويُرجع إلى القيم الافتراضية مع تسجيل تحذير تشخيصي بدل الانهيار.

---

## 2. المخطط القياسي (`AppSettings`, `schema_version = 1`)

```json
{
  "schema_version": 1,
  "appearance": {
    "theme": "System",
    "font_family": "Consolas",
    "font_size_pt": 11.0,
    "font_weight": 400,
    "font_style": "Normal",
    "focus_mode": false,
    "show_status_bar": true,
    "zoom_percent": 100
  },
  "editor": {
    "word_wrap": true,
    "default_encoding": "Utf8",
    "default_line_ending": "Crlf",
    "paragraph_direction": "Auto",
    "large_file_guard_mb": 20,
    "max_undo_memory_mb": 64
  },
  "tabs_and_session": {
    "open_files_in": "NewTab",
    "startup_behavior": "RestorePreviousSession",
    "recent_files_enabled": true,
    "recent_files_max": 10
  },
  "localization": {
    "ui_language": "System"
  },
  "proofing": {
    "spell_check_enabled": true,
    "autocorrect_enabled": false,
    "excluded_extensions": [".log", ".json", ".xml", ".yaml", ".yml", ".rs", ".cpp", ".h", ".py", ".js", ".ts"]
  },
  "formatting": {
    "markdown_formatting_enabled": true,
    "auto_convert_txt_to_markdown": false
  },
  "developer": {
    "code_mode_default": "AutoByExtension",
    "show_line_numbers_in_code_mode": true,
    "bracket_matching": true,
    "auto_indent": true,
    "tab_size": 4,
    "insert_spaces": false
  },
  "page_setup": {
    "paper_size": "A4",
    "orientation": "Portrait",
    "margin_left_mm": 20.0,
    "margin_right_mm": 20.0,
    "margin_top_mm": 25.0,
    "margin_bottom_mm": 25.0,
    "header": "&f",
    "footer": "Page &p"
  },
  "privacy": {
    "external_ai_services_enabled": false,
    "telemetry_enabled": false
  }
}
```

---

## 3. قواعد السلوك والتحديث الحي (`SettingsStore`)

- **بث التغييرات الحية (`SettingsChangeEvent`):** كل تعديل معتمد في الإعدادات يصدر حدثًا يحمل رقم إصدار الإعدادات والحقول المتغيرة، وتستجيب له جميع النوافذ والتبويبات المفتوحة فورًا دون إعادة تشغيل ودون إتلاف التعديلات غير المحفوظة (مطلب `N-05`: تغيير اللغة أو المظهر أو الخط أثناء التحرير).
- **الحقول غير المتاحة للتفعيل الصامت:** `auto_convert_txt_to_markdown` يُمنع تفعيله تلقائيًا لملفات `.txt` (`A3-06`)؛ `external_ai_services_enabled` يبقى `false` افتراضيًا ولا يرسل نصًا خارج الجهاز دون موافقة صريحة (`A3-07`).
- **مسح البيانات المحلية:** توفير أوامر واضحة لمسح الملفات الأخيرة (`FileClearRecent`) ومسح نسخ استعادة الجلسة (`SessionStore::wipe_all_local_snapshots`) عند تعطيلها.
