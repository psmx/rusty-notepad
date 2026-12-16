use crate::contracts::*;
use std::ops::Range;
pub(crate) const DEFAULT_LIMIT: u64 = 20 * 1024 * 1024;
pub(crate) fn err(kind: ErrorKind) -> EditorError {
    EditorError::new(kind, None)
}
pub(crate) fn poll(cancel: &CancellationToken) -> EditorResult<()> {
    if cancel.is_cancelled() {
        Err(err(ErrorKind::Cancelled))
    } else {
        Ok(())
    }
}
pub(crate) fn validate<S: DocumentSnapshotReader>(
    s: &S,
    lines: &Range<LineIndex>,
    stamp: JobStamp,
    kind: JobKind,
    token: &CancellationToken,
) -> EditorResult<()> {
    poll(token)?;
    if stamp.doc_id != s.id() {
        return Err(err(ErrorKind::DocumentNotFound(stamp.doc_id)));
    }
    if stamp.revision != s.revision() {
        return Err(err(ErrorKind::StaleRevision {
            expected: stamp.revision,
            actual: s.revision(),
        }));
    }
    if stamp.kind != kind || lines.start > lines.end || lines.end.0 > s.line_count() {
        return Err(err(ErrorKind::InvalidEditRange));
    }
    Ok(())
}
pub(crate) fn read<S: DocumentSnapshotReader>(
    s: &S,
    line: LineIndex,
    cancel: &CancellationToken,
) -> EditorResult<String> {
    poll(cancel)?;
    let range = s
        .line_byte_range(line)
        .ok_or_else(|| err(ErrorKind::InvalidEditRange))?;
    if range.end.0.saturating_sub(range.start.0) > 1024 * 1024 {
        return Err(err(ErrorKind::UnsupportedFeature));
    }
    let mut text = String::new();
    let result = s.visit_utf8_chunks(range, &mut |chunk| {
        if cancel.is_cancelled() {
            return false;
        }
        text.push_str(chunk);
        true
    });
    poll(cancel)?;
    result?;
    Ok(text)
}
