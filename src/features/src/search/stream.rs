//! Ordered Thompson threads. No backtracking stack or document-sized carry.
//! Each active state keeps the earliest start and visits each byte once per
//! search. If a higher priority branch eventually fails, resume at the saved
//! end of the winning branch using the immutable reader.
use super::{Visitor, check, error};
use crate::contracts::*;
use regex_automata::{
    nfa::thompson::{NFA, State},
    util::primitives::StateID,
};
use regex_syntax::hir::literal::Extractor;
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

struct Budget<'a> {
    deadline: Instant,
    token: &'a CancellationToken,
}
impl Budget<'_> {
    fn poll(&self) -> EditorResult<()> {
        check(self.token)?;
        if Instant::now() >= self.deadline {
            return Err(error(ErrorKind::RegexTimeout));
        }
        Ok(())
    }
}

struct Program {
    nfa: NFA,
    first: Option<u8>,
}
fn compile(q: &SearchQuery, budget: &Budget<'_>) -> EditorResult<Program> {
    // The parser has no interrupt API. Isolate bounded compilation from the
    // caller's deadline. Abandoned compiles retain no document or callback.
    static ACTIVE: AtomicUsize = AtomicUsize::new(0);
    if q.pattern.len() > 256 * 1024 {
        return Err(error(ErrorKind::RegexSyntaxError));
    }
    let expr = if q.whole_word {
        format!(r"\b{{start-half}}(?:{})\b{{end-half}}", q.pattern)
    } else {
        q.pattern.clone()
    };
    let insensitive = !q.case_sensitive;
    let (tx, rx) = mpsc::sync_channel(1);
    while ACTIVE
        .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
            (n < 4).then_some(n + 1)
        })
        .is_err()
    {
        budget.poll()?;
        std::thread::yield_now();
    }
    let spawn = std::thread::Builder::new().spawn(move || {
        let build = || {
            let hir = regex_syntax::ParserBuilder::new()
                .case_insensitive(insensitive)
                .build()
                .parse(&expr)
                .ok()?;
            let prefixes = Extractor::new().extract(&hir);
            let first = prefixes.literals().and_then(|xs| {
                let byte = *xs.first()?.as_bytes().first()?;
                xs.iter()
                    .all(|x| x.as_bytes().first() == Some(&byte))
                    .then_some(byte)
            });
            let nfa = NFA::compiler()
                .configure(NFA::config().nfa_size_limit(Some(4 << 20)))
                .build_from_hir(&hir)
                .ok()?;
            Some(Program { nfa, first })
        };
        let result = build();
        ACTIVE.fetch_sub(1, Ordering::Release);
        let _ = tx.send(result);
    });
    if spawn.is_err() {
        ACTIVE.fetch_sub(1, Ordering::Release);
        return Err(error(ErrorKind::InternalInvariant));
    }
    loop {
        budget.poll()?;
        match rx.recv_timeout(
            budget
                .deadline
                .saturating_duration_since(Instant::now())
                .min(Duration::from_millis(1)),
        ) {
            Ok(value) => {
                budget.poll()?;
                return value.ok_or_else(|| error(ErrorKind::RegexSyntaxError));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(_) => return Err(error(ErrorKind::InternalInvariant)),
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Pos {
    byte: u64,
    units: usize,
    prev: Option<char>,
}
type Thread = (StateID, Pos);
struct Machine {
    program: Program,
    current: Vec<Thread>,
    next: Vec<Thread>,
    stack: Vec<Thread>,
    seen: Vec<u64>,
    generation: u64,
    pending: Option<(Pos, Pos)>,
    last_end: Option<u64>,
    advance: bool,
}
enum Flow {
    Continue,
    Stop,
    Resume(Pos),
}

impl Machine {
    fn new(program: Program) -> Self {
        Self {
            seen: vec![0; program.nfa.states().len()],
            program,
            current: vec![],
            next: vec![],
            stack: vec![],
            generation: 0,
            pending: None,
            last_end: None,
            advance: false,
        }
    }
    fn step(
        &mut self,
        pos: Pos,
        tail: &str,
        within: usize,
        budget: &Budget<'_>,
        emit: &mut Visitor<'_>,
    ) -> EditorResult<Flow> {
        let nfa = &self.program.nfa;
        let byte = tail.as_bytes().get(within).copied();
        loop {
            self.generation += 1;
            // At most one start per Unicode scalar. Pop higher priority paths first.
            if self.pending.is_none() && within == 0 {
                self.stack.push((nfa.start_anchored(), pos));
            }
            self.stack.extend(self.current.drain(..).rev());
            let mut work = 0;
            while let Some((id, start)) = self.stack.pop() {
                work += 1;
                if work % 1024 == 0 {
                    budget.poll()?;
                }
                let visited = &mut self.seen[id.as_usize()];
                if *visited == self.generation {
                    continue;
                }
                *visited = self.generation;
                let dest = match nfa.state(id) {
                    State::ByteRange { trans } => {
                        byte.filter(|&b| trans.matches_byte(b)).map(|_| trans.next)
                    }
                    State::Dense(t) => byte.and_then(|b| t.matches_byte(b)),
                    State::Sparse(t) => byte.and_then(|b| t.matches_byte(b)),
                    State::Fail => None,
                    State::Capture { next, .. } => {
                        self.stack.push((*next, start));
                        None
                    }
                    State::Union { alternates } => {
                        self.stack
                            .extend(alternates.iter().rev().map(|&alt| (alt, start)));
                        None
                    }
                    State::BinaryUnion { alt1, alt2 } => {
                        self.stack.push((*alt2, start));
                        self.stack.push((*alt1, start));
                        None
                    }
                    State::Look { look, next } => {
                        // All supported assertions inspect at most one scalar each side.
                        let mut context = [0u8; 8];
                        let pivot = pos.prev.map_or(0, |c| c.encode_utf8(&mut context).len());
                        let len = tail
                            .chars()
                            .next()
                            .map_or(0, |c| c.encode_utf8(&mut context[pivot..]).len());
                        if nfa.look_matcher().matches(
                            *look,
                            &context[..pivot + len],
                            pivot + within,
                        ) {
                            self.stack.push((*next, start));
                        }
                        None
                    }
                    State::Match { .. } => {
                        self.pending = Some((start, pos));
                        self.stack.clear();
                        break;
                    }
                };
                if let Some(next) = dest {
                    self.next.push((next, start));
                }
            }
            std::mem::swap(&mut self.current, &mut self.next);
            if !self.current.is_empty() {
                return Ok(Flow::Continue);
            }
            let Some((start, end)) = self.pending.take() else {
                return Ok(Flow::Continue);
            };
            let empty = start.byte == end.byte;
            if !(empty && self.last_end == Some(end.byte)) {
                budget.poll()?;
                if !emit(
                    ByteOffset(start.byte)..ByteOffset(end.byte),
                    end.units - start.units,
                )? {
                    return Ok(Flow::Stop);
                }
                self.last_end = Some(end.byte);
            }
            if end.byte != pos.byte || within != 0 {
                self.advance = empty;
                return Ok(Flow::Resume(end));
            }
            if empty || byte.is_none() {
                return Ok(Flow::Continue);
            }
            // A nonempty hit ending before the current byte leaves that byte unread.
        }
    }

    fn feed(
        &mut self,
        mut chunk: &str,
        pos: &mut Pos,
        budget: &Budget<'_>,
        emit: &mut Visitor<'_>,
    ) -> EditorResult<Flow> {
        let mut until_poll = 0;
        while !chunk.is_empty() {
            if until_poll == 0 {
                budget.poll()?;
                until_poll = 1024;
            }
            until_poll -= 1;
            if self.advance
                && let Some(c) = chunk.chars().next()
            {
                self.advance = false;
                pos.prev = Some(c);
                pos.byte += c.len_utf8() as u64;
                pos.units += c.len_utf16();
                chunk = &chunk[c.len_utf8()..];
                continue;
            }
            if self.current.is_empty()
                && let Some(first) = self.program.first
            {
                let head = &chunk[..chunk.floor_char_boundary(chunk.len().min(16384))];
                let n = memchr::memchr(first, head.as_bytes()).unwrap_or(head.len());
                if n > 0 {
                    // Offset differences only use the UTF-16 counter within a match.
                    pos.prev = head[..n].chars().next_back();
                    pos.byte += n as u64;
                    chunk = &chunk[n..];
                    if n == head.len() {
                        until_poll = 0;
                        continue;
                    }
                }
            }
            let Some(c) = chunk.chars().next() else { break };
            for i in 0..c.len_utf8() {
                match self.step(*pos, chunk, i, budget, emit)? {
                    Flow::Continue => {}
                    out => return Ok(out),
                }
            }
            pos.byte += c.len_utf8() as u64;
            pos.units += c.len_utf16();
            pos.prev = Some(c);
            chunk = &chunk[c.len_utf8()..];
        }
        Ok(Flow::Continue)
    }
}

pub(super) fn run<S: DocumentSnapshotReader>(
    snapshot: &S,
    query: &SearchQuery,
    deadline: Instant,
    cancel: &CancellationToken,
    emit: &mut Visitor<'_>,
) -> EditorResult<()> {
    let budget = Budget {
        deadline,
        token: cancel,
    };
    budget.poll()?;
    let mut machine = Machine::new(compile(query, &budget)?);
    let mut pos = Pos::default();
    loop {
        budget.poll()?;
        let mut flow = Ok(Flow::Continue);
        let result = snapshot.visit_utf8_chunks(
            ByteOffset(pos.byte)..ByteOffset(snapshot.byte_len()),
            &mut |chunk| {
                if matches!(flow, Ok(Flow::Continue)) {
                    flow = machine.feed(chunk, &mut pos, &budget, emit);
                }
                matches!(flow, Ok(Flow::Continue))
            },
        );
        budget.poll()?;
        let mut flow = flow?;
        result?;
        if matches!(flow, Flow::Continue) {
            flow = machine.step(pos, "", 0, &budget, emit)?;
        }
        budget.poll()?;
        match flow {
            Flow::Resume(at) => pos = at,
            _ => return Ok(()),
        }
    }
}
