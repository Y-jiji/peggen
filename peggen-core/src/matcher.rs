use crate::chain::{self, Chain};
use crate::{Assembler, Branch, Match, Message, MessageKind, Regex, Tag, TGIx, VIx};

/// Phase 1 state. Each method for an element of a flat rule returns `Failable`.
pub struct Matcher<'a> {
    /// Tags so far, parent before children.
    stack: Chain<Tag<'a>>,
    /// Messages, in the order they were recorded.
    error: Vec<Message<'a>>,
    /// The input not yet matched.
    input: &'a str,
    /// Calls of variant groups still running, outermost first; for loop detection. Rewinding leaves it alone.
    track: Vec<Call>,
}

/// One running call of a variant group; 24 bytes.
struct Call {
    /// The type and the ordered variants this call tries.
    group: TGIx,
    /// Input left where it started, measured after the type's spaces.
    place: usize,
    /// A call of the same group started at the same position inside it, so it grows after the first match.
    found: bool,
}

/// The state after matching. Every state carries the matcher, so the caller can always rewind or go on.
pub enum Failable<'a> {
    /// Matched; the next element goes on from here.
    Success(Matcher<'a>),
    /// No match before `%`; the choice rewinds and tries the next variant.
    Mismatch(Matcher<'a>),
    /// An element after `%` failed, or a part returned `Failure`; the choice tries the `#[error]` variants after it.
    Failure(Matcher<'a>),
    /// No `#[error]` variant recovered; the parse ends, unless an `#[error]` pattern called it, which makes it
    /// `Mismatch`.
    Fatal(Matcher<'a>),
}

/// A point to rewind to: stack, message count and input. It stays on the call stack of the method that took it.
#[derive(Clone, Copy)]
struct Snapshot<'a> {
    stack: chain::Snapshot,
    error: usize,
    input: &'a str,
}

impl<'a> Matcher<'a> {
    /// Starts at the front of `input` with no tags and no messages.
    pub fn new(input: &'a str) -> Self {
        Matcher { stack: Chain::new(), error: Vec::new(), input, track: Vec::new() }
    }

    /// The input not yet matched; an `#[error]` variant takes it at its start to find its span.
    pub fn input(&self) -> &'a str {
        self.input
    }

    /// Eats `lit` at the front. `Mismatch` if the input does not start with it.
    pub fn literal(mut self, lit: &str) -> Failable<'a> {
        match self.input.strip_prefix(lit) {
            Some(rest) => {
                self.input = rest;
                Failable::Success(self)
            }
            None => Failable::Mismatch(self),
        }
    }

    /// Eats what `rx` matches at the front and pushes `Text`, or `skip`s past the first old `Text` that `ahead`
    /// gives when it holds the same text. The macro compiles `^(?:…)`, so the search stops at the front. `Mismatch`
    /// if nothing matches there.
    pub fn regex(mut self, rx: &Regex) -> Failable<'a> {
        match rx.find(self.input) {
            Some(found) if found.start() == 0 => {
                let (text, rest) = self.input.split_at(found.end());
                if matches!(self.stack.ahead().next(), Some(&Tag::Text(old)) if std::ptr::eq(old, text)) {
                    self.stack.skip();
                } else {
                    let now = self.stack.snapshot();
                    self.stack.push(Tag::Text(text), now);
                }
                self.input = rest;
                Failable::Success(self)
            }
            _ => Failable::Mismatch(self),
        }
    }

    /// Eats the spaces `rx` matches at the front; pushes nothing; never misses.
    pub fn skip(mut self, rx: &Regex) -> Self {
        if let Some(found) = rx.find(self.input).filter(|found| found.start() == 0) {
            self.input = &self.input[found.end()..];
        }
        self
    }

    /// Matches `item` up to `max` times, `sep` before every item but the first; then pushes a `Many` tag, linked before
    /// the items. An iteration that returns `Mismatch`, or eats no input, is rewound and ends the loop. `Failure` and
    /// `Fatal` pass on. `Mismatch` if fewer than `min` items matched, rewound to the start.
    pub fn repeat(
        self, min: usize, max: usize,
        sep: impl Fn(Self) -> Failable<'a>, item: impl Fn(Self) -> Failable<'a>,
    ) -> Failable<'a> {
        let start = self.snapshot();
        let mut m = self;
        let mut count = 0;
        while count < max {
            let snap = m.snapshot();
            let step = if count == 0 {
                item(m)
            } else {
                match sep(m) {
                    Failable::Success(m) => item(m),
                    other => other,
                }
            };
            match step {
                Failable::Success(next) if next.input.len() < snap.input.len() => {
                    m = next;
                    count += 1;
                }
                Failable::Success(next) | Failable::Mismatch(next) => {
                    m = next.rewind(snap);
                    break;
                }
                other => return other,
            }
        }
        if count < min {
            return Failable::Mismatch(m.rewind(start));
        }
        m.stack.push(Tag::Many(count), start.stack);
        Failable::Success(m)
    }

    /// A bare `Ty`: one call of `Ty::PARSE` with `Ty::BRANCHES`, as the `tgix` of `Ty::BARE`.
    pub fn choice<Ty: Match>(self) -> Failable<'a> {
        self.call::<Ty>(const { Ty::BARE.tgix() }, Ty::PARSE, Ty::BRANCHES)
    }

    /// `Ty@{…}`: one call of the variants `list`, in order, as `group`, with their `kinds`.
    /// Caller obligation: `group` is `Ty::BARE.with(list).tgix()`, and `kinds` is `branches::<Ty, _>(list)`.
    pub fn variants<Ty: Match>(self, list: &[VIx], kinds: &[(Branch, Branch)], group: TGIx) -> Failable<'a> {
        self.call::<Ty>(group, list, kinds)
    }

    /// Records a message of `kind` over `span`.
    /// Caller obligation: `span` is part of the input given to `new`.
    pub fn message(mut self, span: &'a str, kind: MessageKind, text: &'static str) -> Self {
        self.error.push(Message { span, kind, text });
        self
    }

    /// Pushes the tag of variant `vix` linked before every tag since `base`, so the variant becomes their parent. The
    /// tag holds the running call's `TGIx`, the text since `base`, and whether no message was recorded since `base`.
    /// Caller obligation: `base` is where the running call started.
    fn adopt(mut self, vix: VIx, base: Snapshot<'a>) -> Self {
        let group = self.track.last().expect("peggen: `adopt` runs inside `call`").group;
        let span = &base.input[..base.input.len() - self.input.len()];
        let quiet = self.error.len() == base.error;
        self.stack.push(Tag::Variant(vix, group, span, quiet), base.stack);
        self
    }

    /// One call of `group`: `skip`s past the first old tag `ahead` gives when a quiet call of `group` matched it from
    /// here. Else loop detection, `Mismatch` and a mark when `group` runs at this place after `Ty::space`; or
    /// `choose`, and `grow` if marked, with `kinds`, on a `track` entry. `settle`s at the end.
    /// Caller obligation: `group` is `Ty::BARE.with(list).tgix()`; `kinds` is `branches::<Ty, _>(list)`.
    fn call<Ty: Match>(mut self, group: TGIx, list: &[VIx], kinds: &[(Branch, Branch)]) -> Failable<'a> {
        if let Some(&Tag::Variant(_, old, span, true)) = self.stack.ahead().next()
            && old == group
            && span.as_ptr() == self.input.as_ptr()
        {
            self.stack.skip();
            self.input = &self.input[span.len()..];
            return Failable::Success(self);
        }
        let blank = Ty::space().and_then(|rx| rx.find(self.input))
            .filter(|found| found.start() == 0)
            .map_or(0, |found| found.end());
        let place = self.input.len() - blank;
        let looping = self.track.iter_mut().rev()
            .take_while(|call| call.place == place)
            .find(|call| call.group == group)
            .map(|call| call.found = true)
            .is_some();
        if looping {
            return Failable::Mismatch(self);
        }
        self.track.push(Call { group, place, found: false });
        let start = self.snapshot();
        let done = match self.choose::<Ty>(start, list, kinds) {
            (Failable::Success(m), Some(seed)) if m.track.last().is_some_and(|call| call.found) => {
                m.grow::<Ty>(start, list, kinds, seed)
            }
            (done, _) => done,
        };
        done.amend(|mut m| {
            m.stack.settle();
            m.track.pop();
            m
        })
    }

    /// Tries `Ty::variant(…, None)` for `list` in order from `start`, rewinding after each `Mismatch`; passes over a
    /// variant whose first branch in `kinds` is `Skips`, and marks the running call at one that is `Marks`. The first
    /// `Success` becomes the parent of its match and the seed; a `Failure` goes to `rescue` with no seed; `Fatal`
    /// passes on. `Mismatch` if none matches.
    fn choose<Ty: Match>(
        self, start: Snapshot<'a>, list: &[VIx], kinds: &[(Branch, Branch)],
    ) -> (Failable<'a>, Option<VIx>) {
        let mut m = self;
        for (&vix, &(kind, _)) in list.iter().zip(kinds) {
            match kind {
                Branch::Tries => {}
                Branch::Skips => continue,
                Branch::Marks => {
                    m.track.last_mut().expect("peggen: `choose` runs inside `call`").found = true;
                    continue;
                }
            }
            match Ty::variant(m, vix, None) {
                Failable::Success(m) => {
                    return (Failable::Success(m.adopt(vix, start)), Some(vix));
                }
                Failable::Mismatch(back) => m = back.rewind(start),
                Failable::Failure(back) => return (back.rescue::<Ty>(start, vix), None),
                fatal => return (fatal, None),
            }
        }
        (Failable::Mismatch(m), None)
    }

    /// Grows the match since `start` from variant `seed`: each round tries `Ty::variant(…, Some(seed))` for each
    /// variant of `list` whose seeded branch in `kinds` is `Tries`, in order, and the first that matches and eats
    /// input becomes the parent of everything since `start` and the next seed. Stops at a round with no such variant;
    /// a `Failure` goes to `rescue`; `Fatal` passes on.
    fn grow<Ty: Match>(
        self, start: Snapshot<'a>, list: &[VIx], kinds: &[(Branch, Branch)], seed: VIx,
    ) -> Failable<'a> {
        let mut m = self;
        let mut seed = seed;
        'round: loop {
            let snap = m.snapshot();
            for (&vix, &(_, kind)) in list.iter().zip(kinds) {
                if kind == Branch::Skips {
                    continue;
                }
                match Ty::variant(m, vix, Some(seed)) {
                    Failable::Success(next) if next.input.len() < snap.input.len() => {
                        m = next.adopt(vix, start);
                        seed = vix;
                        continue 'round;
                    }
                    Failable::Success(next) | Failable::Mismatch(next) => m = next.rewind(snap),
                    Failable::Failure(back) => return back.rescue::<Ty>(start, vix),
                    fatal => return fatal,
                }
            }
            return Failable::Success(m);
        }
    }

    /// After variant `vix` failed here: rewinds to `start` and tries `Ty::variant(…, None)` for `Ty::errors(vix)` in
    /// order; the first match becomes the parent of its match. If none matches, `Fatal` with "no match after `%`, and
    /// no `#[error]` variant matched" over the text from `start` to here.
    fn rescue<Ty: Match>(self, start: Snapshot<'a>, vix: VIx) -> Failable<'a> {
        let span = &start.input[..start.input.len() - self.input.len()];
        let mut m = self.rewind(start);
        for &fix in Ty::errors(vix) {
            match Ty::variant(m, fix, None) {
                Failable::Success(m) => return Failable::Success(m.adopt(fix, start)),
                Failable::Mismatch(back) | Failable::Failure(back) | Failable::Fatal(back) => m = back.rewind(start),
            }
        }
        Failable::Fatal(m.message(span, MessageKind::Fatal, "no match after `%`, and no `#[error]` variant matched"))
    }

    /// The current stack length, message count and input.
    fn snapshot(&self) -> Snapshot<'a> {
        Snapshot { stack: self.stack.snapshot(), error: self.error.len(), input: self.input }
    }

    /// Rewinds stack, messages and input to `snap`; the tags since `snap` stay as old ones for `ahead`. Panics if
    /// `snap` holds more tags or messages than the matcher.
    /// Caller obligation: `snap` was taken from this matcher by a method that is still running.
    fn rewind(mut self, snap: Snapshot<'a>) -> Self {
        assert!(
            snap.error <= self.error.len(),
            "peggen: `rewind` got a snapshot from another matcher or from a later point"
        );
        self.stack.rewind(snap.stack);
        self.error.truncate(snap.error);
        self.input = snap.input;
        self
    }
}

impl<'a> Failable<'a> {
    /// Ends phase 1. `Success` with no input left: `Ok` with an `Assembler` over the tags, and the messages.
    /// `Success` with input left, `Mismatch` or `Failure`: `Err` with the messages and a `Fatal` "parsing stops here"
    /// over the input left. `Fatal`: `Err` with the messages.
    pub fn end(self) -> Result<(Assembler<'a>, Vec<Message<'a>>), Vec<Message<'a>>> {
        match self {
            Failable::Success(m) if m.input.is_empty() => {
                Ok((Assembler::new(m.stack.iter().copied().collect()), m.error))
            }
            Failable::Success(m) | Failable::Mismatch(m) | Failable::Failure(m) => {
                let span = m.input;
                Err(m.message(span, MessageKind::Fatal, "parsing stops here").error)
            }
            Failable::Fatal(m) => Err(m.error),
        }
    }

    /// Runs `func` on the matcher and keeps the state.
    fn amend(self, func: impl FnOnce(Matcher<'a>) -> Matcher<'a>) -> Self {
        match self {
            Failable::Success(m) => Failable::Success(func(m)),
            Failable::Mismatch(m) => Failable::Mismatch(func(m)),
            Failable::Failure(m) => Failable::Failure(func(m)),
            Failable::Fatal(m) => Failable::Fatal(func(m)),
        }
    }
}
