use crate::chain::{self, Chain};
use crate::memo::{Known, Memo, Rerun, Step};
use crate::{Assembler, Branch, Hotness, Match, Message, MessageKind, Regex, Tag, TGIx, VIx};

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
    /// Hits and decisions, kept across calls and rewinds; boxed, so moving a matcher stays cheap.
    cache: Box<Memo<'a>>,
}

/// One running call of a variant group; 32 bytes.
struct Call {
    /// The type and the ordered variants this call tries.
    group: TGIx,
    /// Input left where it started, measured after the type's spaces.
    place: usize,
    /// A call of the same group started at the same position inside it, so it grows after the first match.
    found: bool,
    /// Forks so far, those of its ended inner calls included: a fork is a variant tried or an item started.
    forks: usize,
}

/// A repetition item where no running call started, kept by `items` until the loop ends: the input left at it, the
/// running call's forks, the message count, and the items before it.
struct Mark {
    place: usize,
    forks: usize,
    error: usize,
    index: usize,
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
    /// `with` and `Hotness::default()`.
    pub fn new(input: &'a str) -> Self {
        Matcher::with(input, Hotness::default())
    }

    /// Starts at the front of `input` with no tags, no messages, and nothing remembered; keeps decisions by `hot`.
    pub fn with(input: &'a str, hot: Hotness) -> Self {
        let cache = Box::new(Memo::new(input.len(), hot));
        Matcher { stack: Chain::new(), error: Vec::new(), input, track: Vec::new(), cache }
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
    /// gives when it holds the same text. `Mismatch` if nothing matches there.
    pub fn regex(mut self, rx: &Regex) -> Failable<'a> {
        match rx.find(self.input) {
            Some(end) => {
                let (text, rest) = self.input.split_at(end);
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
        if let Some(end) = rx.find(self.input) {
            self.input = &self.input[end..];
        }
        self
    }

    /// Matches at most `max` items through `items`; an item that misses or eats nothing is rewound and ends them.
    /// Then pushes a `Many` tag, linked before the items. `Failure` and `Fatal` pass on; `Mismatch`, rewound, if
    /// fewer than `min` matched. `sep` and `item` are functions: their addresses name the repetition.
    pub fn repeat(
        self, min: usize, max: usize, sep: fn(Self) -> Failable<'a>, item: fn(Self) -> Failable<'a>,
    ) -> Failable<'a> {
        let start = self.snapshot();
        match self.items(sep, item, false, max) {
            (Failable::Success(m), count) if count < min => Failable::Mismatch(m.rewind(start)),
            (Failable::Success(mut m), count) => {
                m.stack.push(Tag::Many(count), start.stack);
                Failable::Success(m)
            }
            (other, _) => other,
        }
    }

    /// Matches `item` at most `max` times, `sep` before each but the first, or each if `after`; returns the count.
    /// Each item started is a fork. Where no running call started, an item's rest is a key of `TGIx::items(sep,
    /// item)`, `sep` 0 if none leads it: `Memo::skip` may make it a `Hole`; else, ending before `max` offers it to
    /// `Memo::cache`.
    fn items(self, sep: Step<'a>, item: Step<'a>, after: bool, max: usize) -> (Failable<'a>, usize) {
        let owners = [TGIx::items(0, item as usize), TGIx::items(sep as usize, item as usize)];
        let mut m = self;
        let mut count = 0;
        let mut marks = Vec::new();
        while count < max {
            m.fork();
            let lead = after || count > 0;
            let (owner, place) = (owners[usize::from(lead)], m.input.len());
            if m.free(place) {
                match m.cache.skip(place, owner) {
                    Some(Known::Takes(len, Rerun::Items(.., done))) if done < max - count => {
                        if done > 0 {
                            m = m.hole(owner, len);
                        }
                        count += done;
                        break;
                    }
                    _ => {
                        let forks = m.track.last().map_or(0, |call| call.forks);
                        marks.push(Mark { place, forks, error: m.error.len(), index: count });
                    }
                }
            }
            let snap = m.snapshot();
            let step = match lead {
                true => match sep(m) {
                    Failable::Success(m) => item(m),
                    other => other,
                },
                false => item(m),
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
                other => return (other, count),
            }
        }
        if count < max {
            let forks = m.track.last().map_or(0, |call| call.forks);
            for mark in marks {
                if mark.error != m.error.len() {
                    continue;
                }
                let lead = after || mark.index > 0;
                let rerun = Rerun::Items(sep, item, lead, max - mark.index, count - mark.index);
                let known = Known::Takes(mark.place - m.input.len(), rerun);
                m.cache.cache(mark.place, owners[usize::from(lead)], known, forks - mark.forks);
            }
        }
        (Failable::Success(m), count)
    }

    /// A bare `Ty`: one call of `Ty::PARSE` with `Ty::BRANCHES`, as the `tgix` of `Ty::BARE`.
    pub fn choice<Ty: Match>(self) -> Failable<'a> {
        self.call::<Ty>(const { Ty::BARE.tgix() }, Ty::PARSE, Ty::BRANCHES)
    }

    /// `Ty@{…}`: one call of the variants `list`, in order, as `group`, with their `kinds`.
    /// Caller obligation: `group` is `Ty::BARE.with(list).tgix()`, and `kinds` is `branches::<Ty, _>(list)`.
    pub fn variants<Ty: Match>(
        self, list: &'static [VIx], kinds: &'static [(Branch, Branch)], group: TGIx,
    ) -> Failable<'a> {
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

    /// One call of `group`. It `skip`s a quiet `Variant` or a `Hole` of `group` from here that `ahead` gives first.
    /// Where no running call started at its place after `Ty::space`, `Memo::skip` may give `Mismatch` or a `Hole`,
    /// and else `run`'s quiet `Success` or `Mismatch` goes to `Memo::cache`. Elsewhere it just `run`s.
    /// Caller obligation: `group` is `Ty::BARE.with(list).tgix()`; `kinds` is `branches::<Ty, _>(list)`.
    fn call<Ty: Match>(
        mut self, group: TGIx, list: &'static [VIx], kinds: &'static [(Branch, Branch)],
    ) -> Failable<'a> {
        let reuse = match self.stack.ahead().next() {
            Some(&Tag::Variant(_, old, span, true)) if old == group && span.as_ptr() == self.input.as_ptr() => {
                Some(span.len())
            }
            Some(&Tag::Hole(old, rest, len)) if old == group && rest.as_ptr() == self.input.as_ptr() => Some(len),
            _ => None,
        };
        if let Some(len) = reuse {
            self.stack.skip();
            self.input = &self.input[len..];
            return Failable::Success(self);
        }
        let blank = Ty::space().and_then(|rx| rx.find(self.input)).unwrap_or(0);
        let place = self.input.len() - blank;
        if !self.free(place) {
            return self.run::<Ty>(group, place, list, kinds).0;
        }
        let pos = self.input.len();
        match self.cache.skip(pos, group) {
            Some(Known::Fails) => return Failable::Mismatch(self),
            Some(Known::Takes(len, Rerun::Group(..))) => return Failable::Success(self.hole(group, len)),
            _ => {}
        }
        let error = self.error.len();
        match self.run::<Ty>(group, place, list, kinds) {
            (Failable::Success(mut m), forks) if m.error.len() == error => {
                let rerun = Rerun::Group(Self::again::<Ty>, list, kinds);
                m.cache.cache(pos, group, Known::Takes(pos - m.input.len(), rerun), forks);
                Failable::Success(m)
            }
            (Failable::Mismatch(mut m), forks) => {
                m.cache.cache(pos, group, Known::Fails, forks);
                Failable::Mismatch(m)
            }
            (done, _) => done,
        }
    }

    /// `call` with neither reuse nor `Memo`: finds the place after `Ty::space`, then `run`s. A `Hole` of `group` runs
    /// through it in `end`.
    /// Caller obligation: as `call`.
    fn again<Ty: Match>(
        self, group: TGIx, list: &'static [VIx], kinds: &'static [(Branch, Branch)],
    ) -> Failable<'a> {
        let blank = Ty::space().and_then(|rx| rx.find(self.input)).unwrap_or(0);
        let place = self.input.len() - blank;
        self.run::<Ty>(group, place, list, kinds).0
    }

    /// Loop detection: `Mismatch` and a mark if a call of `group` runs at `place`. Else `choose`, and `grow` if
    /// marked, with `kinds`, on a `track` entry; at the end it `settle`s and pops the entry, adding its forks to its
    /// caller's. Returns the call's forks too.
    /// Caller obligation: as `call`; `place` is the input left after `Ty::space`.
    fn run<Ty: Match>(
        mut self, group: TGIx, place: usize, list: &[VIx], kinds: &[(Branch, Branch)],
    ) -> (Failable<'a>, usize) {
        let looping = self.track.iter_mut().rev()
            .take_while(|call| call.place == place)
            .find(|call| call.group == group)
            .map(|call| call.found = true)
            .is_some();
        if looping {
            return (Failable::Mismatch(self), 0);
        }
        self.track.push(Call { group, place, found: false, forks: 0 });
        let start = self.snapshot();
        let done = match self.choose::<Ty>(start, list, kinds) {
            (Failable::Success(m), Some(seed)) if m.track.last().is_some_and(|call| call.found) => {
                m.grow::<Ty>(start, list, kinds, seed)
            }
            (done, _) => done,
        };
        let mut forks = 0;
        let done = done.amend(|mut m| {
            m.stack.settle();
            let call = m.track.pop().expect("peggen: `run` pops the entry it pushed");
            if let Some(outer) = m.track.last_mut() {
                outer.forks += call.forks;
            }
            forks = call.forks;
            m
        });
        (done, forks)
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
            m.fork();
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
                m.fork();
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
            m.fork();
            match Ty::variant(m, fix, None) {
                Failable::Success(m) => return Failable::Success(m.adopt(fix, start)),
                Failable::Mismatch(back) | Failable::Failure(back) | Failable::Fatal(back) => m = back.rewind(start),
            }
        }
        Failable::Fatal(m.message(span, MessageKind::Fatal, "no match after `%`, and no `#[error]` variant matched"))
    }

    /// Counts one fork on the running call; nothing when no call runs.
    fn fork(&mut self) {
        if let Some(call) = self.track.last_mut() {
            call.forks += 1;
        }
    }

    /// Whether every running call started before `place`, so loop detection here cannot reach one: it looks back
    /// from the last running call only while the calls start at its place, so the last one decides.
    fn free(&self, place: usize) -> bool {
        self.track.last().is_none_or(|call| call.place > place)
    }

    /// Pushes a `Hole` of `owner` over the next `len` bytes, and eats them.
    fn hole(mut self, owner: TGIx, len: usize) -> Self {
        let now = self.stack.snapshot();
        self.stack.push(Tag::Hole(owner, self.input, len), now);
        self.input = &self.input[len..];
        self
    }

    /// Runs the `Hole` of `owner` over `len` bytes of `rest` again, on a matcher of its own over `rest` with `cache`;
    /// returns its tags in reading order and `cache`. Panics unless `Memo::skip` gives a `Takes` for it, and the run,
    /// with no message, eats exactly `len` bytes and, for items, the decided count.
    fn fill(cache: Box<Memo<'a>>, owner: TGIx, rest: &'a str, len: usize) -> (Vec<Tag<'a>>, Box<Memo<'a>>) {
        let mut m = Matcher { stack: Chain::new(), error: Vec::new(), input: rest, track: Vec::new(), cache };
        let (done, found, wanted) = match m.cache.skip(rest.len(), owner) {
            Some(Known::Takes(took, Rerun::Group(again, list, kinds))) if took == len => {
                (again(m, owner, list, kinds), 0, 0)
            }
            Some(Known::Takes(took, Rerun::Items(sep, item, after, max, count))) if took == len && count > 0 => {
                let step = match after {
                    true => match sep(m) {
                        Failable::Success(m) => item(m),
                        other => other,
                    },
                    false => item(m),
                };
                match step {
                    Failable::Success(m) if m.input.len() < rest.len() => {
                        let (done, more) = m.items(sep, item, true, max - 1);
                        (done, more + 1, count)
                    }
                    other => (other, 0, count),
                }
            }
            _ => panic!("peggen: a hole has no decision that takes its text"),
        };
        match done {
            Failable::Success(m) if m.error.is_empty() && rest.len() - m.input.len() == len && found == wanted => {
                (m.stack.iter().copied().collect(), m.cache)
            }
            _ => panic!("peggen: a hole ran again to another result"),
        }
    }

    /// Its tags in reading order, each `Hole` replaced by its tags from `fill`, whose holes are replaced in turn
    /// (one list of pending tags per open hole, no recursion), and its messages.
    fn expand(self) -> (Vec<Tag<'a>>, Vec<Message<'a>>) {
        let Matcher { stack, error, mut cache, .. } = self;
        let mut tags = Vec::new();
        let mut pending = vec![stack.iter().copied().collect::<Vec<_>>().into_iter()];
        while let Some(top) = pending.last_mut() {
            match top.next() {
                Some(Tag::Hole(owner, rest, len)) => {
                    let (inner, back) = Self::fill(cache, owner, rest, len);
                    cache = back;
                    pending.push(inner.into_iter());
                }
                Some(tag) => tags.push(tag),
                None => {
                    pending.pop();
                }
            }
        }
        (tags, error)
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
    /// Ends phase 1. `Success` with no input left: `Ok` with an `Assembler` over the tags from `Matcher::expand`,
    /// and the messages.
    /// `Success` with input left, `Mismatch` or `Failure`: `Err` with the messages and a `Fatal` "parsing stops here"
    /// over the input left. `Fatal`: `Err` with the messages.
    pub fn end(self) -> Result<(Assembler<'a>, Vec<Message<'a>>), Vec<Message<'a>>> {
        match self {
            Failable::Success(m) if m.input.is_empty() => {
                let (tags, error) = m.expand();
                Ok((Assembler::new(tags), error))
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
