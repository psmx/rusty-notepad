# عقد الميزات واللغات وأدوات المبرمجين — `contracts/features.md`

- **المسؤول عن العقد:** Neon
- **المنفّذ الرئيسي:** Astra 3 (`src/features`)
- **المستهلكون:** Astra 2 (`src/ui`)، Astra 1 (`src/core` — عبر `EditBatch` و`DocumentSnapshot` فقط)

---

## 1. البحث والاستبدال (`SearchEngine` — `A3-01`, `A3-04`)

```text
struct SearchQuery {
    pattern: String,
    mode: SearchMode,           // PlainText | Regex { timeout_ms: u32 }
    case_sensitive: bool,
    whole_word: bool,
    wrap_around: bool,
    direction: SearchDirection, // Forward | Backward
}

struct SearchMatch {
    doc_id: DocumentId,
    revision: Revision,
    byte_range: Range<ByteOffset>,
    line_pos: LineUtf16Pos,     // للعرض والقفز المباشر في الواجهة
    utf16_len: u32,
}
```

### ضمانات إلزامية
1. يعمل البحث على `DocumentSnapshot` متدفقًا بـ `CancellationToken` دون نسخ المستند كاملًا.
2. **التعبيرات المنتظمة (`Regex`):** تستخدم محركًا خطي الزمن (مناعة ضد ReDoS) مع فحص `timeout_ms` و`CancellationToken`؛ عند انتهاء المهلة يُرجع `EditorError::RegexTimeout`.
3. **المطابقات الفارغة (مثل `^` أو `a*`):** يتقدم المؤشر تلقائيًا بحد محرف UTF-8/Grapheme واحد بعد كل مطابقة فارغة لتجنب الحلقات اللانهائية!
4. **المطابقات المتداخلة:** السياسة الموحدة هي المطابقات غير المتداخلة اليسارية-الأولى (Leftmost non-overlapping) المتوافقة مع معيار المحررات وNotepad، وتُختبر صراحةً في `tests/features`.
5. **الاستبدال الشامل (`Replace All`) ومطابقة جزء من عنقود:**
   - يجمع كافة التعديلات على نفس `revision` في `EditBatch` واحد بـ `UndoGroupingPolicy::AtomicTransaction` و`expected_revision = snapshot.revision()`؛ فإذا تغيّر المستند أثناء الحساب يُرفض التعديل بالكامل (`StaleRevision`).
   - يعمل البحث والاستبدال على حدود نقاط Unicode (`UTF-8 scalar boundaries`) دون توسيع النطاق قسريًا إلى كامل عنقود Grapheme عند الاستبدال، حتى يمكن البحث عن علامة تشكيل أو جزء محدد واستبداله بدقة دون إتلاف المحارف المجاورة، مع الحفاظ التام على سلامة ترميز UTF-8 وإعادة فهرسة نهايات الأسطر إذا مسّ الاستبدال `\r` أو `\n`.

---

## 2. وضع البرمجة وتلوين الصياغة (`SyntaxService` — `A3-08`, `A3-09`)

### اللغات المبدئية الإلزامية (17 لغة + حزم قابلة للتوسعة)
`json`, `html`, `css`, `javascript`, `typescript`, `python`, `c`, `cpp`, `csharp`, `rust`, `java`, `sql`, `powershell`, `bash`, `xml`, `yaml`, `markdown` (بالإضافة إلى `plaintext`).

### العقد بين `features` و`ui`
```text
enum TokenKind {
    Plain, Keyword, Type, Function, String, Number, Comment,
    Operator, Punctuation, Attribute, Tag, Variable, Constant,
    Heading, Emphasis, Strong, CodeInline, Link, Invalid,
}

struct HighlightSpan {
    utf16_start: u32,           // بالنسبة لبداية السطر
    utf16_len: u32,
    kind: TokenKind,            // تُترجم الألوان في src/ui حسب السمة (فاتح/داكن/تباين عالٍ)
}

struct LineHighlights {
    stamp: JobStamp,
    line: LineIndex,
    spans: Vec<HighlightSpan>,
}
```

### قواعد الأداء والتوسعة
- **التحميل الكسول (Lazy Load):** لا تُحمّل أي قاعدة لغة قبل فتح ملف بوضع البرمجة أو اختيار لغة يدويًا.
- **التحليل التدريجي بأولوية نافذة العرض:** تُحلَّل الأسطر المرئية أولًا، وتُحفظ حالة المحلل المعجمي (Lexer State) عند حدود الكتل (مثل كل 64 سطرًا) لتحديث فوري عند التحرير.
- **حزم اللغات القابلة للتوسعة:** تُحمَّل تعريفات اللغات من ملفات JSON موثقة المخطط (`locales/grammars/` أو `src/features/grammars/` وجرد مستقل في `docs/programming_languages.md`) مع كشف تلقائي حسب الامتداد والـ Shebang (`#!`) وتجاوز يدوي فوري.
- **الملفات الضخمة:** عند تفعيل `LargeFileStatus::Active`، يُعلّق التلوين تلقائيًا ويعود المستند للنص الصريح مع إعلام المستخدم.

---

## 3. التدقيق الإملائي والتصحيح التلقائي (`ProofingService` — `A3-05`)

```text
struct SpellDiagnostic {
    stamp: JobStamp,
    line: LineIndex,
    utf16_start: u32,
    utf16_len: u32,
    word: String,
}
```

- يستخدم واجهة Windows الأصلية `ISpellCheckerFactory` / `ISpellChecker` عبر محوّل معزول (محمّل عند الحاجة فقط) + قاموس شخصي في `profile_dir/user_dictionary.txt`.
- يدعم الإيقاف العام ولكل مستند والاستثناءات حسب الامتداد.
- عند عدم توفر حزمة لغة التدقيق على Windows، يُعيد حالة `LanguagePackMissing(bcp47_tag)` بوضوح دون انهيار، ويُوثّق ذلك في `locales/manifest.json` و`docs/parity.md`.

---

## 4. تنسيق Markdown والمعاينة (`MarkdownService` — `A3-06`)

- أوضاع العرض المدعومة: `MarkdownViewMode::Source | Formatted | Preview`.
- **قاعدة حفظ النص الأصلي:** تبديل العرض بين `Source` و`Formatted` و`Preview` لا يُجري أي تعديل صامت على بايتات المستند! عمليات التنسيق (عناوين، قوائم، روابط، خط عريض/مائل، إزالة التنسيق) تُنتج `EditBatch` صريحًا قابلًا للتراجع.
- **منع التحويل التلقائي لـ `.txt`:** ملفات `.txt` تُفتح دائمًا بوضع النص الصريح ولا تُحوَّل تلقائيًا إلى Markdown أبدًا.

---

## 5. أدوات الكتابة الذكية والخدمات الاختيارية (`AiProvider` — `A3-07`)

- واجهة مجردة اختيارية غير مفعلة افتراضيًا (`privacy.external_ai_services_enabled == false`).
- أي تنفيذ لاحق يشترط: (1) مزودًا مصرحًا به، (2) موافقة صريحة مسجلة من المستخدم قبل إرسال أي نص خارج الجهاز، (3) دعم `CancellationToken` والتعامل النظيف مع غياب الاتصال (`ErrorKind::NetworkDisabledOrOffline`).
- أي ميزة ذكية في Windows Notepad المرجعي (`Cowriter` / `Rewrite` / `Summarize`) لا يتوفر لها مزود مصرح به تُسجَّل بصدق في `docs/parity.md` كفجوة مفتوحة/محجوبة ولا تُزيَّف.
