# عقد وحدات الإزاحات النصية والتحويل بين المحرك والواجهة — `contracts/offsets_and_text.md`

- **المسؤول عن العقد:** Neon
- **المرجع:** `TASKS.md` (`N-01`, `A3-03`) و`docs/decisions.md` (`ADR-004`)

---

## 1. المبدأ الحاكم: عدم خلط وحدات الإزاحة أبدًا

يعمل المحرك (`src/core`) بكفاءة عالية على UTF-8 (مع الحفاظ الحرفي على البايتات الخام)، بينما تعمل واجهات Windows الأصلية (DirectWrite `IDWriteTextLayout`، `IMM32`، `UI Automation` `ITextRangeProvider`، وحوارات Win32) بـ **وحدات UTF-16 (`UINT32` / `u16` code units)**.

لذلك تُعرَّف جميع الإزاحات بأنواع قوية منفصلة (Newtypes) يُمنع تمرير أرقام عارية بدلها عبر حدود الوحدات:

| النوع | التعريف الدقيق | أين يُستخدم؟ |
| --- | --- | --- |
| `ByteOffset(u64)` | إزاحة بايت من بداية المستند في المخزن المعياري (دائمًا على حد محرف UTF-8 صالح؛ `0..=byte_len`) | المعيار الوحيد في `src/core` و`EditBatch` ونتائج البحث والتراجع |
| `LineIndex(u32)` | رقم السطر بدءًا من `0` داخليًا (`0..line_count`) | المحرك، فهرس الأسطر، نافذة العرض، التلوين، التدقيق |
| `DisplayLineNumber(u32)` | رقم السطر بدءًا من `1` (`line.0 + 1`) | العرض البصري فقط: شريط الحالة، أرقام الأسطر، حوار الانتقال لسطر (`Ctrl+G`) |
| `LineUtf16Col(u32)` | إزاحة بوحدات UTF-16 **نسبةً لبداية السطر دائمًا** (وليست نسبية للشريحة) | الحدود المباشرة مع DirectWrite (تُطرح `slice.slice_utf16_start` محليًا داخل طبقة الرسم فقط) |
| `LineUtf16Pos { line: LineIndex, col: LineUtf16Col }` | الإحداثية القياسية للتبادل بين `core` و`ui` و`features` | المؤشر، التحديد، نطاقات التلوين والتدقيق، موضع IME |
| `Utf16Offset(u64)` | إزاحة بوحدات UTF-16 من بداية المستند | مخصصة لواجهة `UI Automation` (`ITextProvider` / `ITextRangeProvider`) عند الحاجة فقط |
| `DisplayColumn(u32)` | عمود العرض في شريط الحالة (بدءًا من `1`؛ يُوثَّق تطابقه مع المرجع في `docs/parity.md` بخصوص Tabs وSurrogates) | شريط الحالة فقط |

---

## 2. شريحة العرض للأسطر الطويلة جدًا (`LineViewportSlice`)

ملفات الاختبار تشمل سطرًا واحدًا طويلًا جدًا (مثل 10 MB أو 100 MB بلا `\n`). تمرير سطر بهذا الطول إلى `IDWriteTextLayout` سيستنزف الذاكرة ويجمّد الواجهة.

لذلك يفرض العقد تقطيع أي سطر يتجاوز `MAX_LAYOUT_SLICE_BYTES` (الافتراضي الموصى به: `16_384` بايت، يُضبط على حد عنقود Grapheme/مسافة بيضاء آمنة):

```text
struct LineViewportSlice {
    doc_id: DocumentId,
    revision: Revision,
    line: LineIndex,
    slice_byte_start: ByteOffset,   // بداية الشريحة داخل المستند
    slice_byte_end: ByteOffset,     // نهاية الشريحة داخل المستند
    slice_utf16_start: u32,         // إزاحة UTF-16 من بداية السطر (للتحويل الدقيق)
    utf16_text: Vec<u16>,           // نص الشريحة جاهزًا لـ IDWriteTextLayout دون نهاية السطر
    is_truncated_line: bool,        // true إذا كان السطر أطول من الشريحة الواحدة
    line_ending: LineEndingKind,    // None | Crlf | Lf | Cr
}
```

- أي نطاق تلوين أو تدقيق أو تحديد يُرسم على `IDWriteTextLayout` يُقص ويُزاح نسبيًا إلى `[0..slice.utf16_text.len()]` باستخدام `slice_utf16_start` قبل استدعاء DirectWrite.

---

## 3. دوال التحويل الإلزامية (يوفّرها `src/core` على `DocumentSnapshot`)

1. `byte_to_line_utf16(&self, offset: ByteOffset) -> Option<LineUtf16Pos>`
   - يُعيد `None` إذا كان `offset > byte_len` أو غير محاذى لحد UTF-8 صالح أو واقعًا في منتصف `\r\n` (لا `panic` ولا تصحيح صامت يُخفي خطأ المتصل).
2. `line_utf16_to_byte(&self, pos: LineUtf16Pos) -> Option<ByteOffset>` و`line_utf16_to_byte_biased(&self, pos: LineUtf16Pos, bias: MoveBias) -> Option<ByteOffset>`
   - حيث `enum MoveBias { Backward, Forward }`؛ وتُكافئ `line_utf16_to_byte(pos)` استدعاء `line_utf16_to_byte_biased(pos, MoveBias::Backward)` افتراضيًا.
   - `pos.col` دائمًا بوحدات UTF-16 من بداية السطر الكامل. يُعيد `None` إذا كان `pos.line >= line_count` أو `pos.col > line_utf16_len` (خارج حدود متن السطر).
   - إذا وقع `pos.col` في منتصف زوج بديل UTF-16 (Trailing Surrogate `0xDC00..=0xDFFF` مثل رمز تعبيري)، يضبطه `MoveBias::Backward` لبداية المحرف قبل الزوج البديل، و`MoveBias::Forward` لنهاية المحرف بعد الزوج البديل دون `panic` ودون إتلاف المحرف.
3. `line_viewport_slice(&self, line: LineIndex, approx_utf16_start: u32, max_bytes: usize) -> Option<LineViewportSlice>`
   - يُعيد `None` إذا كان `line >= line_count` أو `max_bytes == 0`.
   - يضمن ألا يقطع الشريحة في منتصف محرف UTF-8 أو زوج بديل UTF-16 أو عنقود Grapheme (مثل حرف عربي + تشكيل أو رمز تعبيري ZWJ). وإذا كان `max_bytes` أصغر من حجم أول عنقود Grapheme في الموضع المطلوب على سطر غير فارغ، تُعيد الدالة `None` (وفق طلب المحرك لمنع شرائح فارغة مضللة أو تجاوز سقف الذاكرة الصارم)، أو تُضمن شريحة واحدة صالحة عندما يكفي `max_bytes` لعنقود واحد على الأقل. *(ملاحظة للمستدعي: يجب أن يكون `max_bytes >= 64` عمليًا لتفادي `None` على العناقيد المركبة الطويلة.)*
4. `clamp_to_valid_caret(&self, offset: ByteOffset, bias: MoveBias) -> ByteOffset`
   - يطبّق القاعدتين الصارمتين أدناه (CRLF + Grapheme).
5. `utf16_doc_offset_to_byte(&self, offset: Utf16Offset) -> ByteOffset` و`byte_to_utf16_doc_offset(&self, offset: ByteOffset) -> Utf16Offset`
   - محسوبة تدريجيًا عبر فهرس الأسطر (كل عقدة فهرس تخزن عدد البايتات + عدد وحدات UTF-16 إن لزم) حتى تعمل واجهة `UI Automation` بسرعة `O(log N)` دون مسح المستند كاملًا.

---

## 4. ثوابت سلامة المؤشر والنص العربي والرموز المركبة (`A3-03`)

1. **ذرّية `\r\n` (CRLF Atomicity):**
   - يُمنع وضع المؤشر أو بداية/نهاية التحديد بين `\r` و`\n`.
   - التحرك لليمين/الأمام من قبل `\r\n` يقفز لبداية السطر التالي مباشرة؛ والتحرك للخلف يقفز لما قبل `\r`.
2. **سلامة عناقيد المحارف المركبة (UAX #29 Grapheme Clusters):**
   - حركة المؤشر بالأسهم (يسار/يمين)، الحذف للأمام (`Delete`)، التحديد، والقص/النسخ يجب ألا تشطر:
     - حرفًا عربيًا متبوعًا بعلامة أو أكثر من علامات التشكيل (`َ ً ُ ٌ ِ ٍ ْ ّ`).
     - رموزًا تعبيرية مركبة (`👨‍👩‍👧‍👦` عبر ZWJ، ومعدلات لون البشرة، وأعلام الدول Regional Indicators، ومحددات الاختلاف `VS16`).
     - محارف هندية/عبرية ذات علامات تركيبية.
   - **قاعدة `Backspace`:** يُوثّق في `docs/parity.md` سلوك المرجع الدقيق لـ `Backspace` على الحرف العربي المشكّل (هل يحذف التشكيل أولًا أم العنقود كاملًا مثل DirectWrite/RichEdit)، ويُطابق العقد السلوك المرجعي الموثّق بدقة عبر `DeleteUnit::CodePointOrCluster` المحدد لكل حالة.
   - **حدود الاستبدال عند مطابقة جزء من عنقود (`Search/Replace` مقابل المؤشر):** يقتصر تقييد حدود العناقيد (Grapheme Clamping) على حركة المؤشر التفاعلية والنقر والتحديد بالأسهم و`Delete`. أما عمليات البحث والاستبدال الصريحة (`SearchMatch` → `EditBatch`) فتعمل على حدود نقاط Unicode الصالحة (`UTF-8 char boundaries`) وتستبدل النطاق المطابَق بالضبط دون توسيعه صمتًا لإزالة تشكيل أو محارف مجاورة لم يطلبها المستخدم (فمثلاً استبدال علامة تشكيل معيّنة أو رمز جزئي ضمن تسلسل ZWJ عند البحث عنه صراحةً يُنفّذ بدقة على ذلك النطاق الصالح)، بينما يظل `EditBatch` رافضًا لأي إزاحة خارج حد UTF-8 صالح.
3. **اتجاه الفقرة مقابل لغة الواجهة:**
   - اتجاه القراءة الأساسي للفقرة (`ParagraphDirection::Auto | Ltr | Rtl`) مستقل تمامًا عن لغة واجهة التطبيق (واجهة إنجليزية يمكنها تحرير فقرة عربية RTL بسلاسة، وواجهة عربية يمكنها تحرير كود LTR بسلاسة).
   - في وضع `Auto`، يُحدد اتجاه الفقرة وفق خوارزمية Unicode BiDi (UAX #9 — أول محرف قوي الاتجاه في الفقرة) ويُمرَّر إلى `IDWriteTextLayout::SetReadingDirection`.
4. **حساب عدد المحارف في شريط الحالة (`StatusBarMetrics`):**
   - يُبقي العقد دالة `count_status_chars(range)` مفصولة بوضوح ومعلّقة بنتيجة جرد `Astra 2` و`Astra 3` في `docs/parity.md` للتطابق الحرفي مع طريقة عدّ Windows Notepad 11 (هل يحتسب نهايات الأسطر أم لا، وهل يعدّ وحدات UTF-16 أم Graphemes).
