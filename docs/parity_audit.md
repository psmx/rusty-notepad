# تقرير تدقيق التوافق الصادق (`N-06`) — Rusty Notepad v0.1.0

- **التاريخ:** 2026-12-16
- **المراجع:** Neon
- **المرجع المقارن:** `Microsoft.WindowsNotepad 11.2609.11.0 x64` (ملاحظة حاسمة: التشغيل التفاعلي الحي للنسخة المرجعية MSIX **محجوب** في الجلسة غير التفاعلية كما ثبت في `design/observations.csv` و`benchmarks/results/alias.json`؛ لم يُحتسب أي اختبار محجوب كنجاح).
- **إجمالي البنود المدقَّقة من `docs/parity.md`:** `387` بندًا.

## الملخص التنفيذي الصادق

| التصنيف | العدد | النسبة | المعنى |
| --- | ---: | ---: | --- |
| **ناجح** | 212 | 54.8% | منفّذ ومُثبت باختبارات آلية فعلية على المحرك/الميزات/الواجهة/التطبيق (مع توثيق عدم توفر مقارنة حية بـ Store Notepad) |
| **فاشل** | 149 | 38.5% | غير منفّذ بعد أو جزئي أو ترجمة مسودة (12/191) — مسجّل كفجوة مفتوحة بمالكها |
| **محجوب** | 26 | 6.7% | محجوب ببيئة/عتاد/صلاحية/مراجعة بشرية (Spooler، COM SpellChecker `0x80070005`، مزود AI، IME حي، مراجعة بشرية وNarrator/300%) — **لا يُحسب نجاحًا** |

## التوزيع حسب الفئة

| الفئة | الإجمالي | ناجح | فاشل | محجوب |
| --- | ---: | ---: | ---: | ---: |
| `AI` | 16 | 2 | 0 | 14 |
| `CODE` | 17 | 17 | 0 | 0 |
| `DEV` | 9 | 7 | 2 | 0 |
| `EDIT` | 18 | 14 | 3 | 1 |
| `ENC` | 10 | 10 | 0 | 0 |
| `FILE` | 15 | 14 | 1 | 0 |
| `FIND` | 15 | 15 | 0 | 0 |
| `KEY` | 74 | 63 | 7 | 4 |
| `LANG` | 3 | 3 | 0 | 0 |
| `MD` | 41 | 19 | 22 | 0 |
| `PRINT` | 9 | 7 | 0 | 2 |
| `SETTINGS` | 2 | 1 | 1 | 0 |
| `SPELL` | 11 | 6 | 2 | 3 |
| `TAB` | 19 | 14 | 5 | 0 |
| `UC` | 17 | 0 | 17 | 0 |
| `UI` | 86 | 0 | 84 | 2 |
| `VIEW` | 25 | 20 | 5 | 0 |

## العوائق البيئية المستقلة (لا تُحسب نجاحًا)
1. **تفعيل Windows Notepad المرجعي (MSIX):** يفشل ربط النافذة بالعملية في الجلسة غير التفاعلية (`design/reference-probe.json`، `design/alias-probe.json`) — المقارنة الحية (عداد المحارف مع الإيموجي، `Ctrl+B`/`Ctrl+T`، سرعة الفتح المقارنة) محجوبة.
2. **طباعة PDF الفعلية (`Spooler`):** خدمة `Spooler` في حالة `Stopped/Disabled` على جهاز الاختبار؛ منطق التخطيط والمعاينة والرموز وفصل الصفحات مختبر آليًا فقط.
3. **التدقيق الإملائي الحي (`CreateSpellChecker`):** يعيد `0x80070005` (`E_ACCESSDENIED`) في الجلسة غير التفاعلية؛ القاموس الشخصي والتبديل والاستثناءات مختبرة آليًا.
4. **إمكانية الوصول والعتاد التفاعلي:** `UIA IValueProvider` للقراءة حتى 16 MiB مُختبر آليًا، بينما `TextPattern` وNarrator الحي واللمس وتبديل الشاشات وIME التفاعلي غير مختبرة أو غير مكتملة.
5. **المراجعة البشرية لـ 86 لغة واجهة:** `en-US` و`ar-SA` مكتملتان آليًا `191/191` مفتاحًا (0 مفاتيح مفقودة)، لكن المراجعة اللغوية البشرية واختبار الاقتطاع عند 300% لم يُنجزا، ولدى 83 لغة أخرى 12 مفتاحًا مسودة مع رجوع نظيف إلى الإنجليزية.

## الجدول الكامل لكل البنود (387 صفًا)

| المعرّف | الفئة | البند | المالك | الحكم (`N-06`) | الدليل أو السبب الدقيق |
| --- | --- | --- | --- | --- | --- |
| FILE-new | ملف | new | Astra 1 | **ناجح** | notepad-core (23/23) + notepad-ui (18/18) + notepad-app (10/10) — حفظ ذري وحماية بيانات وتعارض خارجي |
| FILE-open | ملف | open | Astra 1 | **ناجح** | notepad-core (23/23) + notepad-ui (18/18) + notepad-app (10/10) — حفظ ذري وحماية بيانات وتعارض خارجي |
| FILE-missing | ملف | missing | Astra 1 | **فاشل** | حوار عرض إنشاء ملف مفقود غير منفّذ بعد؛ CLI يتجاهل المسار غير الموجود بأمان (Astra 2) |
| FILE-save | ملف | save | Astra 1 | **ناجح** | notepad-core (23/23) + notepad-ui (18/18) + notepad-app (10/10) — حفظ ذري وحماية بيانات وتعارض خارجي |
| FILE-as | ملف | as | Astra 1 | **ناجح** | notepad-core (23/23) + notepad-ui (18/18) + notepad-app (10/10) — حفظ ذري وحماية بيانات وتعارض خارجي |
| FILE-all | ملف | all | Astra 1 | **ناجح** | notepad-core (23/23) + notepad-ui (18/18) + notepad-app (10/10) — حفظ ذري وحماية بيانات وتعارض خارجي |
| FILE-cancel | ملف | cancel | Astra 1 | **ناجح** | notepad-core (23/23) + notepad-ui (18/18) + notepad-app (10/10) — حفظ ذري وحماية بيانات وتعارض خارجي |
| FILE-discard | ملف | discard | Astra 1 | **ناجح** | notepad-core (23/23) + notepad-ui (18/18) + notepad-app (10/10) — حفظ ذري وحماية بيانات وتعارض خارجي |
| FILE-readonly | ملف | readonly | Astra 1 | **ناجح** | notepad-core (23/23) + notepad-ui (18/18) + notepad-app (10/10) — حفظ ذري وحماية بيانات وتعارض خارجي |
| FILE-denied | ملف | denied | Astra 1 | **ناجح** | notepad-core (23/23) + notepad-ui (18/18) + notepad-app (10/10) — حفظ ذري وحماية بيانات وتعارض خارجي |
| FILE-external | ملف | external | Astra 1 | **ناجح** | notepad-core (23/23) + notepad-ui (18/18) + notepad-app (10/10) — حفظ ذري وحماية بيانات وتعارض خارجي |
| FILE-keep | ملف | keep | Astra 1 | **ناجح** | notepad-core (23/23) + notepad-ui (18/18) + notepad-app (10/10) — حفظ ذري وحماية بيانات وتعارض خارجي |
| FILE-delete | ملف | delete | Astra 1 | **ناجح** | notepad-core (23/23) + notepad-ui (18/18) + notepad-app (10/10) — حفظ ذري وحماية بيانات وتعارض خارجي |
| FILE-large | ملف | large | Astra 1 | **ناجح** | notepad-core (23/23) + notepad-ui (18/18) + notepad-app (10/10) — حفظ ذري وحماية بيانات وتعارض خارجي |
| FILE-loss | ملف | loss | Astra 1 | **ناجح** | notepad-core (23/23) + notepad-ui (18/18) + notepad-app (10/10) — حفظ ذري وحماية بيانات وتعارض خارجي |
| ENC-1 | ترميز ونهايات | 1 | Astra 1 | **ناجح** | notepad-core byte_roundtrip_matrix + encoding_chunk_seams_and_cp1256_override + n02_encoding_and_mixed_eol_byte_exact_roundtrip |
| ENC-2 | ترميز ونهايات | 2 | Astra 1 | **ناجح** | notepad-core byte_roundtrip_matrix + encoding_chunk_seams_and_cp1256_override + n02_encoding_and_mixed_eol_byte_exact_roundtrip |
| ENC-3 | ترميز ونهايات | 3 | Astra 1 | **ناجح** | notepad-core byte_roundtrip_matrix + encoding_chunk_seams_and_cp1256_override + n02_encoding_and_mixed_eol_byte_exact_roundtrip |
| ENC-4 | ترميز ونهايات | 4 | Astra 1 | **ناجح** | notepad-core byte_roundtrip_matrix + encoding_chunk_seams_and_cp1256_override + n02_encoding_and_mixed_eol_byte_exact_roundtrip |
| ENC-5 | ترميز ونهايات | 5 | Astra 1 | **ناجح** | notepad-core byte_roundtrip_matrix + encoding_chunk_seams_and_cp1256_override + n02_encoding_and_mixed_eol_byte_exact_roundtrip |
| ENC-6 | ترميز ونهايات | 6 | Astra 1 | **ناجح** | notepad-core byte_roundtrip_matrix + encoding_chunk_seams_and_cp1256_override + n02_encoding_and_mixed_eol_byte_exact_roundtrip |
| ENC-7 | ترميز ونهايات | 7 | Astra 1 | **ناجح** | notepad-core byte_roundtrip_matrix + encoding_chunk_seams_and_cp1256_override + n02_encoding_and_mixed_eol_byte_exact_roundtrip |
| ENC-8 | ترميز ونهايات | 8 | Astra 1 | **ناجح** | notepad-core byte_roundtrip_matrix + encoding_chunk_seams_and_cp1256_override + n02_encoding_and_mixed_eol_byte_exact_roundtrip |
| ENC-9 | ترميز ونهايات | 9 | Astra 1 | **ناجح** | notepad-core byte_roundtrip_matrix + encoding_chunk_seams_and_cp1256_override + n02_encoding_and_mixed_eol_byte_exact_roundtrip |
| ENC-10 | ترميز ونهايات | 10 | Astra 1 | **ناجح** | notepad-core byte_roundtrip_matrix + encoding_chunk_seams_and_cp1256_override + n02_encoding_and_mixed_eol_byte_exact_roundtrip |
| TAB-new | تبويب | new | Astra 2 | **ناجح** | notepad-ui (controller.rs, native.rs, sessions.rs) + notepad-app (100 تبويب، استعادة الجلسة، CLI، HKCU Open With) |
| TAB-window | تبويب | window | Astra 2 | **ناجح** | notepad-ui (controller.rs, native.rs, sessions.rs) + notepad-app (100 تبويب، استعادة الجلسة، CLI، HKCU Open With) |
| TAB-close | تبويب | close | Astra 2 | **ناجح** | notepad-ui (controller.rs, native.rs, sessions.rs) + notepad-app (100 تبويب، استعادة الجلسة، CLI، HKCU Open With) |
| TAB-others | تبويب | others | Astra 2 | **فاشل** | أمر إغلاق بقية التبويبات غير مربوط في القائمة بعد (Astra 2) |
| TAB-right | تبويب | right | Astra 2 | **فاشل** | أمر إغلاق التبويبات إلى اليمين/اليسار غير مربوط في القائمة بعد (Astra 2) |
| TAB-winclose | تبويب | winclose | Astra 2 | **ناجح** | notepad-ui (controller.rs, native.rs, sessions.rs) + notepad-app (100 تبويب، استعادة الجلسة، CLI، HKCU Open With) |
| TAB-exit | تبويب | exit | Astra 2 | **فاشل** | أمر خروج شامل يغلق عدة عمليات نوافذ مستقلة غير منفّذ بعد (Astra 2) |
| TAB-reopen | تبويب | reopen | Astra 2 | **ناجح** | notepad-ui (controller.rs, native.rs, sessions.rs) + notepad-app (100 تبويب، استعادة الجلسة، CLI، HKCU Open With) |
| TAB-drop | تبويب | drop | Astra 2 | **ناجح** | notepad-ui (controller.rs, native.rs, sessions.rs) + notepad-app (100 تبويب، استعادة الجلسة، CLI، HKCU Open With) |
| TAB-order | تبويب | order | Astra 2 | **ناجح** | notepad-ui (controller.rs, native.rs, sessions.rs) + notepad-app (100 تبويب، استعادة الجلسة، CLI، HKCU Open With) |
| TAB-move | تبويب | move | Astra 2 | **فاشل** | نقل مسودة غير محفوظة بين عمليتين مستقلتين غير مكتمل (Astra 2) |
| TAB-recent | تبويب | recent | Astra 2 | **ناجح** | notepad-ui (controller.rs, native.rs, sessions.rs) + notepad-app (100 تبويب، استعادة الجلسة، CLI، HKCU Open With) |
| TAB-clear | تبويب | clear | Astra 2 | **ناجح** | notepad-ui (controller.rs, native.rs, sessions.rs) + notepad-app (100 تبويب، استعادة الجلسة، CLI، HKCU Open With) |
| TAB-history | تبويب | history | Astra 2 | **ناجح** | notepad-ui (controller.rs, native.rs, sessions.rs) + notepad-app (100 تبويب، استعادة الجلسة، CLI، HKCU Open With) |
| TAB-folder | تبويب | folder | Astra 2 | **فاشل** | أمر عرض الملف في Explorer غير مربوط في القائمة بعد (Astra 2) |
| TAB-open | تبويب | open | Astra 2 | **ناجح** | notepad-ui (controller.rs, native.rs, sessions.rs) + notepad-app (100 تبويب، استعادة الجلسة، CLI، HKCU Open With) |
| TAB-resume | تبويب | resume | Astra 2 | **ناجح** | notepad-ui (controller.rs, native.rs, sessions.rs) + notepad-app (100 تبويب، استعادة الجلسة، CLI، HKCU Open With) |
| TAB-fresh | تبويب | fresh | Astra 2 | **ناجح** | notepad-ui (controller.rs, native.rs, sessions.rs) + notepad-app (100 تبويب، استعادة الجلسة، CLI، HKCU Open With) |
| TAB-shell | تبويب | shell | Astra 2 | **ناجح** | notepad-ui (controller.rs, native.rs, sessions.rs) + notepad-app (100 تبويب، استعادة الجلسة، CLI، HKCU Open With) |
| EDIT-undo | تحرير | undo | Astra 2 | **ناجح** | notepad-core + notepad-ui (native.rs, platform.rs: WM_CHAR، تراجع/إعادة، .LOG، تنقل بالكلمة، لصق صامت، Ctrl+Shift) |
| EDIT-redo | تحرير | redo | Astra 2 | **ناجح** | notepad-core + notepad-ui (native.rs, platform.rs: WM_CHAR، تراجع/إعادة، .LOG، تنقل بالكلمة، لصق صامت، Ctrl+Shift) |
| EDIT-cut | تحرير | cut | Astra 2 | **ناجح** | notepad-core + notepad-ui (native.rs, platform.rs: WM_CHAR، تراجع/إعادة، .LOG، تنقل بالكلمة، لصق صامت، Ctrl+Shift) |
| EDIT-copy | تحرير | copy | Astra 2 | **ناجح** | notepad-core + notepad-ui (native.rs, platform.rs: WM_CHAR، تراجع/إعادة، .LOG، تنقل بالكلمة، لصق صامت، Ctrl+Shift) |
| EDIT-paste | تحرير | paste | Astra 2 | **ناجح** | notepad-core + notepad-ui (native.rs, platform.rs: WM_CHAR، تراجع/إعادة، .LOG، تنقل بالكلمة، لصق صامت، Ctrl+Shift) |
| EDIT-delete | تحرير | delete | Astra 2 | **ناجح** | notepad-core + notepad-ui (native.rs, platform.rs: WM_CHAR، تراجع/إعادة، .LOG، تنقل بالكلمة، لصق صامت، Ctrl+Shift) |
| EDIT-all | تحرير | all | Astra 2 | **ناجح** | notepad-core + notepad-ui (native.rs, platform.rs: WM_CHAR، تراجع/إعادة، .LOG، تنقل بالكلمة، لصق صامت، Ctrl+Shift) |
| EDIT-time | تحرير | time | Astra 2 | **ناجح** | notepad-core + notepad-ui (native.rs, platform.rs: WM_CHAR، تراجع/إعادة، .LOG، تنقل بالكلمة، لصق صامت، Ctrl+Shift) |
| EDIT-log | تحرير | log | Astra 2 | **ناجح** | notepad-core + notepad-ui (native.rs, platform.rs: WM_CHAR، تراجع/إعادة، .LOG، تنقل بالكلمة، لصق صامت، Ctrl+Shift) |
| EDIT-goto | تحرير | goto | Astra 2 | **ناجح** | notepad-core + notepad-ui (native.rs, platform.rs: WM_CHAR، تراجع/إعادة، .LOG، تنقل بالكلمة، لصق صامت، Ctrl+Shift) |
| EDIT-rtl | تحرير | rtl | Astra 2 | **ناجح** | notepad-core + notepad-ui (native.rs, platform.rs: WM_CHAR، تراجع/إعادة، .LOG، تنقل بالكلمة، لصق صامت، Ctrl+Shift) |
| EDIT-controls | تحرير | controls | Astra 2 | **فاشل** | تبديل إظهار محارف التحكم غير المرئية غير منفّذ في الرسم بعد (Astra 2) |
| EDIT-ime | تحرير | ime | Astra 2 | **محجوب** | محجوب: IMM32 GCS_RESULTSTR مربوط في native.rs لكن اختبار IME التفاعلي وإعادة التحويل غير ممكن في الجلسة غير التفاعلية |
| EDIT-bing | تحرير | bing | Astra 2 | **فاشل** | بحث Bing محذوف حاليًا (يتطلب بوابة موافقة شبكة صريحة) (Astra 2 / سياسة الخصوصية) |
| EDIT-define | تحرير | define | Astra 2 | **فاشل** | تعريف Bing محذوف حاليًا (يتطلب بوابة موافقة شبكة صريحة) (Astra 2 / سياسة الخصوصية) |
| VIEW-wrap | عرض | wrap | Astra 2 | **ناجح** | notepad-ui (view.rs, native.rs, platform.rs: Direct2D/DirectWrite، خطوط، مظهر داكن/فاتح/نظام، تباين عالٍ، تكبير، وضع تركيز) |
| VIEW-in | عرض | in | Astra 2 | **ناجح** | notepad-ui (view.rs, native.rs, platform.rs: Direct2D/DirectWrite، خطوط، مظهر داكن/فاتح/نظام، تباين عالٍ، تكبير، وضع تركيز) |
| VIEW-out | عرض | out | Astra 2 | **ناجح** | notepad-ui (view.rs, native.rs, platform.rs: Direct2D/DirectWrite، خطوط، مظهر داكن/فاتح/نظام، تباين عالٍ، تكبير، وضع تركيز) |
| VIEW-reset | عرض | reset | Astra 2 | **ناجح** | notepad-ui (view.rs, native.rs, platform.rs: Direct2D/DirectWrite، خطوط، مظهر داكن/فاتح/نظام، تباين عالٍ، تكبير، وضع تركيز) |
| VIEW-bar | عرض | bar | Astra 2 | **ناجح** | notepad-ui (view.rs, native.rs, platform.rs: Direct2D/DirectWrite، خطوط، مظهر داكن/فاتح/نظام، تباين عالٍ، تكبير، وضع تركيز) |
| VIEW-pos | عرض | pos | Astra 2 | **ناجح** | notepad-ui (view.rs, native.rs, platform.rs: Direct2D/DirectWrite، خطوط، مظهر داكن/فاتح/نظام، تباين عالٍ، تكبير، وضع تركيز) |
| VIEW-count | عرض | count | Astra 2 | **ناجح** | notepad-ui (view.rs, native.rs, platform.rs: Direct2D/DirectWrite، خطوط، مظهر داكن/فاتح/نظام، تباين عالٍ، تكبير، وضع تركيز) |
| VIEW-selection | عرض | selection | Astra 2 | **ناجح** | notepad-ui (view.rs, native.rs, platform.rs: Direct2D/DirectWrite، خطوط، مظهر داكن/فاتح/نظام، تباين عالٍ، تكبير، وضع تركيز) |
| VIEW-zoom | عرض | zoom | Astra 2 | **ناجح** | notepad-ui (view.rs, native.rs, platform.rs: Direct2D/DirectWrite، خطوط، مظهر داكن/فاتح/نظام، تباين عالٍ، تكبير، وضع تركيز) |
| VIEW-encoding | عرض | encoding | Astra 2 | **ناجح** | notepad-ui (view.rs, native.rs, platform.rs: Direct2D/DirectWrite، خطوط، مظهر داكن/فاتح/نظام، تباين عالٍ، تكبير، وضع تركيز) |
| VIEW-eol | عرض | eol | Astra 2 | **ناجح** | notepad-ui (view.rs, native.rs, platform.rs: Direct2D/DirectWrite، خطوط، مظهر داكن/فاتح/نظام، تباين عالٍ، تكبير، وضع تركيز) |
| VIEW-family | عرض | family | Astra 2 | **ناجح** | notepad-ui (view.rs, native.rs, platform.rs: Direct2D/DirectWrite، خطوط، مظهر داكن/فاتح/نظام، تباين عالٍ، تكبير، وضع تركيز) |
| VIEW-size | عرض | size | Astra 2 | **ناجح** | notepad-ui (view.rs, native.rs, platform.rs: Direct2D/DirectWrite، خطوط، مظهر داكن/فاتح/نظام، تباين عالٍ، تكبير، وضع تركيز) |
| VIEW-style | عرض | style | Astra 2 | **ناجح** | notepad-ui (view.rs, native.rs, platform.rs: Direct2D/DirectWrite، خطوط، مظهر داكن/فاتح/نظام، تباين عالٍ، تكبير، وضع تركيز) |
| VIEW-light | عرض | light | Astra 2 | **ناجح** | notepad-ui (view.rs, native.rs, platform.rs: Direct2D/DirectWrite، خطوط، مظهر داكن/فاتح/نظام، تباين عالٍ، تكبير، وضع تركيز) |
| VIEW-dark | عرض | dark | Astra 2 | **ناجح** | notepad-ui (view.rs, native.rs, platform.rs: Direct2D/DirectWrite، خطوط، مظهر داكن/فاتح/نظام، تباين عالٍ، تكبير، وضع تركيز) |
| VIEW-system | عرض | system | Astra 2 | **ناجح** | notepad-ui (view.rs, native.rs, platform.rs: Direct2D/DirectWrite، خطوط، مظهر داكن/فاتح/نظام، تباين عالٍ، تكبير، وضع تركيز) |
| VIEW-focus | عرض | focus | Astra 2 | **ناجح** | notepad-ui (view.rs, native.rs, platform.rs: Direct2D/DirectWrite، خطوط، مظهر داكن/فاتح/نظام، تباين عالٍ، تكبير، وضع تركيز) |
| VIEW-help | عرض | help | Astra 2 | **فاشل** | نافذة/رابط المساعدة غير مربوط بعد (Astra 2) |
| VIEW-about | عرض | about | Astra 2 | **فاشل** | حوار حول التطبيق غير مربوط بعد (Astra 2) |
| VIEW-feedback | عرض | feedback | Astra 2 | **فاشل** | بوابة الملاحظات غير مربوطة (لا يوجد إرسال خارجي افتراضيًا) (Astra 2) |
| VIEW-tour | عرض | tour | Astra 2 | **فاشل** | جولة التعريف بالميزات غير منفّذة (Astra 2) |
| PRINT-setup | طباعة | setup | Astra 2 | **ناجح** | notepad-ui printing.rs (ranges, tokens, pagination عربي/رموز تعبيرية ومعاينة؛ الإخراج الفعلي على PDF محجوب بتعطيل Spooler) |
| PRINT-margins | طباعة | margins | Astra 2 | **ناجح** | notepad-ui printing.rs (ranges, tokens, pagination عربي/رموز تعبيرية ومعاينة؛ الإخراج الفعلي على PDF محجوب بتعطيل Spooler) |
| PRINT-paper | طباعة | paper | Astra 2 | **ناجح** | notepad-ui printing.rs (ranges, tokens, pagination عربي/رموز تعبيرية ومعاينة؛ الإخراج الفعلي على PDF محجوب بتعطيل Spooler) |
| PRINT-orientation | طباعة | orientation | Astra 2 | **ناجح** | notepad-ui printing.rs (ranges, tokens, pagination عربي/رموز تعبيرية ومعاينة؛ الإخراج الفعلي على PDF محجوب بتعطيل Spooler) |
| PRINT-header | طباعة | header | Astra 2 | **ناجح** | notepad-ui printing.rs (ranges, tokens, pagination عربي/رموز تعبيرية ومعاينة؛ الإخراج الفعلي على PDF محجوب بتعطيل Spooler) |
| PRINT-footer | طباعة | footer | Astra 2 | **ناجح** | notepad-ui printing.rs (ranges, tokens, pagination عربي/رموز تعبيرية ومعاينة؛ الإخراج الفعلي على PDF محجوب بتعطيل Spooler) |
| PRINT-preview | طباعة | preview | Astra 2 | **ناجح** | notepad-ui printing.rs (ranges, tokens, pagination عربي/رموز تعبيرية ومعاينة؛ الإخراج الفعلي على PDF محجوب بتعطيل Spooler) |
| PRINT-printer | طباعة | printer | Astra 2 | **محجوب** | محجوب: خدمة Windows Print Spooler في حالة Stopped/Disabled على جهاز الاختبار |
| PRINT-print | طباعة | print | Astra 2 | **محجوب** | محجوب: خدمة Windows Print Spooler معطلة؛ منطق فصل الصفحات والرموز مختبر آليًا فقط |
| FIND-open | بحث | open | Astra 3 | **ناجح** | notepad-features (25/25 + regex_100_mib) + notepad-ui (أزرار الحالة/الكلمة/Regex) + notepad-app (بحث متزامن ورفض StaleRevision) |
| FIND-close | بحث | close | Astra 3 | **ناجح** | notepad-features (25/25 + regex_100_mib) + notepad-ui (أزرار الحالة/الكلمة/Regex) + notepad-app (بحث متزامن ورفض StaleRevision) |
| FIND-next | بحث | next | Astra 3 | **ناجح** | notepad-features (25/25 + regex_100_mib) + notepad-ui (أزرار الحالة/الكلمة/Regex) + notepad-app (بحث متزامن ورفض StaleRevision) |
| FIND-prev | بحث | prev | Astra 3 | **ناجح** | notepad-features (25/25 + regex_100_mib) + notepad-ui (أزرار الحالة/الكلمة/Regex) + notepad-app (بحث متزامن ورفض StaleRevision) |
| FIND-wrap | بحث | wrap | Astra 3 | **ناجح** | notepad-features (25/25 + regex_100_mib) + notepad-ui (أزرار الحالة/الكلمة/Regex) + notepad-app (بحث متزامن ورفض StaleRevision) |
| FIND-case | بحث | case | Astra 3 | **ناجح** | notepad-features (25/25 + regex_100_mib) + notepad-ui (أزرار الحالة/الكلمة/Regex) + notepad-app (بحث متزامن ورفض StaleRevision) |
| FIND-whole | بحث | whole | Astra 3 | **ناجح** | notepad-features (25/25 + regex_100_mib) + notepad-ui (أزرار الحالة/الكلمة/Regex) + notepad-app (بحث متزامن ورفض StaleRevision) |
| FIND-replace | بحث | replace | Astra 3 | **ناجح** | notepad-features (25/25 + regex_100_mib) + notepad-ui (أزرار الحالة/الكلمة/Regex) + notepad-app (بحث متزامن ورفض StaleRevision) |
| FIND-all | بحث | all | Astra 3 | **ناجح** | notepad-features (25/25 + regex_100_mib) + notepad-ui (أزرار الحالة/الكلمة/Regex) + notepad-app (بحث متزامن ورفض StaleRevision) |
| FIND-none | بحث | none | Astra 3 | **ناجح** | notepad-features (25/25 + regex_100_mib) + notepad-ui (أزرار الحالة/الكلمة/Regex) + notepad-app (بحث متزامن ورفض StaleRevision) |
| FIND-regex | بحث | regex | Astra 3 | **ناجح** | notepad-features (25/25 + regex_100_mib) + notepad-ui (أزرار الحالة/الكلمة/Regex) + notepad-app (بحث متزامن ورفض StaleRevision) |
| FIND-cancel | بحث | cancel | Astra 3 | **ناجح** | notepad-features (25/25 + regex_100_mib) + notepad-ui (أزرار الحالة/الكلمة/Regex) + notepad-app (بحث متزامن ورفض StaleRevision) |
| FIND-timeout | بحث | timeout | Astra 3 | **ناجح** | notepad-features (25/25 + regex_100_mib) + notepad-ui (أزرار الحالة/الكلمة/Regex) + notepad-app (بحث متزامن ورفض StaleRevision) |
| FIND-stale | بحث | stale | Astra 3 | **ناجح** | notepad-features (25/25 + regex_100_mib) + notepad-ui (أزرار الحالة/الكلمة/Regex) + notepad-app (بحث متزامن ورفض StaleRevision) |
| SPELL-check | تدقيق | check | Astra 3 | **محجوب** | محجوب: ISpellCheckerFactory::CreateSpellChecker يعيد 0x80070005 (E_ACCESSDENIED) في الجلسة غير التفاعلية |
| SPELL-fix | تدقيق | fix | Astra 3 | **محجوب** | محجوب: يعتمد على CreateSpellChecker المحجوب برمز 0x80070005 |
| SPELL-auto | تدقيق | auto | Astra 3 | **محجوب** | محجوب: منطق correction مختبر وحدةً، لكن التدقيق الحي محجوب برمز 0x80070005 |
| SPELL-off | تدقيق | off | Astra 3 | **ناجح** | notepad-features proofing_dictionary_and_switches + main.rs (التبديل والقاموس والاستثناءات؛ التسطير الحي محجوب بـ 0x80070005) |
| SPELL-doc | تدقيق | doc | Astra 3 | **ناجح** | notepad-features proofing_dictionary_and_switches + main.rs (التبديل والقاموس والاستثناءات؛ التسطير الحي محجوب بـ 0x80070005) |
| SPELL-type | تدقيق | type | Astra 3 | **ناجح** | notepad-features proofing_dictionary_and_switches + main.rs (التبديل والقاموس والاستثناءات؛ التسطير الحي محجوب بـ 0x80070005) |
| SPELL-add | تدقيق | add | Astra 3 | **ناجح** | notepad-features proofing_dictionary_and_switches + main.rs (التبديل والقاموس والاستثناءات؛ التسطير الحي محجوب بـ 0x80070005) |
| SPELL-remove | تدقيق | remove | Astra 3 | **ناجح** | notepad-features proofing_dictionary_and_switches + main.rs (التبديل والقاموس والاستثناءات؛ التسطير الحي محجوب بـ 0x80070005) |
| SPELL-once | تدقيق | once | Astra 3 | **فاشل** | تجاهل الخطأ الإملائي مرة واحدة غير منفّذ في الواجهة بعد (Astra 3 / Astra 2) |
| SPELL-all | تدقيق | all | Astra 3 | **ناجح** | notepad-features proofing_dictionary_and_switches + main.rs (التبديل والقاموس والاستثناءات؛ التسطير الحي محجوب بـ 0x80070005) |
| SPELL-repeat | تدقيق | repeat | Astra 3 | **فاشل** | كشف/حذف الكلمة المكررة غير منفّذ بعد (Astra 3) |
| MD-new | Markdown | new | Astra 3 | **فاشل** | أمر تحرير/جدول/صور Markdown تفاعلي متقدم لم يُنفّذ في الواجهة بعد (Astra 3 / Astra 2) |
| MD-source | Markdown | source | Astra 3 | **ناجح** | مُثبت في tests/features/phase2.rs + tests/features/bridge + integration/app (الحفاظ على المصدر والنهايات وعدم تحويل TXT) |
| MD-preview | Markdown | preview | Astra 3 | **ناجح** | مُثبت في tests/features/phase2.rs + tests/features/bridge + integration/app (الحفاظ على المصدر والنهايات وعدم تحويل TXT) |
| MD-default | Markdown | default | Astra 3 | **ناجح** | مُثبت في tests/features/phase2.rs + tests/features/bridge + integration/app (الحفاظ على المصدر والنهايات وعدم تحويل TXT) |
| MD-disable | Markdown | disable | Astra 3 | **فاشل** | أمر تحرير/جدول/صور Markdown تفاعلي متقدم لم يُنفّذ في الواجهة بعد (Astra 3 / Astra 2) |
| MD-unsupported | Markdown | unsupported | Astra 3 | **فاشل** | أمر تحرير/جدول/صور Markdown تفاعلي متقدم لم يُنفّذ في الواجهة بعد (Astra 3 / Astra 2) |
| MD-external | Markdown | external | Astra 3 | **فاشل** | أمر تحرير/جدول/صور Markdown تفاعلي متقدم لم يُنفّذ في الواجهة بعد (Astra 3 / Astra 2) |
| MD-txt | Markdown | txt | Astra 3 | **ناجح** | مُثبت في tests/features/phase2.rs + tests/features/bridge + integration/app (الحفاظ على المصدر والنهايات وعدم تحويل TXT) |
| MD-save | Markdown | save | Astra 3 | **فاشل** | أمر تحرير/جدول/صور Markdown تفاعلي متقدم لم يُنفّذ في الواجهة بعد (Astra 3 / Astra 2) |
| MD-bold | Markdown | bold | Astra 3 | **ناجح** | مُثبت في tests/features/phase2.rs + tests/features/bridge + integration/app (الحفاظ على المصدر والنهايات وعدم تحويل TXT) |
| MD-italic | Markdown | italic | Astra 3 | **ناجح** | مُثبت في tests/features/phase2.rs + tests/features/bridge + integration/app (الحفاظ على المصدر والنهايات وعدم تحويل TXT) |
| MD-strike | Markdown | strike | Astra 3 | **ناجح** | مُثبت في tests/features/phase2.rs + tests/features/bridge + integration/app (الحفاظ على المصدر والنهايات وعدم تحويل TXT) |
| MD-clear | Markdown | clear | Astra 3 | **ناجح** | مُثبت في tests/features/phase2.rs + tests/features/bridge + integration/app (الحفاظ على المصدر والنهايات وعدم تحويل TXT) |
| MD-body | Markdown | body | Astra 3 | **ناجح** | مُثبت في tests/features/phase2.rs + tests/features/bridge + integration/app (الحفاظ على المصدر والنهايات وعدم تحويل TXT) |
| MD-bullet | Markdown | bullet | Astra 3 | **ناجح** | مُثبت في tests/features/phase2.rs + tests/features/bridge + integration/app (الحفاظ على المصدر والنهايات وعدم تحويل TXT) |
| MD-number | Markdown | number | Astra 3 | **ناجح** | مُثبت في tests/features/phase2.rs + tests/features/bridge + integration/app (الحفاظ على المصدر والنهايات وعدم تحويل TXT) |
| MD-task | Markdown | task | Astra 3 | **ناجح** | مُثبت في tests/features/phase2.rs + tests/features/bridge + integration/app (الحفاظ على المصدر والنهايات وعدم تحويل TXT) |
| MD-indent | Markdown | indent | Astra 3 | **فاشل** | أمر تحرير/جدول/صور Markdown تفاعلي متقدم لم يُنفّذ في الواجهة بعد (Astra 3 / Astra 2) |
| MD-dedent | Markdown | dedent | Astra 3 | **فاشل** | أمر تحرير/جدول/صور Markdown تفاعلي متقدم لم يُنفّذ في الواجهة بعد (Astra 3 / Astra 2) |
| MD-link | Markdown | link | Astra 3 | **ناجح** | مُثبت في tests/features/phase2.rs + tests/features/bridge + integration/app (الحفاظ على المصدر والنهايات وعدم تحويل TXT) |
| MD-edit | Markdown | edit | Astra 3 | **فاشل** | أمر تحرير/جدول/صور Markdown تفاعلي متقدم لم يُنفّذ في الواجهة بعد (Astra 3 / Astra 2) |
| MD-remove | Markdown | remove | Astra 3 | **فاشل** | أمر تحرير/جدول/صور Markdown تفاعلي متقدم لم يُنفّذ في الواجهة بعد (Astra 3 / Astra 2) |
| MD-open | Markdown | open | Astra 3 | **فاشل** | أمر تحرير/جدول/صور Markdown تفاعلي متقدم لم يُنفّذ في الواجهة بعد (Astra 3 / Astra 2) |
| MD-table | Markdown | table | Astra 3 | **فاشل** | جزئي: معاينة نصية للجدول فقط دون محرر جداول تفاعلي (Astra 3 / Astra 2) |
| MD-rowup | Markdown | rowup | Astra 3 | **فاشل** | أمر تحرير/جدول/صور Markdown تفاعلي متقدم لم يُنفّذ في الواجهة بعد (Astra 3 / Astra 2) |
| MD-rowdown | Markdown | rowdown | Astra 3 | **فاشل** | أمر تحرير/جدول/صور Markdown تفاعلي متقدم لم يُنفّذ في الواجهة بعد (Astra 3 / Astra 2) |
| MD-colleft | Markdown | colleft | Astra 3 | **فاشل** | أمر تحرير/جدول/صور Markdown تفاعلي متقدم لم يُنفّذ في الواجهة بعد (Astra 3 / Astra 2) |
| MD-colright | Markdown | colright | Astra 3 | **فاشل** | أمر تحرير/جدول/صور Markdown تفاعلي متقدم لم يُنفّذ في الواجهة بعد (Astra 3 / Astra 2) |
| MD-rowdel | Markdown | rowdel | Astra 3 | **فاشل** | أمر تحرير/جدول/صور Markdown تفاعلي متقدم لم يُنفّذ في الواجهة بعد (Astra 3 / Astra 2) |
| MD-coldel | Markdown | coldel | Astra 3 | **فاشل** | أمر تحرير/جدول/صور Markdown تفاعلي متقدم لم يُنفّذ في الواجهة بعد (Astra 3 / Astra 2) |
| MD-image | Markdown | image | Astra 3 | **فاشل** | جزئي: عرض نصي لمرجع الصورة فقط دون تحميل خارجي أو إدراج صور (Astra 3 / Astra 2) |
| MD-url | Markdown | url | Astra 3 | **فاشل** | أمر تحرير/جدول/صور Markdown تفاعلي متقدم لم يُنفّذ في الواجهة بعد (Astra 3 / Astra 2) |
| MD-replace | Markdown | replace | Astra 3 | **فاشل** | أمر تحرير/جدول/صور Markdown تفاعلي متقدم لم يُنفّذ في الواجهة بعد (Astra 3 / Astra 2) |
| MD-missing | Markdown | missing | Astra 3 | **فاشل** | أمر تحرير/جدول/صور Markdown تفاعلي متقدم لم يُنفّذ في الواجهة بعد (Astra 3 / Astra 2) |
| MD-trust | Markdown | trust | Astra 3 | **فاشل** | أمر تحرير/جدول/صور Markdown تفاعلي متقدم لم يُنفّذ في الواجهة بعد (Astra 3 / Astra 2) |
| MD-h1 | Markdown | h1 | Astra 3 | **ناجح** | مُثبت في tests/features/phase2.rs + tests/features/bridge + integration/app (الحفاظ على المصدر والنهايات وعدم تحويل TXT) |
| MD-h2 | Markdown | h2 | Astra 3 | **ناجح** | مُثبت في tests/features/phase2.rs + tests/features/bridge + integration/app (الحفاظ على المصدر والنهايات وعدم تحويل TXT) |
| MD-h3 | Markdown | h3 | Astra 3 | **ناجح** | مُثبت في tests/features/phase2.rs + tests/features/bridge + integration/app (الحفاظ على المصدر والنهايات وعدم تحويل TXT) |
| MD-h4 | Markdown | h4 | Astra 3 | **ناجح** | مُثبت في tests/features/phase2.rs + tests/features/bridge + integration/app (الحفاظ على المصدر والنهايات وعدم تحويل TXT) |
| MD-h5 | Markdown | h5 | Astra 3 | **ناجح** | مُثبت في tests/features/phase2.rs + tests/features/bridge + integration/app (الحفاظ على المصدر والنهايات وعدم تحويل TXT) |
| MD-h6 | Markdown | h6 | Astra 3 | **ناجح** | مُثبت في tests/features/phase2.rs + tests/features/bridge + integration/app (الحفاظ على المصدر والنهايات وعدم تحويل TXT) |
| AI-write | أدوات كتابة | write | Astra 3 | **محجوب** | لا يوجد مزوّد ذكاء اصطناعي سحابي/محلي مصرح به في بيئة الاختبار (A3-07) |
| AI-rewrite | أدوات كتابة | rewrite | Astra 3 | **محجوب** | لا يوجد مزوّد ذكاء اصطناعي سحابي/محلي مصرح به في بيئة الاختبار (A3-07) |
| AI-summary | أدوات كتابة | summary | Astra 3 | **محجوب** | لا يوجد مزوّد ذكاء اصطناعي سحابي/محلي مصرح به في بيئة الاختبار (A3-07) |
| AI-tone | أدوات كتابة | tone | Astra 3 | **محجوب** | لا يوجد مزوّد ذكاء اصطناعي سحابي/محلي مصرح به في بيئة الاختبار (A3-07) |
| AI-length | أدوات كتابة | length | Astra 3 | **محجوب** | لا يوجد مزوّد ذكاء اصطناعي سحابي/محلي مصرح به في بيئة الاختبار (A3-07) |
| AI-format | أدوات كتابة | format | Astra 3 | **محجوب** | لا يوجد مزوّد ذكاء اصطناعي سحابي/محلي مصرح به في بيئة الاختبار (A3-07) |
| AI-custom | أدوات كتابة | custom | Astra 3 | **محجوب** | لا يوجد مزوّد ذكاء اصطناعي سحابي/محلي مصرح به في بيئة الاختبار (A3-07) |
| AI-stream | أدوات كتابة | stream | Astra 3 | **محجوب** | لا يوجد مزوّد ذكاء اصطناعي سحابي/محلي مصرح به في بيئة الاختبار (A3-07) |
| AI-accept | أدوات كتابة | accept | Astra 3 | **محجوب** | لا يوجد مزوّد ذكاء اصطناعي سحابي/محلي مصرح به في بيئة الاختبار (A3-07) |
| AI-report | أدوات كتابة | report | Astra 3 | **محجوب** | لا يوجد مزوّد ذكاء اصطناعي سحابي/محلي مصرح به في بيئة الاختبار (A3-07) |
| AI-model | أدوات كتابة | model | Astra 3 | **محجوب** | لا يوجد مزوّد ذكاء اصطناعي سحابي/محلي مصرح به في بيئة الاختبار (A3-07) |
| AI-local | أدوات كتابة | local | Astra 3 | **محجوب** | لا يوجد مزوّد ذكاء اصطناعي سحابي/محلي مصرح به في بيئة الاختبار (A3-07) |
| AI-cloud | أدوات كتابة | cloud | Astra 3 | **محجوب** | لا يوجد مزوّد ذكاء اصطناعي سحابي/محلي مصرح به في بيئة الاختبار (A3-07) |
| AI-credits | أدوات كتابة | credits | Astra 3 | **محجوب** | لا يوجد مزوّد ذكاء اصطناعي سحابي/محلي مصرح به في بيئة الاختبار (A3-07) |
| AI-offline | أدوات كتابة | offline | Astra 3 | **ناجح** | مُثبت في writing_has_no_implicit_egress: منع كامل لأي إرسال خارجي دون تفعيل وموافقة صريحة |
| AI-off | أدوات كتابة | off | Astra 3 | **ناجح** | مُثبت في writing_has_no_implicit_egress: منع كامل لأي إرسال خارجي دون تفعيل وموافقة صريحة |
| UC-LRM | محارف تحكم | LRM | Astra 2 | **فاشل** | مُعرّف في contracts::UnicodeControlChar (مع ISS U+206A) لكن قائمة إدراج محارف التحكم في الواجهة لم تُربط بعد (Astra 2) |
| UC-RLM | محارف تحكم | RLM | Astra 2 | **فاشل** | مُعرّف في contracts::UnicodeControlChar (مع ISS U+206A) لكن قائمة إدراج محارف التحكم في الواجهة لم تُربط بعد (Astra 2) |
| UC-ZWJ | محارف تحكم | ZWJ | Astra 2 | **فاشل** | مُعرّف في contracts::UnicodeControlChar (مع ISS U+206A) لكن قائمة إدراج محارف التحكم في الواجهة لم تُربط بعد (Astra 2) |
| UC-ZWNJ | محارف تحكم | ZWNJ | Astra 2 | **فاشل** | مُعرّف في contracts::UnicodeControlChar (مع ISS U+206A) لكن قائمة إدراج محارف التحكم في الواجهة لم تُربط بعد (Astra 2) |
| UC-LRE | محارف تحكم | LRE | Astra 2 | **فاشل** | مُعرّف في contracts::UnicodeControlChar (مع ISS U+206A) لكن قائمة إدراج محارف التحكم في الواجهة لم تُربط بعد (Astra 2) |
| UC-RLE | محارف تحكم | RLE | Astra 2 | **فاشل** | مُعرّف في contracts::UnicodeControlChar (مع ISS U+206A) لكن قائمة إدراج محارف التحكم في الواجهة لم تُربط بعد (Astra 2) |
| UC-LRO | محارف تحكم | LRO | Astra 2 | **فاشل** | مُعرّف في contracts::UnicodeControlChar (مع ISS U+206A) لكن قائمة إدراج محارف التحكم في الواجهة لم تُربط بعد (Astra 2) |
| UC-RLO | محارف تحكم | RLO | Astra 2 | **فاشل** | مُعرّف في contracts::UnicodeControlChar (مع ISS U+206A) لكن قائمة إدراج محارف التحكم في الواجهة لم تُربط بعد (Astra 2) |
| UC-PDF | محارف تحكم | PDF | Astra 2 | **فاشل** | مُعرّف في contracts::UnicodeControlChar (مع ISS U+206A) لكن قائمة إدراج محارف التحكم في الواجهة لم تُربط بعد (Astra 2) |
| UC-NADS | محارف تحكم | NADS | Astra 2 | **فاشل** | مُعرّف في contracts::UnicodeControlChar (مع ISS U+206A) لكن قائمة إدراج محارف التحكم في الواجهة لم تُربط بعد (Astra 2) |
| UC-NODS | محارف تحكم | NODS | Astra 2 | **فاشل** | مُعرّف في contracts::UnicodeControlChar (مع ISS U+206A) لكن قائمة إدراج محارف التحكم في الواجهة لم تُربط بعد (Astra 2) |
| UC-ASS | محارف تحكم | ASS | Astra 2 | **فاشل** | مُعرّف في contracts::UnicodeControlChar (مع ISS U+206A) لكن قائمة إدراج محارف التحكم في الواجهة لم تُربط بعد (Astra 2) |
| UC-ISS | محارف تحكم | ISS | Astra 2 | **فاشل** | مُعرّف في contracts::UnicodeControlChar (مع ISS U+206A) لكن قائمة إدراج محارف التحكم في الواجهة لم تُربط بعد (Astra 2) |
| EDIT-backspace | تحرير | backspace | Astra 2 | **ناجح** | notepad-core + notepad-ui (native.rs, platform.rs: WM_CHAR، تراجع/إعادة، .LOG، تنقل بالكلمة، لصق صامت، Ctrl+Shift) |
| VIEW-column | عرض | column | Astra 2 | **ناجح** | notepad-ui (view.rs, native.rs, platform.rs: Direct2D/DirectWrite، خطوط، مظهر داكن/فاتح/نظام، تباين عالٍ، تكبير، وضع تركيز) |
| UC-AAFS | محارف تحكم | AAFS | Astra 2 | **فاشل** | مُعرّف في contracts::UnicodeControlChar (مع ISS U+206A) لكن قائمة إدراج محارف التحكم في الواجهة لم تُربط بعد (Astra 2) |
| UC-IAFS | محارف تحكم | IAFS | Astra 2 | **فاشل** | مُعرّف في contracts::UnicodeControlChar (مع ISS U+206A) لكن قائمة إدراج محارف التحكم في الواجهة لم تُربط بعد (Astra 2) |
| UC-RS | محارف تحكم | RS | Astra 2 | **فاشل** | مُعرّف في contracts::UnicodeControlChar (مع ISS U+206A) لكن قائمة إدراج محارف التحكم في الواجهة لم تُربط بعد (Astra 2) |
| UC-US | محارف تحكم | US | Astra 2 | **فاشل** | مُعرّف في contracts::UnicodeControlChar (مع ISS U+206A) لكن قائمة إدراج محارف التحكم في الواجهة لم تُربط بعد (Astra 2) |
| DEV-on | برمجة | on | Astra 3 | **ناجح** | notepad-features (17 حزمة كسولة، نقاط حفظ كل 64 سطرًا، تطابق أقواس، إزاحة تلقائية، حارس 20 MiB) + notepad-ui/app |
| DEV-lines | برمجة | lines | Astra 3 | **فاشل** | عمود أرقام الأسطر المرئي في وضع البرمجة غير مرسوم في View بعد (Astra 2) |
| DEV-bracket | برمجة | bracket | Astra 3 | **ناجح** | notepad-features (17 حزمة كسولة، نقاط حفظ كل 64 سطرًا، تطابق أقواس، إزاحة تلقائية، حارس 20 MiB) + notepad-ui/app |
| DEV-indent | برمجة | indent | Astra 3 | **ناجح** | notepad-features (17 حزمة كسولة، نقاط حفظ كل 64 سطرًا، تطابق أقواس، إزاحة تلقائية، حارس 20 MiB) + notepad-ui/app |
| DEV-manual | برمجة | manual | Astra 3 | **ناجح** | notepad-features (17 حزمة كسولة، نقاط حفظ كل 64 سطرًا، تطابق أقواس، إزاحة تلقائية، حارس 20 MiB) + notepad-ui/app |
| DEV-auto | برمجة | auto | Astra 3 | **ناجح** | notepad-features (17 حزمة كسولة، نقاط حفظ كل 64 سطرًا، تطابق أقواس، إزاحة تلقائية، حارس 20 MiB) + notepad-ui/app |
| DEV-cancel | برمجة | cancel | Astra 3 | **ناجح** | notepad-features (17 حزمة كسولة، نقاط حفظ كل 64 سطرًا، تطابق أقواس، إزاحة تلقائية، حارس 20 MiB) + notepad-ui/app |
| DEV-large | برمجة | large | Astra 3 | **ناجح** | notepad-features (17 حزمة كسولة، نقاط حفظ كل 64 سطرًا، تطابق أقواس، إزاحة تلقائية، حارس 20 MiB) + notepad-ui/app |
| LANG-system | توطين | system | Astra 3 | **ناجح** | CatalogLocalization::system_locale() + en-US/ar-SA/fallback + check_catalogs.py (86 لغة، 0 مفاتيح مفقودة) |
| LANG-manual | توطين | manual | Astra 3 | **ناجح** | CatalogLocalization::system_locale() + en-US/ar-SA/fallback + check_catalogs.py (86 لغة، 0 مفاتيح مفقودة) |
| LANG-fallback | توطين | fallback | Astra 3 | **ناجح** | CatalogLocalization::system_locale() + en-US/ar-SA/fallback + check_catalogs.py (86 لغة، 0 مفاتيح مفقودة) |
| KEY-1 | اختصار | Ctrl+N | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-2 | اختصار | Ctrl+T | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-3 | اختصار | Ctrl+Shift+N | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-4 | اختصار | Ctrl+O | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-5 | اختصار | Ctrl+S | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-6 | اختصار | Ctrl+Shift+S | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-7 | اختصار | Ctrl+Alt+S | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-8 | اختصار | Ctrl+P | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-9 | اختصار | Ctrl+W | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-10 | اختصار | Ctrl+Shift+W | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-11 | اختصار | Alt+F4 | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-12 | اختصار | Ctrl+Shift+T | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-13 | اختصار | Ctrl+Tab | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-14 | اختصار | Ctrl+Shift+Tab | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-15 | اختصار | Ctrl+Z | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-16 | اختصار | Ctrl+Y | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-17 | اختصار | Ctrl+X | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-18 | اختصار | Ctrl+C | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-19 | اختصار | Ctrl+V | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-20 | اختصار | Delete | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-21 | اختصار | Ctrl+A | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-22 | اختصار | Ctrl+F | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-23 | اختصار | F3 | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-24 | اختصار | Shift+F3 | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-25 | اختصار | Ctrl+H | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-26 | اختصار | Esc | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-27 | اختصار | Ctrl+G | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-28 | اختصار | F5 | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-29 | اختصار | Ctrl+E | Astra 2 | **فاشل** | Ctrl+E (بحث Bing) غير مربوط (Astra 2) |
| KEY-30 | اختصار | Ctrl++ | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-31 | اختصار | Ctrl+- | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-32 | اختصار | Ctrl+0 | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-33 | اختصار | Ctrl+Wheel | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-34 | اختصار | Ctrl+B | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-35 | اختصار | Ctrl+I | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-36 | اختصار | Ctrl+Shift+X | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-37 | اختصار | Ctrl+Space | Astra 2 | **فاشل** | Ctrl+Space (مسح تنسيق Markdown) غير مربوط في native.rs بعد — الدالة جاهزة في FeatureMarkdown (Astra 2) |
| KEY-38 | اختصار | Ctrl+K | Astra 2 | **فاشل** | Ctrl+K (إدراج رابط Markdown) غير مربوط في native.rs بعد — الدالة جاهزة في FeatureMarkdown (Astra 2) |
| KEY-39 | اختصار | Ctrl+Click | Astra 2 | **فاشل** | Ctrl+Click (اتباع رابط) غير منفّذ؛ الروابط خاملة عمدًا للأمان حاليًا (Astra 2) |
| KEY-40 | اختصار | Shift+F10 | Astra 2 | **محجوب** | محجوب: يعتمد على قائمة اقتراحات التدقيق الإملائي الحي المحجوبة (0x80070005) |
| KEY-41 | اختصار | Ctrl+D | Astra 2 | **محجوب** | محجوب: لا يوجد مزوّد ذكاء اصطناعي مصرح به (A3-07) |
| KEY-42 | اختصار | Ctrl+M | Astra 2 | **محجوب** | محجوب: لا يوجد مزوّد ذكاء اصطناعي مصرح به (A3-07) |
| KEY-43 | اختصار | Ctrl+Q | Astra 2 | **محجوب** | محجوب: لا يوجد مزوّد ذكاء اصطناعي مصرح به (A3-07) |
| KEY-44 | اختصار | F1 | Astra 2 | **فاشل** | F1 (مساعدة) غير مربوط (Astra 2) |
| KEY-45 | اختصار | Ctrl+Home | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-46 | اختصار | Ctrl+End | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-47 | اختصار | Home | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-48 | اختصار | End | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-49 | اختصار | Ctrl+Left | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-50 | اختصار | Ctrl+Right | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-51 | اختصار | Ctrl+Backspace | Astra 2 | **فاشل** | Ctrl+Backspace (حذف الكلمة السابقة) غير مربوط بعد (Astra 2) |
| KEY-52 | اختصار | Ctrl+Delete | Astra 2 | **فاشل** | Ctrl+Delete (حذف الكلمة التالية) غير مربوط بعد (Astra 2) |
| KEY-53 | اختصار | Ctrl+Shift+Left | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-54 | اختصار | Ctrl+Shift+Right | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-55 | اختصار | Ctrl+Shift+Home | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-56 | اختصار | Ctrl+Shift+End | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-57 | اختصار | Ctrl+RightShift | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-58 | اختصار | Ctrl+LeftShift | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-59 | اختصار | Ctrl+Shift+Z | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-60 | اختصار | Ctrl+Shift+V | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-61 | اختصار | Alt | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-62 | اختصار | F6 | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| EDIT-backspace-emoji | تحرير | backspace-emoji | Astra 2 | **ناجح** | notepad-core + notepad-ui (native.rs, platform.rs: WM_CHAR، تراجع/إعادة، .LOG، تنقل بالكلمة، لصق صامت، Ctrl+Shift) |
| EDIT-plain | تحرير | plain | Astra 2 | **ناجح** | notepad-core + notepad-ui (native.rs, platform.rs: WM_CHAR، تراجع/إعادة، .LOG، تنقل بالكلمة، لصق صامت، Ctrl+Shift) |
| SETTINGS-reset | إعدادات | reset | Astra 2 | **فاشل** | زر إعادة ضبط الإعدادات الافتراضية داخل الواجهة غير مربوط بعد (Astra 2) |
| SETTINGS-wipe | إعدادات | wipe | Astra 1 | **ناجح** | FileSessionStore::wipe_all_local_snapshots + UiApp::clear_session + integration/app settings_store |
| VIEW-settings | عرض | settings | Astra 2 | **ناجح** | notepad-ui (view.rs, native.rs, platform.rs: Direct2D/DirectWrite، خطوط، مظهر داكن/فاتح/نظام، تباين عالٍ، تكبير، وضع تركيز) |
| VIEW-shortcuts | عرض | shortcuts | Astra 2 | **فاشل** | حوار عرض الاختصارات داخل التطبيق غير منفّذ بعد — متاح في SHORTCUTS.md (Astra 2) |
| DEV-resume | برمجة | resume | Astra 3 | **فاشل** | زر استئناف التحليل يدويًا بعد تعليق الملف الضخم غير مربوط في الواجهة بعد (Astra 2) |
| FIND-options | بحث | options | Astra 2 | **ناجح** | notepad-features (25/25 + regex_100_mib) + notepad-ui (أزرار الحالة/الكلمة/Regex) + notepad-app (بحث متزامن ورفض StaleRevision) |
| KEY-63 | اختصار | Alt+Z | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-64 | اختصار | Ctrl+WheelUp | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-65 | اختصار | Ctrl+WheelDown | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-66 | اختصار | Ctrl+1 | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-67 | اختصار | Ctrl+2 | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-68 | اختصار | Ctrl+3 | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-69 | اختصار | Ctrl+4 | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-70 | اختصار | Ctrl+5 | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-71 | اختصار | Ctrl+6 | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-72 | اختصار | Ctrl+7 | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-73 | اختصار | Ctrl+8 | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| KEY-74 | اختصار | Ctrl+9 | Astra 2 | **ناجح** | notepad-ui native.rs::shortcut + tests (shortcuts_do_not_flip_direction, messages_and_layout_invalidation) |
| UI-af-za | لغة واجهة | af-ZA | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-am-et | لغة واجهة | am-ET | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-ar-sa | لغة واجهة | ar-SA | Astra 3 | **محجوب** | الموارد مكتملة آليًا 191/191 ومختبرة في NeonNotepad.exe (LTR/RTL)، لكن شرط القبول (المراجعة البشرية وفحص Narrator والتكبير 300% الحي) غير منفّذ |
| UI-as-in | لغة واجهة | as-IN | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-az-latn-az | لغة واجهة | az-Latn-AZ | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-bg-bg | لغة واجهة | bg-BG | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-bn-in | لغة واجهة | bn-IN | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-bs-latn-ba | لغة واجهة | bs-Latn-BA | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-ca-es | لغة واجهة | ca-ES | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-ca-es-valencia | لغة واجهة | ca-ES-valencia | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-cs-cz | لغة واجهة | cs-CZ | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-cy-gb | لغة واجهة | cy-GB | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-da-dk | لغة واجهة | da-DK | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-de-de | لغة واجهة | de-DE | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-el-gr | لغة واجهة | el-GR | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-en-gb | لغة واجهة | en-GB | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-en-us | لغة واجهة | en-US | Astra 3 | **محجوب** | الموارد مكتملة آليًا 191/191 ومختبرة في NeonNotepad.exe (LTR/RTL)، لكن شرط القبول (المراجعة البشرية وفحص Narrator والتكبير 300% الحي) غير منفّذ |
| UI-es-es | لغة واجهة | es-ES | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-es-mx | لغة واجهة | es-MX | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-et-ee | لغة واجهة | et-EE | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-eu-es | لغة واجهة | eu-ES | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-fa-ir | لغة واجهة | fa-IR | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-fi-fi | لغة واجهة | fi-FI | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-fil-ph | لغة واجهة | fil-PH | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-fr-ca | لغة واجهة | fr-CA | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-fr-fr | لغة واجهة | fr-FR | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-ga-ie | لغة واجهة | ga-IE | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-gd-gb | لغة واجهة | gd-GB | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-gl-es | لغة واجهة | gl-ES | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-gu-in | لغة واجهة | gu-IN | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-he-il | لغة واجهة | he-IL | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-hi-in | لغة واجهة | hi-IN | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-hr-hr | لغة واجهة | hr-HR | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-hu-hu | لغة واجهة | hu-HU | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-hy-am | لغة واجهة | hy-AM | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-id-id | لغة واجهة | id-ID | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-is-is | لغة واجهة | is-IS | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-it-it | لغة واجهة | it-IT | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-ja-jp | لغة واجهة | ja-JP | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-ka-ge | لغة واجهة | ka-GE | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-kk-kz | لغة واجهة | kk-KZ | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-km-kh | لغة واجهة | km-KH | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-kn-in | لغة واجهة | kn-IN | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-kok-in | لغة واجهة | kok-IN | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-ko-kr | لغة واجهة | ko-KR | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-lb-lu | لغة واجهة | lb-LU | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-lo-la | لغة واجهة | lo-LA | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-lt-lt | لغة واجهة | lt-LT | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-lv-lv | لغة واجهة | lv-LV | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-mi-nz | لغة واجهة | mi-NZ | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-mk-mk | لغة واجهة | mk-MK | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-ml-in | لغة واجهة | ml-IN | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-mr-in | لغة واجهة | mr-IN | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-ms-my | لغة واجهة | ms-MY | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-mt-mt | لغة واجهة | mt-MT | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-nb-no | لغة واجهة | nb-NO | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-ne-np | لغة واجهة | ne-NP | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-nl-nl | لغة واجهة | nl-NL | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-nn-no | لغة واجهة | nn-NO | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-or-in | لغة واجهة | or-IN | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-pa-in | لغة واجهة | pa-IN | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-pl-pl | لغة واجهة | pl-PL | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-pt-br | لغة واجهة | pt-BR | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-pt-pt | لغة واجهة | pt-PT | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-quz-pe | لغة واجهة | quz-PE | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-ro-ro | لغة واجهة | ro-RO | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-ru-ru | لغة واجهة | ru-RU | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-sk-sk | لغة واجهة | sk-SK | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-sl-si | لغة واجهة | sl-SI | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-sq-al | لغة واجهة | sq-AL | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-sr-cyrl-ba | لغة واجهة | sr-Cyrl-BA | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-sr-cyrl-rs | لغة واجهة | sr-Cyrl-RS | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-sr-latn-rs | لغة واجهة | sr-Latn-RS | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-sv-se | لغة واجهة | sv-SE | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-ta-in | لغة واجهة | ta-IN | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-te-in | لغة واجهة | te-IN | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-th-th | لغة واجهة | th-TH | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-tr-tr | لغة واجهة | tr-TR | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-tt-ru | لغة واجهة | tt-RU | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-ug-cn | لغة واجهة | ug-CN | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-uk-ua | لغة واجهة | uk-UA | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-ur-pk | لغة واجهة | ur-PK | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-uz-latn-uz | لغة واجهة | uz-Latn-UZ | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-vi-vn | لغة واجهة | vi-VN | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-zh-cn | لغة واجهة | zh-CN | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| UI-zh-tw | لغة واجهة | zh-TW | Astra 3 | **فاشل** | ترجمة جزئية/مسودة (12/191 أو رجوع إلى en-US) بدون مراجعة بشرية كاملة بعد (Astra 3) |
| CODE-1 | لغة برمجة | JSON | Astra 3 | **ناجح** | src/features/grammars/*.json (17 لغة) + tests/features/phase2.rs lazy_detection_and_packs + docs/programming_languages.md |
| CODE-2 | لغة برمجة | HTML | Astra 3 | **ناجح** | src/features/grammars/*.json (17 لغة) + tests/features/phase2.rs lazy_detection_and_packs + docs/programming_languages.md |
| CODE-3 | لغة برمجة | CSS | Astra 3 | **ناجح** | src/features/grammars/*.json (17 لغة) + tests/features/phase2.rs lazy_detection_and_packs + docs/programming_languages.md |
| CODE-4 | لغة برمجة | JavaScript | Astra 3 | **ناجح** | src/features/grammars/*.json (17 لغة) + tests/features/phase2.rs lazy_detection_and_packs + docs/programming_languages.md |
| CODE-5 | لغة برمجة | TypeScript | Astra 3 | **ناجح** | src/features/grammars/*.json (17 لغة) + tests/features/phase2.rs lazy_detection_and_packs + docs/programming_languages.md |
| CODE-6 | لغة برمجة | Python | Astra 3 | **ناجح** | src/features/grammars/*.json (17 لغة) + tests/features/phase2.rs lazy_detection_and_packs + docs/programming_languages.md |
| CODE-7 | لغة برمجة | C | Astra 3 | **ناجح** | src/features/grammars/*.json (17 لغة) + tests/features/phase2.rs lazy_detection_and_packs + docs/programming_languages.md |
| CODE-8 | لغة برمجة | C++ | Astra 3 | **ناجح** | src/features/grammars/*.json (17 لغة) + tests/features/phase2.rs lazy_detection_and_packs + docs/programming_languages.md |
| CODE-9 | لغة برمجة | C# | Astra 3 | **ناجح** | src/features/grammars/*.json (17 لغة) + tests/features/phase2.rs lazy_detection_and_packs + docs/programming_languages.md |
| CODE-10 | لغة برمجة | Rust | Astra 3 | **ناجح** | src/features/grammars/*.json (17 لغة) + tests/features/phase2.rs lazy_detection_and_packs + docs/programming_languages.md |
| CODE-11 | لغة برمجة | Java | Astra 3 | **ناجح** | src/features/grammars/*.json (17 لغة) + tests/features/phase2.rs lazy_detection_and_packs + docs/programming_languages.md |
| CODE-12 | لغة برمجة | SQL | Astra 3 | **ناجح** | src/features/grammars/*.json (17 لغة) + tests/features/phase2.rs lazy_detection_and_packs + docs/programming_languages.md |
| CODE-13 | لغة برمجة | PowerShell | Astra 3 | **ناجح** | src/features/grammars/*.json (17 لغة) + tests/features/phase2.rs lazy_detection_and_packs + docs/programming_languages.md |
| CODE-14 | لغة برمجة | Bash | Astra 3 | **ناجح** | src/features/grammars/*.json (17 لغة) + tests/features/phase2.rs lazy_detection_and_packs + docs/programming_languages.md |
| CODE-15 | لغة برمجة | XML | Astra 3 | **ناجح** | src/features/grammars/*.json (17 لغة) + tests/features/phase2.rs lazy_detection_and_packs + docs/programming_languages.md |
| CODE-16 | لغة برمجة | YAML | Astra 3 | **ناجح** | src/features/grammars/*.json (17 لغة) + tests/features/phase2.rs lazy_detection_and_packs + docs/programming_languages.md |
| CODE-17 | لغة برمجة | Markdown | Astra 3 | **ناجح** | src/features/grammars/*.json (17 لغة) + tests/features/phase2.rs lazy_detection_and_packs + docs/programming_languages.md |
