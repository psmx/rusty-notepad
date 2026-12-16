use super::*;
#[derive(Default, Clone)]
pub(super) struct Mode {
    until: Option<(String, TokenKind)>,
    tag: bool,
}
fn quoted(text: &str, q: char) -> usize {
    let mut escaped = false;
    for (i, c) in text.char_indices().skip(1) {
        if !escaped && c == q {
            return i + c.len_utf8();
        }
        escaped = !escaped && c == '\\';
    }
    text.len()
}

pub(super) fn lex(
    g: &Grammar,
    text: &str,
    mode: &mut Mode,
    cancel: &CancellationToken,
) -> EditorResult<Vec<HighlightSpan>> {
    use TokenKind::*;
    let id = g.id.as_str();
    let markup = matches!(id, "html" | "xml");
    let mut spans = vec![];
    let mut col = 0u32;
    let mut i = 0;
    let mut next_poll = 0;
    while i < text.len() {
        if i >= next_poll {
            poll(cancel)?;
            next_poll = i + 4096;
        }
        let tail = &text[i..];
        let Some(c) = tail.chars().next() else { break };
        let mut kind = Plain;
        let mut len = c.len_utf8();
        let mut begin = None;
        if let Some((end, style)) = &mode.until {
            kind = *style;
            if let Some(at) = tail.find(end.as_str()) {
                len = at + end.len();
                mode.until = None;
            } else {
                len = tail.len()
            }
        } else if c.is_whitespace() {
            len = tail.len() - tail.trim_start().len();
        } else if let Some([left, right]) = &g.block
            && tail.starts_with(left)
        {
            begin = Some((left.len(), right.as_str(), Comment));
        } else if g.comment.as_ref().is_some_and(|s| tail.starts_with(s)) {
            kind = Comment;
            len = tail.len();
        } else if id == "python" && (tail.starts_with("\"\"\"") || tail.starts_with("'''")) {
            begin = Some((3, &tail[..3], String));
        } else if id == "markdown" && tail.starts_with("```") {
            begin = Some((3, "```", CodeInline))
        } else if id == "markdown" && c == '#' && text[..i].trim().is_empty() {
            kind = Heading;
            len = tail.len();
        } else if markup && c == '<' {
            mode.tag = true;
            kind = Tag;
            len = tail
                .find(|x: char| x.is_whitespace() || x == '>')
                .unwrap_or(tail.len());
        } else if markup && c == '>' {
            mode.tag = false;
            kind = Tag;
        } else if markup && !mode.tag {
            len = tail.find('<').unwrap_or(tail.len());
        } else if matches!(c, '\'' | '"' | '`') {
            kind = if id == "markdown" { CodeInline } else { String };
            len = quoted(tail, c);
            if id == "json" && tail[len..].trim_start().starts_with(':') {
                kind = Attribute;
            }
        } else if id == "markdown" && matches!(c, '*' | '[') {
            let (n, end, k) = if c == '[' {
                (1, "]", Link)
            } else if tail.starts_with("**") {
                (2, "**", Strong)
            } else {
                (1, "*", Emphasis)
            };
            if let Some(at) = tail[n..].find(end) {
                len = n + at + end.len();
                kind = k;
            }
        } else if c.is_ascii_digit() {
            len = tail
                .find(|x: char| !(x.is_ascii_alphanumeric() || matches!(x, '_' | '.')))
                .unwrap_or(tail.len());
            kind = Number;
        } else if c.is_alphabetic()
            || matches!(c, '_' | '$')
            || id == "css" && matches!(c, '#' | '.')
        {
            len += tail[len..]
                .find(|x: char| {
                    !(x.is_alphanumeric()
                        || x == '_'
                        || x == '-' && matches!(id, "css" | "powershell" | "yaml"))
                })
                .unwrap_or(tail.len() - len);
            let word = &tail[..len];
            let rest = tail[len..].trim_start();
            kind = if c == '$' {
                Variable
            } else if mode.tag || matches!(id, "yaml" | "css") && rest.starts_with(':') {
                Attribute
            } else if g.keywords.contains(word)
                || g.insensitive && g.keywords.contains(&word.to_ascii_lowercase())
            {
                Keyword
            } else if rest.starts_with('(') {
                Function
            } else if c.is_uppercase() {
                Type
            } else {
                Plain
            };
        } else if "(){}[]".contains(c) {
            kind = Punctuation
        } else if "+-=!*/|&;:,.<>?%".contains(c) {
            kind = Operator
        }
        if let Some((from, end, k)) = begin {
            kind = k;
            if let Some(at) = tail[from..].find(end) {
                len = from + at + end.len()
            } else {
                mode.until = Some((end.to_owned(), k));
                len = tail.len();
            }
        }
        let width = tail[..len].encode_utf16().count() as u32;
        if kind != Plain {
            spans.push(HighlightSpan {
                utf16_start: col,
                utf16_len: width,
                kind,
            });
        }
        i += len;
        col += width;
    }
    poll(cancel)?;
    Ok(spans)
}
