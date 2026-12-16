# عقد التشخيص والإلغاء وتجاهل النتائج القديمة والأخطاء — `contracts/diagnostics_and_async.md`

- **المسؤول عن العقد:** Neon
- **المرجع:** `TASKS.md` (`N-01`, `A1-03`, `A1-07`, `A3-04`, `A3-09`, `N-05`)

---

## 1. الإلغاء التعاوني (`CancellationToken`)

كل عملية غير فورية (فتح ملف، حفظ ملف، فهرسة أسطر، بحث، استبدال، Regex، تلوين صياغة، تدقيق إملائي، تحليل Markdown، طباعة) يجب أن تقبل `CancellationToken`:

```text
struct CancellationSource { /* ينتج CancellationToken قابلًا للاستنساخ */ }
struct CancellationToken {
    fn is_cancelled(&self) -> bool; // ذري lock-free (Ordering::Relaxed/Acquire)
}
```

### قواعد الإلغاء
- يجب فحص `token.is_cancelled()` دوريًا كل عدد محدود من التكرارات/البايتات (مثلاً كل `64 KB` أو `1024` سطر أو `2 ms`)، والخروج بنظافة بخطأ `EditorError::Cancelled` دون تسريب موارد أو ترك ملفات مؤقتة يتيمة.
- عند إغلاق تبويب أو تعديل المستند أو بدء عملية بحث جديدة، تُلغى فورًا المهام الخلفية المرتبطة بالطلب السابق.

---

## 2. قاعدة تجاهل النتائج القديمة (Stale-Result Rejection Protocol)

لمنع أي تلف بيانات أو قفزات بصرية أو تعديلات شبحية عند التزامن (`A1-07`, `N-05`):

```text
struct JobStamp {
    doc_id: DocumentId,
    revision: Revision,
    job_seq: u64,               // رقم متزايد لكل مهمة من نفس النوع على نفس المستند
}

struct JobResult<T> {
    stamp: JobStamp,
    payload: T,
}
```

### القواعد الصارمة عند استلام أي نتيجة خلفية
1. **نتائج تنتج تعديلًا (`EditBatch`) — مثل Replace / Replace All / Autocorrect / Format:**
   - يجب أن تحمل `expected_revision == stamp.revision`.
   - إذا تغيّرت مراجعة المستند (`current_revision != stamp.revision`) أو أُغلق المستند، **تُرفض النتيجة قطعيًا** (`EditorError::StaleRevision`) ويُبلَّغ المستخدم بلطف عند الحاجة دون تطبيق أي تعديل جزئي!
2. **نتائج قراءة/عرض فقط — مثل نتائج البحث، تلوين الصياغة، خطوط التدقيق الإملائي، معاينة Markdown:**
   - يُحتفظ بعدّاد `latest_dispatched_job_seq` لكل `(DocumentId, JobKind)`.
   - إذا أُغلق المستند (`doc_id` غير موجود) أو كانت `stamp.job_seq < latest_dispatched_job_seq` (حتى لو لم تصل نتيجة الطلب الأحدث بعد!) -> **تُرفض النتيجة فورًا وتُتجاهل**.
   - إذا كانت `stamp.revision != current_revision`:
     - نتائج البحث/الانتقال للنتيجة: **لا يُسمح** باستخدام إزاحات المراجعة القديمة لتحديد أو استبدال نص في مراجعة أحدث دون إعادة تحقق أو إعادة بحث!
     - تلوين الصياغة/التدقيق: يُتجاهل أو يُسقَط فقط إن طُبّق تحويل إزاحات دقيق ومثبت، والافتراضي الآمن في المرحلة 1–2 هو **التجاهل وإعادة الجدولة للأسطر المرئية للمراجعة الأحدث** حتى يستحيل خروج نطاق خارج حدود السطر (`Out-of-Bounds`).

---

## 3. نموذج الأخطاء الموحد (`EditorError`)

يُمنع استخدام `unwrap()` / `expect()` / `panic!` على مدخلات المستخدم أو عمليات القرص أو الترميز أو الشبكة أو Regex. جميع الأخطاء تُصنَّف عبر `EditorError`:

```text
enum ErrorKind {
    Cancelled,
    StaleRevision { expected: Revision, actual: Revision },
    DocumentNotFound(DocumentId),
    InvalidEditRange,
    FileNotFound,
    AccessDenied,
    ReadOnlyFile,
    ExternalConflict,           // تغيّر الملف على القرص منذ الفتح/الحفظ
    ExternalDeleted,            // حُذف الملف من القرص
    DiskFull,
    PathTooLong,
    IoFailure,
    EncodingAmbiguous,
    LossyEncodingBlocked,
    RegexSyntaxError,
    RegexTimeout,               // تجاوز الحد الزمني للتعبير المنتظم (A3-04)
    PrinterUnavailable,         // يشمل حالة توقف خدمة Spooler
    SpellCheckerUnavailable,    // لغة تتطلب حزمة نظام إضافية
    NetworkDisabledOrOffline,   // للخدمات الاختيارية فقط (A3-07)
    UnsupportedFeature,
    InternalInvariant,
}

struct EditorError {
    kind: ErrorKind,
    i18n_key: &'static str,     // مفتاح رسالة مترجمة للمستخدم
    os_error: Option<u32>,      // كود Win32 / HRESULT إن وجد
    detail: Option<String>,     // تفصيل تقني لسجل التشخيص (لا يُستبدل به النص المترجم)
    recoverable: bool,
}
```

---

## 4. التشخيص ومجسات قياس الأداء (`Diagnostics` & `PerfMarkers`)

لتسهيل بروتوكول الأداء (`TASKS.md`) والتحقق الآلي (`N-02`, `N-05`, `N-07`) دون تأثير على سرعة نسخة الإصدار:

1. **سجل دائري بالذاكرة (`DiagnosticRingBuffer`):** يحتفظ بآخر `1000` حدث خطأ/تحذير/تعارض/تجاهل نتيجة قديمة، ويمكن تصديره عبر `DiagnosticsExportSnapshot` دون تسريب محتوى مستندات المستخدم (يُسجّل المعرّفات والمراجعات والأحجام والأكواد فقط — **لا يُسجّل نص المستند أبدًا في السجلات!**).
2. **مجسات الأداء الاختيارية (`--perf-log <path>` أو متغير البيئة `NEON_PERF_LOG`):**
   - غير نشطة افتراضيًا (كلفة `0` تقريبًا عند التعطيل).
   - عند التفعيل، تكتب سطور JSONL بطوابع `QueryPerformanceCounter` (ميكروثانية) للمحطات القياسية:
     - `process_start`
     - `window_created`
     - `first_frame_painted`
     - `input_ready` (قبول أول ضغطة مفتاح)
     - `file_open_start` -> `file_visible` (ظهور النص وقبول التفاعل) -> `file_fully_indexed` (اكتمال الفهرسة)
     - `keystroke_to_paint_us` (لكل ضغطة من `WM_CHAR`/`WM_KEYDOWN` حتى `EndDraw`/`Present`)
     - `search_start` -> `search_complete { match_count, revision }`
     - `save_start` -> `save_complete { bytes_written, atomic_replace }`
     - `memory_sample { private_working_set_bytes, commit_bytes }`
