//! Phase 0 immutable UTF-8 viewport prototype. Columns are line-relative.
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use unicode_segmentation::GraphemeCursor;

macro_rules! unit {
    ($name:ident,$ty:ty) => {
        #[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
        pub struct $name(pub $ty);
    };
}
unit!(ByteOffset, u64);
unit!(Utf16Offset, u64);
unit!(LineIndex, u32);
unit!(LineUtf16Col, u32);
unit!(DocumentId, u64);
unit!(Revision, u64);
pub const MAX_LAYOUT_SLICE_BYTES: usize = 16_384;
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct LineUtf16Pos {
    pub line: LineIndex,
    pub col: LineUtf16Col,
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum LineEndingKind {
    None,
    Crlf,
    Lf,
    Cr,
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum MoveBias {
    Backward,
    Forward,
}
#[derive(Debug, Clone)]
pub struct LineViewportSlice {
    pub doc_id: DocumentId,
    pub revision: Revision,
    pub line: LineIndex,
    pub slice_byte_start: ByteOffset,
    pub slice_byte_end: ByteOffset,
    pub slice_utf16_start: u32,
    pub utf16_text: Vec<u16>,
    pub is_truncated_line: bool,
    pub line_ending: LineEndingKind,
}

static NEXT: AtomicU64 = AtomicU64::new(1);
#[derive(Clone)]
pub struct DocumentSnapshot(Arc<Index>);
struct Index {
    id: DocumentId,
    text: String,
    lines: Vec<usize>,
    // Sparse absolute byte/UTF-16 pairs also bound lookups on a single giant line.
    checkpoints: Vec<(usize, u64)>,
    units: u64,
}
impl DocumentSnapshot {
    pub fn new(text: String) -> Self {
        let mut lines = vec![0];
        let mut checkpoints = vec![(0, 0)];
        let mut next = 4096;
        let mut units = 0;
        for (i, c) in text.char_indices() {
            if i >= next {
                checkpoints.push((i, units));
                next = i + 4096;
            }
            units += c.len_utf16() as u64;
            if c == '\n' || (c == '\r' && text.as_bytes().get(i + 1) != Some(&b'\n')) {
                lines.push(i + 1);
            }
        }
        Self(Arc::new(Index {
            id: DocumentId(NEXT.fetch_add(1, Ordering::Relaxed)),
            text,
            lines,
            checkpoints,
            units,
        }))
    }
    pub fn id(&self) -> DocumentId {
        self.0.id
    }
    pub fn revision(&self) -> Revision {
        Revision(0)
    }
    pub fn line_count(&self) -> u32 {
        self.0.lines.len() as u32
    }
    pub fn byte_len(&self) -> u64 {
        self.0.text.len() as u64
    }
    fn bounds(&self, line: LineIndex) -> Option<(usize, usize, LineEndingKind)> {
        let i = line.0 as usize;
        let a = *self.0.lines.get(i)?;
        let Some(&b) = self.0.lines.get(i + 1) else {
            return Some((a, self.0.text.len(), LineEndingKind::None));
        };
        let s = &self.0.text[a..b];
        Some(if s.ends_with("\r\n") {
            (a, b - 2, LineEndingKind::Crlf)
        } else if s.ends_with('\r') {
            (a, b - 1, LineEndingKind::Cr)
        } else {
            (a, b - 1, LineEndingKind::Lf)
        })
    }
    fn at(&self, b: usize) -> u64 {
        let points = &self.0.checkpoints;
        let (a, u) = points[points.partition_point(|p| p.0 <= b) - 1];
        u + self.0.text[a..b].encode_utf16().count() as u64
    }
    pub fn byte_to_utf16_doc_offset(&self, b: ByteOffset) -> Option<Utf16Offset> {
        let i = b.0 as usize;
        self.0
            .text
            .is_char_boundary(i)
            .then(|| Utf16Offset(self.at(i)))
    }
    pub fn utf16_doc_offset_to_byte(&self, u: Utf16Offset) -> Option<ByteOffset> {
        self.resolve(u.0, MoveBias::Backward)
            .map(|i| ByteOffset(i as u64))
    }
    fn resolve(&self, target: u64, bias: MoveBias) -> Option<usize> {
        if target > self.0.units {
            return None;
        }
        let points = &self.0.checkpoints;
        let (a, mut u) = points[points.partition_point(|p| p.1 <= target) - 1];
        for (i, c) in self.0.text[a..].char_indices() {
            if u == target {
                return Some(a + i);
            }
            u += c.len_utf16() as u64;
            if u > target {
                return Some(
                    a + i
                        + if bias == MoveBias::Forward {
                            c.len_utf8()
                        } else {
                            0
                        },
                );
            }
        }
        Some(self.0.text.len())
    }
    pub fn byte_to_line_utf16(&self, b: ByteOffset) -> Option<LineUtf16Pos> {
        let i = b.0 as usize;
        let u = self.byte_to_utf16_doc_offset(b)?.0;
        let line = LineIndex(
            (self.0.lines.partition_point(|&p| p <= i) - 1)
                .try_into()
                .ok()?,
        );
        let (a, z, _) = self.bounds(line)?;
        if i > z {
            return None;
        }
        Some(LineUtf16Pos {
            line,
            col: LineUtf16Col((u - self.at(a)).try_into().ok()?),
        })
    }
    pub fn line_utf16_to_byte(&self, p: LineUtf16Pos) -> Option<ByteOffset> {
        self.line_utf16_to_byte_biased(p, MoveBias::Backward)
    }
    pub fn line_utf16_to_byte_biased(&self, p: LineUtf16Pos, bias: MoveBias) -> Option<ByteOffset> {
        let (a, z, _) = self.bounds(p.line)?;
        let i = self.resolve(self.at(a) + p.col.0 as u64, bias)?;
        (i <= z).then_some(ByteOffset(i as u64))
    }
    pub fn clamp_to_valid_caret(&self, b: ByteOffset, bias: MoveBias) -> ByteOffset {
        let s = &self.0.text;
        let i = (b.0 as usize).min(s.len());
        let i = if bias == MoveBias::Forward {
            s.ceil_char_boundary(i)
        } else {
            s.floor_char_boundary(i)
        };
        let mut cursor = GraphemeCursor::new(i, s.len(), true);
        let n = if cursor.is_boundary(s, 0) == Ok(true) {
            i
        } else if bias == MoveBias::Forward {
            cursor.next_boundary(s, 0).ok().flatten().unwrap_or(s.len())
        } else {
            cursor.prev_boundary(s, 0).ok().flatten().unwrap_or(0)
        };
        ByteOffset(n as u64)
    }
    pub fn line_viewport_slice(
        &self,
        line: LineIndex,
        approx_utf16_start: u32,
        max_bytes: usize,
    ) -> Option<LineViewportSlice> {
        if max_bytes == 0 {
            return None;
        }
        let (a, z, line_ending) = self.bounds(line)?;
        let base = self.at(a);
        let requested = (base + approx_utf16_start as u64).min(self.at(z));
        let raw = self.resolve(requested, MoveBias::Backward)?;
        let start = self.clamp_to_valid_caret(ByteOffset(raw as u64), MoveBias::Backward);
        let i = start.0 as usize;
        let limit = i
            .saturating_add(max_bytes.min(MAX_LAYOUT_SLICE_BYTES))
            .min(z);
        let end = self.clamp_to_valid_caret(ByteOffset(limit as u64), MoveBias::Backward);
        let j = end.0 as usize;
        if j == i && i < z {
            return None;
        }
        Some(LineViewportSlice {
            doc_id: self.id(),
            revision: self.revision(),
            line,
            slice_byte_start: start,
            slice_byte_end: end,
            slice_utf16_start: (self.at(i) - base).try_into().ok()?,
            utf16_text: self.0.text[i..j].encode_utf16().collect(),
            is_truncated_line: i != a || j != z,
            line_ending,
        })
    }
}
