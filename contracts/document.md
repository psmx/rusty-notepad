# عقد المستند والعمليات على الملفات — `contracts/document.md`

- **المسؤول عن العقد:** Neon
- **المنفّذ الرئيسي:** Astra 1 (`src/core`)
- **المستهلكون:** Astra 2 (`src/ui`)، Astra 3 (`src/features`)، Neon (`integration`)

---

## 1. الهوية والمراجعة (Identity & Revision)

- **`DocumentId(u64)`:** معرّف فريد متزايد رتيبًا داخل الجلسة لكل مستند يُنشأ أو يُفتح (يبدأ من `1`؛ القيمة `0` محجوزة لـ «لا يوجد مستند»؛ لا يُعاد استخدام المعرّف أبدًا بعد إغلاق التبويب لمنع تطبيق نتائج قديمة على تبويب جديد).
- **`Revision(u64)`:** رقم مراجعة يبدأ من `0` عند إنشاء/فتح المستند، ويزداد بمقدار `+1` صارمًا عند كل تعديل نصي معتمد، بما في ذلك:
  - الإدراج أو الحذف أو الاستبدال المفرد أو المجمّع.
  - التراجع (`Undo`) والإعادة (`Redo`) — **حتى التراجع ينتج رقم مراجعة أعلى `rev + 1`** حتى لا تظن أي مهمة خلفية أن الحالة مطابقة للقطة سابقة تم تعديلها ثم التراجع عنها!
  - إعادة تحميل الملف من القرص أو تغيير الترميز مع إعادة الفك.
- **`ContentStateId(u64)` (هوية الحالة المحفوظة مستقلة عن المراجعة):** ينشئ كل تحرير جديد قيمة `ContentStateId` جديدة، بينما يعيد `Undo` / `Redo` القيمة المرتبطة بعقدة التراجع المستهدفة (مع استمرار تزايد `Revision` بمقدار `+1` صارمًا لمنع النتائج الخلفية القديمة). يُحسب `is_dirty = (current_content_state != saved_content_state)`، وعند اكتمال حفظ غير متزامن للقطة `snapshot(rev_k, state_k)` بينما حرّر المستخدم المستند إلى `rev_m, state_m`، يُحدَّث `saved_content_state = Some(state_k)` فيبقى `is_dirty = true` حتى يتراجع المستخدم إلى `state_k` أو يحفظ مجددًا.

---

## 2. البيانات الوصفية للمستند (`DocumentMetadata`)

```text
struct DocumentMetadata {
    id: DocumentId,
    revision: Revision,
    path: Option<PathBuf>,              // مسار كامل؛ None لمستند جديد غير محفوظ
    display_name: String,               // اسم الملف أو "Untitled" المترجم
    encoding: TextEncoding,             // Utf8 | Utf8Bom | Utf16Le | Utf16Be | CodePage(u32)
    encoding_confidence: EncodingConfidence, // ExactBom | ValidUtf8 | Detected | Ambiguous | ManualOverride
    line_ending: LineEndingMode,        // Crlf | Lf | Cr | Mixed { dominant: LineEndingKind }
    has_trailing_newline: bool,         // حفظ حالة السطر الأخير دون تغيير قسري
    is_dirty: bool,
    is_read_only: bool,                 // سمة نظام الملفات أو وضع قراءة فقط يدوي
    external_state: ExternalFileState,  // Clean | ModifiedExternally | DeletedExternally | Inaccessible
    byte_len: u64,
    line_count: u32,                    // دائمًا >= 1 (الملف الفارغ سطر واحد فارغ)
    doc_mode: DocumentMode,             // PlainText | Markdown | Code(LanguageId)
    paragraph_dir: ParagraphDirection,  // Auto | Ltr | Rtl (مستقل عن لغة الواجهة)
    large_file_guard: LargeFileStatus,  // Inactive | Active { suspended_features: Vec<SuspendedFeature> }
}
```

### قواعد الترميز ونهايات الأسطر (`A1-04`)
1. **حفظ مطابق بالبايتات (Byte-Exact Roundtrip):** فتح أي ملف ثم حفظه دون أي تعديل يجب أن ينتج ملفًا مطابقًا بايتًا لبايت للأصل (نفس BOM، نفس الترميز، نفس نهايات الأسطر حتى لو كانت مختلطة، نفس حالة السطر الأخير، وحتى البايتات غير الصالحة في الترميز الأصلي).
2. **كشف الالتباس والمعاينة:** عند فتح ملف بترميز ملتبس (مثل ملف بدون BOM ليس UTF-8 صالحًا)، يُبلّغ المحرك بـ `EncodingConfidence::Ambiguous` ويوفّر معاينة وإمكانية اختيار يدوي وإعادة فتح (`ReloadWithEncoding`).
3. **حماية من فقدان المحارف:** قبل أي حفظ بترميز لا يمثّل جميع المحارف الموجودة (مثل حفظ نص عربي بترميز Windows-1252)، يُعيد المحرك `LossyEncodingReport { unrepresentable_count, first_samples, target_encoding }`؛ لا يُسمح بالحفظ الصامت الفاقد للبيانات إلا بتأكيد صريح من المستخدم (`allow_lossy: true`).

---

## 3. اللقطات غير القابلة للتعديل (`DocumentSnapshot`)

- يجب أن يوفر `src/core` عملية رخيصة `snapshot(&self) -> DocumentSnapshot` (بزمن `O(1)` عبر مشاركة هيكل بيانات غير قابل للتعديل / Copy-on-Write / Arc).
- كل `DocumentSnapshot` مقفول على `(DocumentId, Revision)` ثابتين، وهو `Send + Sync`.
- **جميع عمليات القراءة الخلفية والمتزامنة** (رسم الواجهة، البحث، Regex، تلوين الصياغة، التدقيق الإملائي، معاينة Markdown، الطباعة) تقرأ من `DocumentSnapshot` فقط دون حجز قفل كتابة على المستند الحي أثناء الكتابة!

### واجهة القراءة القياسية (`TextReader` على `DocumentSnapshot`)
- `id() -> DocumentId`
- `revision() -> Revision`
- `byte_len() -> u64`
- `line_count() -> u32`
- `line_byte_range(line: LineIndex) -> Option<Range<ByteOffset>>` (دون نهاية السطر، ودالة مرافقة شاملة نهاية السطر)
- `line_ending_at(line: LineIndex) -> LineEndingKind`
- `read_bytes(range: Range<ByteOffset>, out: &mut Vec<u8>)` (قراءة متدفقة دون نسخ كامل المستند)
- `read_chunks(range: Range<ByteOffset>) -> ChunkIterator` (لتغذية البحث والطباعة والحفظ بكفاءة ذاكرة ثابتة)
- دوال تحويل الإزاحات وشرائح العرض المعرّفة في `contracts/offsets_and_text.md`.

---

## 4. التحرير المجمّع والتراجع والإعادة (`EditBatch` & `Undo`)

```text
struct TextEdit {
    range: Range<ByteOffset>,   // [start, end) على محاذاة UTF-8 وداخل حدود النص
    replacement: String,
}

struct EditBatch {
    doc_id: DocumentId,
    expected_revision: Revision,        // حارس التزامن المتفائل الإلزامي
    edits: Vec<TextEdit>,               // مرتبة وغير متداخلة (أو يرفضها المحرك بـ InvalidEditRange)
    undo_policy: UndoGroupingPolicy,    // MergeTyping | NewGroup | AtomicTransaction(String)
    selection_before: SelectionSet,
    selection_after: Option<SelectionSet>,
}
```

### ضمانات إلزامية (`A1-01`, `A1-07`)
1. **رفض التعديلات القديمة:** إذا كان `batch.expected_revision != doc.current_revision()`، يرفض المحرك العملية فورًا بخطأ `EditorError::StaleRevision` دون أي أثر جانبي.
2. **الذرّية في الاستبدال والتنسيق:** أي عملية استبدال شامل (Replace All) أو تنسيق Markdown أو إزاحة أسطر تُمرَّر كـ `EditBatch` واحد بـ `UndoGroupingPolicy::AtomicTransaction` بحيث يعكسها `Undo` واحد بالكامل وتعيدها `Redo` واحدة بالكامل.
3. **تاريخ تراجع محدود الذاكرة:** يحدد `src/core` سقفًا للذاكرة القابلة للتكوين لسجل التراجع (مع الاحتفاظ بحد أدنى من الخطوات الأخيرة) وتقليص أقدم الخطوات بأمان دون فقدان سلامة الحالة الحالية.
4. **دعم سلوك `.LOG`:** عند فتح ملف يبدأ بالضبط بالسطر الأول `.LOG` (مع أو بدون BOM، وفق سلوك Notepad المرجعي)، يوفّر المحرك أمرًا صريحًا لإدراج طابع الوقت والتاريخ في نهاية الملف ضمن معاملة قابلة للتراجع.

---

## 5. الفتح والحفظ الآمنان غير الحاجبين (`A1-03`, `A1-05`)

- **الفتح غير المتزامن (`open_document_async`):**
  - يعمل خارج خيط الواجهة، يقبل `CancellationToken` ويبث `ProgressEvent { phase, bytes_done, total_bytes }`.
  - يبث حدث `FirstViewportReady` فور قراءة وفهرسة الشريحة الأولى المرئية ليظهر النص ويقبل التفاعل مبكرًا على ملفات 100 MB / 1 GB، بينما يكتمل فهرس الأسطر تدريجيًا في الخلفية مع تسجيل الزمنين منفصلين (`file_visible` و`file_fully_indexed`).
  - يعالج: الملفات الفارغة، الأسطر الطويلة جدًا، ملفات الشبكة (UNC)، ملفات القراءة فقط، والمسارات العربية والمسافات والمسارات الطويلة (`\\?\`).
- **الحفظ الآمن (`save_document_async`):**
  - يتحقق من تعارض التعديل الخارجي (`mtime` / حجم / بصمة مقارنة بآخر فتح أو حفظ) قبل الكتابة، ويرجع `EditorError::ExternalConflict` إذا تغيّر الملف خارجيًا ما لم يؤكد المستخدم التجاوز (`force_overwrite: true`).
  - يكتب إلى ملف مؤقت في نفس المجلد (إن سمحت الصلاحيات ونظام الملفات)، يُجري `FlushFileBuffers`، ثم يستبدل الهدف ذريًا (`ReplaceFileW` أو `MoveFileExW` مع الاحتفاظ بالأصل عند أي فشل في القرص أو الصلاحيات أو انقطاع العملية).
  - **حد الإلغاء النهائي عند الحفظ (Commit Point):** يُقبل `CancellationToken` أثناء الكتابة للملف المؤقت وحتى لحظة ما قبل استدعاء الاستبدال الذري (`ReplaceFileW`/`MoveFileExW`)، ويُحذف الملف المؤقت عند الإلغاء. بمجرد بدء استدعاء الاستبدال الذري على مستوى النظام، لا يُلغى الحفظ بل يكتمل ويُبلّغ بالنتيجة النهائية (نجاح أو خطأ نظام) لتفادي أي حالة ملتبسة على القرص.
  - عند تعذر إنشاء ملف مؤقت في نفس المجلد (مثل قيود مجلد شبكة أو صلاحيات خاصة)، يبلغ بالسياسة الموثقة ويتحقق من سلامة الأصل قبل أي كتابة احتياطية ولا يدمّر الأصل بصمت.

---

## 6. استعادة الجلسة والخصوصية (`A1-06`)

- يخزّن `src/core` حالة الجلسة داخل مجلد ملف التعريف المعتمد (`profile_dir/session/`) بصورة متدرجة وآمنة (Atomic write):
  - قائمة النوافذ والتبويبات المفتوحة، المسارات، النسخ المسوّدة للتبويبات غير المحفوظة أو المعدلة، موضع المؤشر، التحديد، موضع التمرير، الترميز، ووضع المستند.
- **احترام تفضيل المستخدم:**
  - إذا عطّل المستخدم استعادة الجلسة في الإعدادات (`startup_behavior = NewWindow`)، لا تُكتب مسودات استعادة دائمة عند الإغلاق العادي.
  - يوفّر العقد أمرًا صريحًا `SessionStore::wipe_all_local_snapshots()` لمسح جميع النسخ المحلية فورًا وإرجاع تأكيد التحقق.
