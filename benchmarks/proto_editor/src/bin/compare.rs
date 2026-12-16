//! Compare the same immutable backing ranges indexed by a vector and an implicit treap.
use std::{ops::Range, time::Instant};
type Span = Range<usize>;
trait Store: Sized {
    fn new(n: usize) -> Self;
    fn replace(&mut self, range: Span, insert: Span);
    fn spans(&self) -> Vec<Span>;
}
struct Flat(Vec<Span>);
impl Flat {
    fn cut(&mut self, mut pos: usize) -> usize {
        for i in 0..self.0.len() {
            let p = &mut self.0[i];
            if pos == 0 {
                return i;
            }
            if pos < p.len() {
                let tail = p.start + pos..p.end;
                p.end = tail.start;
                self.0.insert(i + 1, tail);
                return i + 1;
            }
            pos -= p.len();
        }
        assert_eq!(pos, 0);
        self.0.len()
    }
}
impl Store for Flat {
    fn new(n: usize) -> Self {
        Self(std::iter::once(0..n).collect())
    }
    fn replace(&mut self, r: Span, s: Span) {
        let a = self.cut(r.start);
        let z = if r.is_empty() { a } else { self.cut(r.end) };
        self.0.splice(a..z, (!s.is_empty()).then_some(s));
    }
    fn spans(&self) -> Vec<Span> {
        self.0.clone()
    }
}
fn random(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}
type Tree = Option<Box<Node>>;
struct Node {
    left: Tree,
    right: Tree,
    span: Span,
    size: usize,
    priority: u64,
}
fn size(t: &Tree) -> usize {
    t.as_ref().map_or(0, |n| n.size)
}
impl Node {
    fn leaf(span: Span, seed: &mut u64) -> Tree {
        if span.is_empty() {
            return None;
        }
        Some(Box::new(Node {
            size: span.len(),
            span,
            left: None,
            right: None,
            priority: random(seed),
        }))
    }
    fn update(mut self: Box<Self>) -> Tree {
        self.size = size(&self.left) + size(&self.right) + self.span.len();
        Some(self)
    }
}
fn join(a: Tree, b: Tree) -> Tree {
    match (a, b) {
        (None, t) | (t, None) => t,
        (Some(mut x), Some(mut y)) => {
            if x.priority > y.priority {
                x.right = join(x.right.take(), Some(y));
                x.update()
            } else {
                y.left = join(Some(x), y.left.take());
                y.update()
            }
        }
    }
}
fn split(t: Tree, pos: usize, seed: &mut u64) -> (Tree, Tree) {
    if pos == 0 {
        return (None, t);
    }
    if pos == size(&t) {
        return (t, None);
    }
    let Some(mut n) = t else { unreachable!() };
    let a = size(&n.left);
    let z = a + n.span.len();
    if pos < a {
        let (x, y) = split(n.left.take(), pos, seed);
        (x, join(y, n.update()))
    } else if pos > z {
        let (x, y) = split(n.right.take(), pos - z, seed);
        (join(n.update(), x), y)
    } else if pos == a {
        (n.left.take(), n.update())
    } else if pos == z {
        let r = n.right.take();
        (n.update(), r)
    } else {
        let mid = n.span.start + (pos - a);
        (
            join(n.left, Node::leaf(n.span.start..mid, seed)),
            join(Node::leaf(mid..n.span.end, seed), n.right),
        )
    }
}
struct Rope(Tree, u64);
impl Store for Rope {
    fn new(n: usize) -> Self {
        let mut seed = 42;
        Self(Node::leaf(0..n, &mut seed), seed)
    }
    fn replace(&mut self, r: Span, s: Span) {
        let (l, tmp) = split(self.0.take(), r.start, &mut self.1);
        let (_, right) = split(tmp, r.len(), &mut self.1);
        self.0 = join(join(l, Node::leaf(s, &mut self.1)), right);
    }
    fn spans(&self) -> Vec<Span> {
        fn walk(t: &Tree, v: &mut Vec<Span>) {
            if let Some(n) = t {
                assert_eq!(n.size, size(&n.left) + size(&n.right) + n.span.len());
                walk(&n.left, v);
                v.push(n.span.clone());
                walk(&n.right, v)
            }
        }
        let mut v = vec![];
        walk(&self.0, &mut v);
        v
    }
}
const COUNT: usize = 4096;
const TOKEN: &str = "ع😀";
fn run<S: Store>(kind: &str, text: &str, mode: &str, offsets: &[usize], expected: &[usize]) {
    let n = text.len();
    let mut store = S::new(n);
    let mut times = Vec::with_capacity(COUNT * 2);
    for &p in offsets {
        let start = Instant::now();
        store.replace(p..p, n..n + TOKEN.len());
        times.push(start.elapsed().as_nanos());
    }
    // Compare original byte identities and inserted token positions, independently of repeated text.
    let mut orig = 0;
    let mut edits = 0;
    for s in store.spans() {
        if s.start == n {
            assert_eq!(s.len(), TOKEN.len());
            assert_eq!(expected[edits], orig);
            edits += 1;
        } else {
            assert_eq!(orig, s.start);
            assert!(text.get(s.clone()).is_some());
            orig = s.end;
        }
    }
    assert_eq!((orig, edits), (n, COUNT));
    for &p in offsets.iter().rev() {
        let start = Instant::now();
        store.replace(p..p + TOKEN.len(), 0..0);
        times.push(start.elapsed().as_nanos());
    }
    orig = 0;
    for s in store.spans() {
        assert_eq!(orig, s.start);
        assert!(text.get(s.clone()).is_some());
        orig = s.end;
    }
    assert_eq!(orig, n);
    for (i, t) in times.into_iter().enumerate() {
        println!(
            "{kind},{n},{mode},{},{},{t}",
            if i < COUNT {
                "insert"
            } else {
                "reverse_delete"
            },
            i % COUNT
        );
    }
}
fn main() -> std::io::Result<()> {
    println!("store,bytes,mode,op,trial,ns");
    let text = std::fs::read_to_string(
        std::env::args_os()
            .nth(1)
            .ok_or(std::io::ErrorKind::InvalidInput)?,
    )?;
    let n = text.len();
    if n < 16384 || n % 256 != 0 {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    {
        for mode in ["local", "random"] {
            let mut seed = 12345;
            let mut expected = vec![];
            let mut offsets = vec![];
            for _ in 0..COUNT {
                let r = random(&mut seed) as usize;
                let orig = if mode == "local" {
                    n / 2 + (r % 32) * 256
                } else {
                    (r % (n / 256)) * 256
                };
                let rank = expected.partition_point(|&b| b <= orig);
                offsets.push(orig + rank * TOKEN.len());
                expected.insert(rank, orig);
            }
            if mode == "local" {
                run::<Flat>("flat", &text, mode, &offsets, &expected);
            }
            run::<Rope>("rope", &text, mode, &offsets, &expected);
            if mode == "random" {
                run::<Flat>("flat", &text, mode, &offsets, &expected);
            }
        }
    }
    Ok(())
}
#[test]
fn differential() {
    let mut seed = 778;
    let mut model: Vec<_> = (0..300).collect();
    let mut a = Flat::new(300);
    let mut b = Rope::new(300);
    for i in 0..10000 {
        let p = random(&mut seed) as usize % (model.len() + 1);
        let z = (p + random(&mut seed) as usize % 5).min(model.len());
        let s = 300 + i * 4..300 + i * 4 + random(&mut seed) as usize % 5;
        model.splice(p..z, s.clone());
        a.replace(p..z, s.clone());
        b.replace(p..z, s);
        for spans in [a.spans(), b.spans()] {
            assert!(spans.into_iter().flatten().eq(model.iter().copied()));
        }
    }
}
