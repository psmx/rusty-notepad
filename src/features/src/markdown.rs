use crate::{contracts::*, lines::*};
use regex::{Captures, Regex};
use std::{path::Path, sync::LazyLock};

/// View selection is independent of storage. No link traversal or image fetching.
pub struct FeatureMarkdown {
    pub limit_bytes: u64,
}
impl Default for FeatureMarkdown {
    fn default() -> Self {
        Self {
            limit_bytes: DEFAULT_LIMIT,
        }
    }
}

pub enum MarkdownEdit<'a> {
    Heading(u8),
    List(ListKind),
    Bold,
    Italic,
    Strike,
    Link(&'a str),
    Clear,
}

static INLINE: LazyLock<Result<Regex, regex::Error>> = LazyLock::new(|| {
    Regex::new(
        r"`([^`\r\n]+)`|!?\[([^\]\r\n]*)\]\([^)\r\n]*\)|\*\*([^*\r\n]+)\*\*|~~([^~\r\n]+)~~|\*([^*\r\n]+)\*",
    )
});
fn plain(text: &str) -> String {
    let Ok(re) = &*INLINE else {
        return text.to_owned();
    };
    re.replace_all(text, |caps: &Captures<'_>| {
        caps.iter()
            .skip(1)
            .flatten()
            .next()
            .map_or("", |m| m.as_str())
            .to_owned()
    })
    .into_owned()
}
fn classify(text: &str) -> (&'static str, &str) {
    let hashes = text.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) && text[hashes..].starts_with(' ') {
        return (
            ["", "h1", "h2", "h3", "h4", "h5", "h6"][hashes],
            &text[hashes + 1..],
        );
    }
    for (prefix, kind) in [
        ("- [ ] ", "task"),
        ("- [x] ", "checked"),
        ("- [X] ", "checked"),
        ("- ", "bullet"),
        ("* ", "bullet"),
        ("+ ", "bullet"),
        ("> ", "quote"),
    ] {
        if let Some(t) = text.strip_prefix(prefix) {
            return (kind, t);
        }
    }
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0
        && let Some(rest) = text[digits..].strip_prefix(". ")
    {
        return ("numbered", rest);
    }
    if text.starts_with('|') && text.ends_with('|') {
        return ("table", text);
    }
    if text.starts_with("![") && text.contains("](") {
        return ("image", text);
    }
    ("paragraph", text)
}

fn toggle(text: &str, delim: &str) -> String {
    if let Some(inner) = text.strip_prefix(delim).and_then(|s| s.strip_suffix(delim)) {
        inner.to_string()
    } else {
        format!("{delim}{text}{delim}")
    }
}

fn format_lines(
    text: &str,
    action: &MarkdownEdit<'_>,
    cancel: &CancellationToken,
) -> EditorResult<String> {
    let mut out = String::new();
    let mut line_no = 1;
    let mut rest = text;
    loop {
        poll(cancel)?;
        let end = rest.find(['\r', '\n']).unwrap_or(rest.len());
        let line = &rest[..end];
        let body = line.trim_start_matches([' ', '\t']);
        out.push_str(&line[..line.len() - body.len()]);
        let (kind, content) = classify(body);
        if !body.is_empty() {
            match action {
                MarkdownEdit::Heading(n) if *n <= 6 => {
                    if *n > 0 {
                        out.push_str(&"#".repeat(*n as usize));
                        out.push(' ')
                    }
                    out.push_str(if kind.starts_with('h') { content } else { body });
                }
                MarkdownEdit::List(style) => {
                    let same = matches!(
                        (style, kind),
                        (ListKind::Bullet, "bullet")
                            | (ListKind::Task, "task" | "checked")
                            | (ListKind::Numbered, "numbered")
                    );
                    if !same {
                        match style {
                            ListKind::Bullet => out.push_str("- "),
                            ListKind::Task => out.push_str(if kind == "checked" {
                                "- [x] "
                            } else {
                                "- [ ] "
                            }),
                            ListKind::Numbered => {
                                out.push_str(&format!("{line_no}. "));
                                line_no += 1;
                            }
                        }
                    }
                    out.push_str(
                        if matches!(kind, "bullet" | "numbered" | "task" | "checked") {
                            content
                        } else {
                            body
                        },
                    );
                }
                MarkdownEdit::Clear => out.push_str(&plain(content)),
                _ => return Err(err(ErrorKind::InvalidEditRange)),
            }
        }
        if end == rest.len() {
            break;
        }
        let width = if rest[end..].starts_with("\r\n") {
            2
        } else {
            1
        };
        out.push_str(&rest[end..end + width]);
        rest = &rest[end + width..];
    }
    Ok(out)
}

impl FeatureMarkdown {
    pub fn format_command<S: DocumentSnapshotReader>(
        &self,
        s: &S,
        selection: SelectionSet,
        command: CommandId,
        token: &CancellationToken,
    ) -> EditorResult<EditBatch> {
        let edit = match command {
            CommandId::MarkdownApplyHeading(n) => MarkdownEdit::Heading(n),
            CommandId::MarkdownToggleBold => MarkdownEdit::Bold,
            CommandId::MarkdownToggleItalic => MarkdownEdit::Italic,
            CommandId::MarkdownToggleStrikethrough => MarkdownEdit::Strike,
            CommandId::MarkdownToggleList(kind) => MarkdownEdit::List(kind),
            CommandId::MarkdownClearFormatting => MarkdownEdit::Clear,
            _ => return Err(err(ErrorKind::UnsupportedFeature)),
        };
        self.format_selection(s, selection, edit, token)
    }
    pub fn initial_mode(&self, path: &Path, preferred: MarkdownViewMode) -> MarkdownViewMode {
        if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
        {
            preferred
        } else {
            MarkdownViewMode::Source
        }
    }
    pub fn view<S: DocumentSnapshotReader>(
        &self,
        s: &S,
        mode: MarkdownViewMode,
        cancel: &CancellationToken,
    ) -> EditorResult<Vec<MarkdownPreviewBlock>> {
        poll(cancel)?;
        if s.byte_len() >= self.limit_bytes {
            return Err(err(ErrorKind::UnsupportedFeature));
        }
        let mut blocks = vec![];
        let mut fence: Option<char> = None;
        for n in 0..s.line_count() {
            let source_line = LineIndex(n);
            let line = read(s, source_line, cancel)?;
            let body = line.trim_start();
            let (kind, plain_text) = if mode == MarkdownViewMode::Source {
                ("source", line)
            } else if (body.starts_with("```") || body.starts_with("~~~"))
                && (fence.is_none() || fence == body.chars().next())
            {
                fence = if fence.is_some() {
                    None
                } else {
                    body.chars().next()
                };
                ("fence", String::new())
            } else if fence.is_some() {
                ("code", line)
            } else {
                let (kind, content) = classify(body);
                (kind, plain(content))
            };
            blocks.push(MarkdownPreviewBlock {
                source_line,
                kind: kind.into(),
                plain_text,
            });
        }
        poll(cancel)?;
        Ok(blocks)
    }

    /// Formatting is the only path that produces edits. The caller must apply
    /// the returned transaction explicitly to the exact stamped document.
    pub fn format_selection<S: DocumentSnapshotReader>(
        &self,
        s: &S,
        selection: SelectionSet,
        action: MarkdownEdit<'_>,
        cancel: &CancellationToken,
    ) -> EditorResult<EditBatch> {
        poll(cancel)?;
        let range = selection.primary.ordered_range();
        if range.end.0 > s.byte_len()
            || range.start == range.end
            || range.end.0 - range.start.0 > self.limit_bytes
        {
            return Err(err(ErrorKind::InvalidEditRange));
        }
        let mut text = String::new();
        let read = s.visit_utf8_chunks(range.clone(), &mut |c| {
            if cancel.is_cancelled() {
                return false;
            }
            text.push_str(c);
            true
        });
        poll(cancel)?;
        read?;
        let replacement = match action {
            MarkdownEdit::Bold => toggle(&text, "**"),
            MarkdownEdit::Italic => toggle(&text, "*"),
            MarkdownEdit::Strike => toggle(&text, "~~"),
            MarkdownEdit::Link(target) => {
                if target.is_empty()
                    || target.contains(['\r', '\n', '\0'])
                    || text.contains(['\r', '\n'])
                {
                    return Err(err(ErrorKind::InvalidEditRange));
                }
                format!(
                    "[{}]({})",
                    text.replace(']', "\\]"),
                    target.replace('(', "%28").replace(')', "%29")
                )
            }
            _ => format_lines(&text, &action, cancel)?,
        };
        poll(cancel)?;
        Ok(EditBatch {
            doc_id: s.id(),
            expected_revision: s.revision(),
            edits: vec![TextEdit { range, replacement }],
            undo_policy: UndoGroupingPolicy::AtomicTransaction("markdown.action.format".into()),
            selection_before: selection,
            selection_after: None,
        })
    }
}
impl MarkdownService for FeatureMarkdown {
    fn render_preview<S: DocumentSnapshotReader>(
        &self,
        s: &S,
        cancel: &CancellationToken,
    ) -> EditorResult<Vec<MarkdownPreviewBlock>> {
        self.view(s, MarkdownViewMode::Preview, cancel)
    }
}
