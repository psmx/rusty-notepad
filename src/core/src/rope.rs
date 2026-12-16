//! Persistent AVL rope. Only a search path and bounded leaf fragments change per splice.
use crate::contracts::{LineEndingKind, LineEndingMode, MoveBias};
use std::{ops::Range, sync::Arc};

const LEAF: usize = 4096;
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) struct Stats {
    pub bytes: usize,
    pub units: usize,
    // CRLF, LF, CR. The first/last byte let a join repair a split CRLF in constant time.
    eols: [usize; 3],
    first: u8,
    last: u8,
}
impl Stats {
    fn scan(s: &str) -> Self {
        let b = s.as_bytes();
        let mut eols = [0; 3];
        for i in memchr::memchr2_iter(b'\r', b'\n', b) {
            if b[i] == b'\r' {
                eols[2] += 1
            } else if i > 0 && b[i - 1] == b'\r' {
                eols[2] -= 1;
                eols[0] += 1
            } else {
                eols[1] += 1
            }
        }
        Self {
            bytes: b.len(),
            units: if s.is_ascii() {
                s.len()
            } else {
                s.encode_utf16().count()
            },
            eols,
            first: b.first().copied().unwrap_or_default(),
            last: b.last().copied().unwrap_or_default(),
        }
    }
    fn pair(self, r: Self) -> bool {
        self.last == b'\r' && r.first == b'\n'
    }
    fn plus(self, r: Self) -> Self {
        if self.bytes == 0 {
            return r;
        }
        if r.bytes == 0 {
            return self;
        }
        let mut eols = std::array::from_fn(|i| self.eols[i] + r.eols[i]);
        if self.pair(r) {
            eols[0] += 1;
            eols[1] -= 1;
            eols[2] -= 1
        }
        Self {
            bytes: self.bytes + r.bytes,
            units: self.units + r.units,
            eols,
            first: self.first,
            last: r.last,
        }
    }
    pub fn breaks(self) -> usize {
        self.eols.iter().sum()
    }
    pub fn trailing(self) -> bool {
        matches!(self.last, b'\r' | b'\n')
    }
    pub fn mode(self, default: LineEndingKind) -> LineEndingMode {
        let [both, lf, cr] = self.eols;
        let kind = if self.breaks() == 0 {
            default
        } else if both >= lf.max(cr) {
            LineEndingKind::Crlf
        } else if lf >= cr {
            LineEndingKind::Lf
        } else {
            LineEndingKind::Cr
        };
        if self.eols.iter().filter(|&&n| n > 0).count() > 1 {
            return LineEndingMode::Mixed { dominant: kind };
        }
        match kind {
            LineEndingKind::Lf => LineEndingMode::Lf,
            LineEndingKind::Cr => LineEndingMode::Cr,
            _ => LineEndingMode::Crlf,
        }
    }
}
#[derive(Clone, Default, Debug)]
pub(crate) struct Rope(Option<Arc<Node>>);
#[derive(Debug)]
struct Node {
    stats: Stats,
    height: u8,
    body: Body,
}
#[derive(Debug)]
enum Body {
    Leaf(Box<str>),
    Branch(Rope, Rope),
}

impl Rope {
    pub fn stats(&self) -> Stats {
        self.0.as_ref().map_or(Stats::default(), |n| n.stats)
    }
    pub fn len(&self) -> usize {
        self.stats().bytes
    }
    fn height(&self) -> u8 {
        self.0.as_ref().map_or(0, |n| n.height)
    }
    fn body(&self) -> Option<&Body> {
        self.0.as_ref().map(|n| &n.body)
    }
    pub fn from_str(s: &str) -> Self {
        if s.is_empty() {
            return Self::default();
        }
        if s.len() <= LEAF {
            return Self(Some(Arc::new(Node {
                stats: Stats::scan(s),
                height: 1,
                body: Body::Leaf(s.into()),
            })));
        }
        let (a, b) = s.split_at(s.floor_char_boundary(s.len() / 2));
        Self::branch(Self::from_str(a), Self::from_str(b))
    }
    fn branch(l: Self, r: Self) -> Self {
        if l.len() == 0 {
            return r;
        }
        if r.len() == 0 {
            return l;
        }
        Self(Some(Arc::new(Node {
            stats: l.stats().plus(r.stats()),
            height: l.height().max(r.height()) + 1,
            body: Body::Branch(l, r),
        })))
    }
    // Join follows the taller spine. A difference of two on return needs one or two rotations.
    fn balance(l: Self, r: Self) -> Self {
        if l.height() > r.height() + 1
            && let Some(Body::Branch(a, b)) = l.body()
        {
            if b.height() > a.height()
                && let Some(Body::Branch(x, y)) = b.body()
            {
                return Self::branch(
                    Self::branch(a.clone(), x.clone()),
                    Self::branch(y.clone(), r),
                );
            }
            return Self::branch(a.clone(), Self::branch(b.clone(), r));
        }
        if r.height() > l.height() + 1
            && let Some(Body::Branch(a, b)) = r.body()
        {
            if a.height() > b.height()
                && let Some(Body::Branch(x, y)) = a.body()
            {
                return Self::branch(
                    Self::branch(l, x.clone()),
                    Self::branch(y.clone(), b.clone()),
                );
            }
            return Self::branch(Self::branch(l, a.clone()), b.clone());
        }
        Self::branch(l, r)
    }
    pub fn join(self, r: Self) -> Self {
        if self.height() > r.height() + 1
            && let Some(Body::Branch(a, b)) = self.body()
        {
            return Self::balance(a.clone(), b.clone().join(r));
        }
        if r.height() > self.height() + 1
            && let Some(Body::Branch(a, b)) = r.body()
        {
            return Self::balance(self.join(a.clone()), b.clone());
        }
        if self.len() + r.len() <= 512
            && let (Some(Body::Leaf(a)), Some(Body::Leaf(b))) = (self.body(), r.body())
        {
            return Self::from_str(&[&**a, &**b].concat());
        }
        Self::branch(self, r)
    }
    // Positions are checked against the original root before a transaction starts.
    fn split(&self, p: usize) -> (Self, Self) {
        if p == 0 {
            return (Self::default(), self.clone());
        }
        if p == self.len() {
            return (self.clone(), Self::default());
        }
        match self.body() {
            Some(Body::Leaf(s)) => (Self::from_str(&s[..p]), Self::from_str(&s[p..])),
            Some(Body::Branch(l, r)) if p < l.len() => {
                let (a, b) = l.split(p);
                (a, b.join(r.clone()))
            }
            Some(Body::Branch(l, r)) => {
                let (a, b) = r.split(p - l.len());
                (l.clone().join(a), b)
            }
            None => Default::default(),
        }
    }
    pub fn replace(&self, r: Range<usize>, s: &str) -> Self {
        let (a, tail) = self.split(r.start);
        let (_, b) = tail.split(r.len());
        a.join(Self::from_str(s)).join(b)
    }
    pub fn leaf(&self, i: usize) -> Option<(usize, &str)> {
        if i >= self.len() {
            return None;
        }
        match self.body()? {
            Body::Leaf(s) => Some((0, s)),
            Body::Branch(l, _) if i < l.len() => l.leaf(i),
            Body::Branch(l, r) => r.leaf(i - l.len()).map(|(p, s)| (p + l.len(), s)),
        }
    }
    pub fn byte(&self, i: usize) -> Option<u8> {
        let (p, s) = self.leaf(i)?;
        s.as_bytes().get(i - p).copied()
    }
    pub fn boundary(&self, p: usize) -> bool {
        p == self.len() || self.byte(p).is_some_and(|b| b & 0xc0 != 0x80)
    }
    pub fn visit(&self, r: Range<usize>, f: &mut dyn FnMut(&str) -> bool) -> bool {
        if r.is_empty() {
            return true;
        }
        match self.body() {
            Some(Body::Leaf(s)) => f(&s[r]),
            Some(Body::Branch(l, b)) => {
                let mid = l.len();
                (r.start >= mid || l.visit(r.start..r.end.min(mid), f))
                    && (r.end <= mid || b.visit(r.start.saturating_sub(mid)..r.end - mid, f))
            }
            None => true,
        }
    }
    pub fn prefix(&self, p: usize) -> Stats {
        if p == self.len() {
            return self.stats();
        }
        match self.body() {
            Some(Body::Leaf(s)) => Stats::scan(&s[..p]),
            Some(Body::Branch(l, _)) if p <= l.len() => l.prefix(p),
            Some(Body::Branch(l, r)) => l.stats().plus(r.prefix(p - l.len())),
            None => Stats::default(),
        }
    }
    pub fn resolve(&self, mut units: usize, bias: MoveBias) -> Option<usize> {
        if units > self.stats().units {
            return None;
        }
        if units == self.stats().units {
            return Some(self.len());
        }
        match self.body()? {
            Body::Branch(l, _) if units <= l.stats().units => l.resolve(units, bias),
            Body::Branch(l, r) => Some(l.len() + r.resolve(units - l.stats().units, bias)?),
            Body::Leaf(s) => {
                if s.is_ascii() {
                    return Some(units);
                }
                for (i, c) in s.char_indices() {
                    if units == 0 {
                        return Some(i);
                    }
                    if units < c.len_utf16() {
                        return Some(
                            i + if bias == MoveBias::Forward {
                                c.len_utf8()
                            } else {
                                0
                            },
                        );
                    }
                    units -= c.len_utf16();
                }
                None
            }
        }
    }
    pub fn line_start(&self, mut line: usize) -> Option<usize> {
        if line == 0 {
            return Some(0);
        }
        if line > self.stats().breaks() {
            return None;
        }
        match self.body()? {
            Body::Branch(l, r) => {
                // Count a split CRLF at its LF so the returned offset is after both bytes.
                let count = l.stats().breaks() - usize::from(l.stats().pair(r.stats()));
                if line <= count {
                    l.line_start(line)
                } else {
                    Some(l.len() + r.line_start(line - count)?)
                }
            }
            Body::Leaf(s) => {
                let b = s.as_bytes();
                for i in memchr::memchr2_iter(b'\r', b'\n', b) {
                    if b[i] == b'\r' && b.get(i + 1) == Some(&b'\n') {
                        continue;
                    }
                    line -= 1;
                    if line == 0 {
                        return Some(i + 1);
                    }
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn verify(r: &Rope) -> Stats {
        let expected = match r.body() {
            None => Stats::default(),
            Some(Body::Leaf(s)) => {
                assert!(s.len() <= LEAF);
                Stats::scan(s)
            }
            Some(Body::Branch(l, b)) => {
                assert!(
                    l.height().abs_diff(b.height()) <= 1,
                    "{} vs {}",
                    l.height(),
                    b.height()
                );
                assert_eq!(r.height(), 1 + l.height().max(b.height()));
                verify(l).plus(verify(b))
            }
        };
        assert_eq!(r.stats(), expected);
        expected
    }
    #[test]
    fn persistent_avl_and_cached_counts() {
        let mut seed = 991u64;
        let mut rnd = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed as usize
        };
        let mut text = "ab\r\nع😀👩‍💻".repeat(1200);
        let mut tree = Rope::from_str(&text);
        let old = tree.clone();
        let old_stats = old.stats();
        for i in 0..3000 {
            let p = text.floor_char_boundary(rnd() % (text.len() + 1));
            let q = text.floor_char_boundary((p + rnd() % 11).min(text.len()));
            let part = ["\r", "\n", "😀", "e\u{301}", "", "عَمّان", "abcd\r\nzz"][rnd() % 7];
            tree = tree.replace(p..q, part);
            text.replace_range(p..q, part);
            if i % 67 == 0 {
                assert_eq!(verify(&tree), Stats::scan(&text));
                let mut actual = String::new();
                tree.visit(0..tree.len(), &mut |s| {
                    actual.push_str(s);
                    true
                });
                assert_eq!(actual, text);
            }
        }
        assert_eq!(verify(&old), old_stats);
    }
    #[test]
    fn crlf_at_piece_edge() {
        let left = Rope::from_str(&("a".repeat(4095) + "\r"));
        let right = Rope::from_str(&("\n".to_owned() + &"b".repeat(4095)));
        let doc = left.join(right);
        assert_eq!(doc.line_start(1), Some(4097));
        assert_eq!(doc.stats().eols, [1, 0, 0]);
        assert_eq!(doc.replace(4096..4096, "x").stats().eols, [0, 1, 1]);
    }
}
