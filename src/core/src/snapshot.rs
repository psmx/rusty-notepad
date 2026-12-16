use crate::{contracts::*, invalid, rope::Rope};
use std::ops::Range;
use unicode_segmentation::{GraphemeCursor, GraphemeIncomplete};

/// Immutable, cheap to clone and independent of the lifetime of the live tab.
#[derive(Debug, Clone)]
pub struct CoreSnapshot {
    pub(crate) id: DocumentId,
    pub(crate) revision: Revision,
    pub(crate) state: ContentStateId,
    pub(crate) root: Rope,
}
impl CoreSnapshot {
    pub(crate) fn safe_selection(&self, mut set: SelectionSet) -> SelectionSet {
        let p = &mut set.primary;
        let (anchor, active) = match p.anchor.cmp(&p.active) {
            std::cmp::Ordering::Less => (MoveBias::Backward, MoveBias::Forward),
            std::cmp::Ordering::Greater => (MoveBias::Forward, MoveBias::Backward),
            std::cmp::Ordering::Equal => (MoveBias::Forward, MoveBias::Forward),
        };
        p.anchor = self.clamp_to_valid_caret(p.anchor, anchor);
        p.active = self.clamp_to_valid_caret(p.active, active);
        set
    }
    pub(crate) fn range(&self, r: Range<ByteOffset>) -> EditorResult<Range<usize>> {
        let a = r.start.0 as usize;
        let b = r.end.0 as usize;
        if a > b || !self.root.boundary(a) || !self.root.boundary(b) {
            return Err(invalid());
        }
        Ok(a..b)
    }
    fn bounds(&self, line: LineIndex) -> Option<(usize, usize, LineEndingKind)> {
        let i = line.0 as usize;
        let start = self.root.line_start(i)?;
        let Some(end) = self.root.line_start(i + 1) else {
            return Some((start, self.root.len(), LineEndingKind::None));
        };
        let kind = match self.root.byte(end - 1) {
            Some(b'\r') => LineEndingKind::Cr,
            _ if end >= 2 && self.root.byte(end - 2) == Some(b'\r') => LineEndingKind::Crlf,
            _ => LineEndingKind::Lf,
        };
        Some((start, end - kind.as_bytes().len(), kind))
    }
    // Retrieve earlier pieces only when Unicode segmentation needs more context.
    fn caret(&self, p: usize) -> bool {
        if p == 0 || p == self.root.len() {
            return true;
        }
        let Some((base, chunk)) = self.root.leaf(p) else {
            return false;
        };
        let mut cursor = GraphemeCursor::new(p, self.root.len(), true);
        loop {
            match cursor.is_boundary(chunk, base) {
                Ok(ok) => return ok,
                Err(GraphemeIncomplete::PreContext(end)) if end > 0 => {
                    let Some((start, s)) = self.root.leaf(end - 1) else {
                        return false;
                    };
                    cursor.provide_context(&s[..end - start], start);
                }
                _ => return false,
            }
        }
    }
    pub(crate) fn snap(&self, p: usize, bias: MoveBias) -> usize {
        let mut i = p.min(self.root.len());
        while !self.root.boundary(i) || !self.caret(i) {
            match bias {
                MoveBias::Forward => i += 1,
                MoveBias::Backward => i -= 1,
            }
        }
        i
    }
}
impl DocumentSnapshotReader for CoreSnapshot {
    fn id(&self) -> DocumentId {
        self.id
    }
    fn revision(&self) -> Revision {
        self.revision
    }
    fn content_state(&self) -> ContentStateId {
        self.state
    }
    fn byte_len(&self) -> u64 {
        self.root.len() as u64
    }
    fn line_count(&self) -> u32 {
        (self.root.stats().breaks() + 1) as u32
    }
    fn line_byte_range(&self, line: LineIndex) -> Option<Range<ByteOffset>> {
        let (a, b, _) = self.bounds(line)?;
        Some(ByteOffset(a as u64)..ByteOffset(b as u64))
    }
    fn line_ending_at(&self, line: LineIndex) -> Option<LineEndingKind> {
        Some(self.bounds(line)?.2)
    }
    fn read_bytes(&self, r: Range<ByteOffset>, out: &mut Vec<u8>) -> EditorResult<()> {
        self.visit_utf8_chunks(r, &mut |s| {
            out.extend_from_slice(s.as_bytes());
            true
        })
    }
    fn visit_utf8_chunks(
        &self,
        r: Range<ByteOffset>,
        f: &mut dyn FnMut(&str) -> bool,
    ) -> EditorResult<()> {
        self.root.visit(self.range(r)?, f);
        Ok(())
    }
    fn byte_to_line_utf16(&self, b: ByteOffset) -> Option<LineUtf16Pos> {
        let p = b.0 as usize;
        if !self.root.boundary(p)
            || (p > 0 && self.root.byte(p - 1) == Some(b'\r') && self.root.byte(p) == Some(b'\n'))
        {
            return None;
        }
        let prefix = self.root.prefix(p);
        let a = self.root.line_start(prefix.breaks())?;
        Some(LineUtf16Pos {
            line: LineIndex(prefix.breaks().try_into().ok()?),
            col: LineUtf16Col((prefix.units - self.root.prefix(a).units).try_into().ok()?),
        })
    }
    fn line_utf16_to_byte_biased(&self, p: LineUtf16Pos, bias: MoveBias) -> Option<ByteOffset> {
        let (a, z, _) = self.bounds(p.line)?;
        let i = self
            .root
            .resolve(self.root.prefix(a).units + p.col.0 as usize, bias)?;
        (i <= z).then_some(ByteOffset(i as u64))
    }
    fn byte_to_utf16_doc_offset(&self, b: ByteOffset) -> Option<Utf16Offset> {
        let i = b.0 as usize;
        self.root
            .boundary(i)
            .then(|| Utf16Offset(self.root.prefix(i).units as u64))
    }
    fn utf16_doc_offset_to_byte(&self, u: Utf16Offset) -> Option<ByteOffset> {
        Some(ByteOffset(
            self.root.resolve(u.0 as usize, MoveBias::Backward)? as u64,
        ))
    }
    fn clamp_to_valid_caret(&self, b: ByteOffset, bias: MoveBias) -> ByteOffset {
        ByteOffset(self.snap(b.0 as usize, bias) as u64)
    }
    fn line_viewport_slice(
        &self,
        line: LineIndex,
        approx_utf16_start: u32,
        max_bytes: usize,
    ) -> Option<LineViewportSlice> {
        if max_bytes == 0 {
            return None;
        }
        let (a, z, line_ending) = self.bounds(line)?;
        let base = self.root.prefix(a).units;
        let u = (base + approx_utf16_start as usize).min(self.root.prefix(z).units);
        let i = self.snap(
            self.root.resolve(u, MoveBias::Backward)?,
            MoveBias::Backward,
        );
        let limit = z.min(i + max_bytes.min(MAX_LAYOUT_SLICE_BYTES));
        let j = self.snap(limit, MoveBias::Backward);
        if i == j && i < z {
            return None;
        }
        let mut utf16_text = Vec::with_capacity(j - i);
        self.root.visit(i..j, &mut |s| {
            utf16_text.extend(s.encode_utf16());
            true
        });
        Some(LineViewportSlice {
            doc_id: self.id,
            revision: self.revision,
            line,
            slice_byte_start: ByteOffset(i as u64),
            slice_byte_end: ByteOffset(j as u64),
            slice_utf16_start: (self.root.prefix(i).units - base).try_into().ok()?,
            utf16_text,
            is_truncated_line: i != a || j != z,
            line_ending,
        })
    }
}
