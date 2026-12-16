# عقد الترجمة والتدويل واتجاه النص — `contracts/localization.md`

- **المسؤول عن العقد:** Neon
- **المنفّذ الرئيسي:** Astra 3 (`locales/` و`src/features`)
- **المستهلكون:** Astra 2 (`src/ui`)، Astra 1 (مفاتيح الأخطاء فقط عبر `EditorError`)، Neon (`integration`)

---

## 1. فصل النصوص الكامل (`A3-02`)

يُحظر تمامًا تضمين أي نص مرئي للمستخدم داخل كود `src/ui` أو `src/core` أو `src/features`. يشمل ذلك:
- القوائم وأسماء الأوامر والتلميحات (Tooltips).
- الحوارات ورسائل التأكيد والتحذيرات والأخطاء (`error.*`).
- تسميات شريط الحالة وعناصر إمكانية الوصول لـ Narrator وUI Automation (`a11y.*`).
- إشعارات تعليق الميزات في الملفات الضخمة (`notice.*`).

### اصطلاح تسمية المفاتيح
`<domain>.<area>.<item>` بأحرف صغيرة وشرطة سفلية، مثل:
- `menu.file.open`، `menu.edit.goto_line`
- `dialog.unsaved_close.title`، `dialog.unsaved_close.body`
- `dialog.lossy_encoding.warning`
- `status.line_col` (`Ln {line}, Col {col}` / `السطر {line}، العمود {col}`)
- `status.char_count`، `status.zoom`
- `error.io.access_denied`، `error.io.external_conflict`، `error.search.regex_timeout`
- `a11y.tab.close_button`، `a11y.editor.main_region`
- `notice.large_file.suspended`

---

## 2. المعاملات والجمع وعزل BiDi

1. **معاملات مسمّاة (Named Placeholders):** استخدام `{name}` وليس ترتيبًا موضعيًا (`%1`، `%2` فقط)، لدعم اختلاف ترتيب الكلمات في العربية وغيرها.
2. **صيغ الجمع (CLDR Plural Rules):** يجب دعم فئات الجمع العربية الست (`zero`, `one`, `two`, `few`, `many`, `other`) وليس `singular/plural` فقط، على الأقل في عدادات المحارف والنتائج والملفات غير المحفوظة (مثل `{count}` نتيجة بحث / حرف).
3. **عزل BiDi الإلزامي:** أي قيمة ديناميكية مُدرجة داخل نص واجهة (مسار ملف، اسم ملف، تعبير منتظم، ترميز، أرقام) تُحاط تلقائيًا بعلامتي عزل Unicode: `U+2068` (First Strong Isolate — FSI) و`U+2069` (Pop Directional Isolate — PDI) حتى لا ينقلب ترتيب المسارات اللاتينية داخل واجهة عربية أو المسارات العربية داخل واجهة إنجليزية!

---

## 3. سلسلة الرجوع للغة البديلة (Fallback Chain)

عند طلب مفتاح ترجمة للغة `L`:
1. اللغة المختارة يدويًا في الإعدادات (إن لم تكن `System`)، أو لغة واجهة Windows النشطة (`GetUserDefaultUILanguage`).
2. اللغة الأساسية بلا منطقة (مثل `ar-JO` → `ar-SA` → `ar`، أو `en-GB` → `en-US`).
3. اللغة المرجعية الاحتياطية `en-US`.
4. عند غياب المفتاح حتى في `en-US`: يُسجّل تحذير تشخيصي فوري (`MissingLocalizationKey`) وتفشل اختبارات التكامل/الجودة في `tests/features`؛ ولا يُعرض نص فارغ صامت للمستخدم أبدًا.

---

## 4. فصل اتجاه الواجهة عن اتجاه الفقرة (`A3-03`)

- **اتجاه الواجهة (`UiDirection::Ltr | Rtl`):** يُشتق حصرًا من بيانات لغة الواجهة النشطة في `locales/manifest.json` ويضبط تخطيط النوافذ (`WS_EX_LAYOUTRTL` أو انعكاس التخطيط المخصص للقوائم والتبويبات وشريط الحالة وشريط البحث).
- **اتجاه الفقرة داخل المحرر (`ParagraphDirection::Auto | Ltr | Rtl`):** مستقل تمامًا عن `UiDirection`. يجب أن يعمل تحرير فقرة عربية RTL داخل واجهة إنجليزية، وتحرير كود برمجي LTR داخل واجهة عربية، دون تعارض في الأسهم أو التحديد أو الطباعة.

---

## 5. سجل اللغات واكتمالها (`locales/manifest.json`)

يدير `Astra 3` ملف `locales/manifest.json` الذي يوثّق **بصورة منفصلة** لكل لغة:
- `tag` (مثل `en-US`, `ar-SA`, ... تغطي جميع لغات واجهة Windows Notepad المرجعي)
- `native_name` و`direction` (`ltr` | `rtl`)
- `keys_total` و`keys_translated` و`coverage_percent` (محسوبة آليًا في الاختبارات)
- `human_reviewed` (`bool`) و`reviewer_notes` (لا يُخلط اكتمال المفاتيح الآلي بالمراجعة البشرية!)
- `windows_spellcheck_pack_required` (`bool | null` — يُسجَّل `null` عند تعذّر التحقق المحلي للغات غير المثبتة على الجهاز) و`spellcheck_supported_locally` (`bool`) لتوثيق اللغات التي تتطلب حزمة نظام إضافية (`A3-05`).
