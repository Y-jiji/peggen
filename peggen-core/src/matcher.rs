use crate::chain::{self, Chain, Scan};
use crate::memo::{Known, Memo, Rerun, Step};
use crate::{Assembler, Branch, Hotness, Match, Message, MessageKind, Regex, Tag, TGIx, VIx};

/// Phase 1 state. Each method for an element of a flat rule works on it in place and returns `Failable`.
pub struct Matcher<'a> {
    /// Tags so far, parent before children.
    stack: Chain<Tag<'a>>,
    /// Messages, in the order they were recorded.
    error: Vec<Message<'a>>,
    /// The input not yet matched.
    input: &'a str,
    /// Calls of variant groups still running, outermost first; for loop detection. Rewinding leaves it alone.
    track: Vec<Call>,
    /// Hits and decisions, kept across calls and rewinds.
    cache: Memo<'a>,
    /// The input given to `with`; `fill` cuts a hole's rest from it.
    whole: &'a str,
}

/// One running call of a variant group; 32 bytes.
struct Call {
    /// The type and the ordered variants this call tries.
    group: TGIx,
    /// Input left where it started, after `Ty::head`.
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

/// How matching an element ended. The matcher stays with the caller, which can always rewind or go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failable {
    /// Matched; the next element goes on from here.
    Success,
    /// No match before `%`; the choice rewinds and tries the next variant.
    Mismatch,
    /// An element after `%` failed, or a part returned `Failure`; the choice tries the `#[error]` variants after it.
    Failure,
    /// No `#[error]` variant recovered; the parse ends, unless an `#[error]` pattern called it, which makes it
    /// `Mismatch`.
    Fatal,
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
        let cache = Memo::new(input.len(), hot);
        Matcher { stack: Chain::new(), error: Vec::new(), input, track: Vec::new(), cache, whole: input }
    }

    /// The input not yet matched; an `#[error]` variant takes it at its start to find its span.
    pub fn input(&self) -> &'a str {
        self.input
    }

    /// Eats `lit` at the front. `Mismatch` if the input does not start with it.
    pub fn literal(&mut self, lit: &str) -> Failable {
        match self.input.strip_prefix(lit) {
            Some(rest) => {
                self.input = rest;
                Failable::Success
            }
            None => Failable::Mismatch,
        }
    }

    /// Eats what `rx` matches at the front and pushes `Text`, or `skip`s past the first old `Text` that `ahead`
    /// gives when it holds the same text. `Mismatch` if nothing matches there.
    pub fn regex(&mut self, rx: &Regex) -> Failable {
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
                Failable::Success
            }
            _ => Failable::Mismatch,
        }
    }

    /// Eats the spaces `rx` matches at the front; pushes nothing; never misses.
    pub fn skip(&mut self, rx: &Regex) {
        if let Some(end) = rx.find(self.input) {
            self.input = &self.input[end..];
        }
    }

    /// Matches at most `max` items through `items`; an item that misses or eats nothing is rewound and ends them.
    /// Then pushes a `Many` tag, linked before the items. `Failure` and `Fatal` pass on; `Mismatch`, rewound, if
    /// fewer than `min` matched. `sep` and `item` are functions: their addresses name the repetition.
    pub fn repeat(
        &mut self, min: usize, max: usize, sep: fn(&mut Self) -> Failable, item: fn(&mut Self) -> Failable,
    ) -> Failable {
        let start = self.snapshot();
        match self.items(sep, item, false, max) {
            (Failable::Success, count) if count < min => {
                self.rewind(start);
                Failable::Mismatch
            }
            (Failable::Success, count) => {
                self.stack.push(Tag::Many(count), start.stack);
                Failable::Success
            }
            (other, _) => other,
        }
    }

    /// Matches `item` at most `max` times, `sep` before each but the first, or each if `after`; returns the count.
    /// Each item started is a fork. Where no running call started, an item's rest is a key of `TGIx::items(sep,
    /// item)`, `sep` 0 if none leads it: `Memo::skip` may make it a `Hole`; else, ending before `max` offers it to
    /// `Memo::cache`.
    fn items(&mut self, sep: Step<'a>, item: Step<'a>, after: bool, max: usize) -> (Failable, usize) {
        let owners = [TGIx::items(0, item as usize), TGIx::items(sep as usize, item as usize)];
        let mut count = 0;
        let mut marks = Vec::new();
        while count < max {
            self.fork();
            let lead = after || count > 0;
            let (owner, place) = (owners[usize::from(lead)], self.input.len());
            if self.free(place) {
                match self.cache.skip(place, owner) {
                    Some(Known::Takes(len, Rerun::Items(.., done))) if done < max - count => {
                        if done > 0 {
                            self.hole(owner, len);
                        }
                        count += done;
                        break;
                    }
                    _ => {
                        let forks = self.track.last().map_or(0, |call| call.forks);
                        marks.push(Mark { place, forks, error: self.error.len(), index: count });
                    }
                }
            }
            let snap = self.snapshot();
            let step = match lead {
                true => match sep(self) {
                    Failable::Success => item(self),
                    other => other,
                },
                false => item(self),
            };
            match step {
                Failable::Success if self.input.len() < snap.input.len() => count += 1,
                Failable::Success | Failable::Mismatch => {
                    self.rewind(snap);
                    break;
                }
                other => return (other, count),
            }
        }
        if count < max {
            let forks = self.track.last().map_or(0, |call| call.forks);
            for mark in marks {
                if mark.error != self.error.len() {
                    continue;
                }
                let lead = after || mark.index > 0;
                let rerun = Rerun::Items(sep, item, lead, max - mark.index, count - mark.index);
                let known = Known::Takes(mark.place - self.input.len(), rerun);
                self.cache.cache(mark.place, owners[usize::from(lead)], known, forks - mark.forks);
            }
        }
        (Failable::Success, count)
    }

    /// A bare `Ty`: one call of `Ty::PARSE` with `Ty::BRANCHES`, as the `tgix` of `Ty::BARE`.
    pub fn choice<Ty: Match>(&mut self) -> Failable {
        self.call::<Ty>(const { Ty::BARE.tgix() }, Ty::PARSE, Ty::BRANCHES)
    }

    /// `Ty@{…}`: one call of the variants `list`, in order, as `group`, with their `kinds`.
    /// Caller obligation: `group` is `Ty::BARE.with(list).tgix()`, and `kinds` is `branches::<Ty, _>(list)`.
    pub fn variants<Ty: Match>(
        &mut self, list: &'static [VIx], kinds: &'static [(Branch, Branch)], group: TGIx,
    ) -> Failable {
        self.call::<Ty>(group, list, kinds)
    }

    /// Records a message of `kind` over `span`.
    /// Caller obligation: `span` is part of the input given to `new`.
    pub fn message(&mut self, span: &'a str, kind: MessageKind, text: &'static str) {
        self.error.push(Message { span, kind, text });
    }

    /// Ends phase 1. `Success` with no input left: `Ok` with an `Assembler` over the chain after `expand`, and the
    /// messages. Else `Err` with the messages, plus a `Fatal` "parsing stops here" over the input left unless `done`
    /// is `Fatal`. Caller obligation: `done` is what the last element matched here returned. Holding the matcher by
    /// value, it fulfills `expand`'s.
    pub fn end(mut self, done: Failable) -> Result<(Assembler<'a>, Vec<Message<'a>>), Vec<Message<'a>>> {
        match done {
            Failable::Success if self.input.is_empty() => {
                self.expand();
                Ok((Assembler::new(self.stack), self.error))
            }
            Failable::Fatal => Err(self.error),
            _ => {
                let span = self.input;
                self.message(span, MessageKind::Fatal, "parsing stops here");
                Err(self.error)
            }
        }
    }

    /// Pushes the tag of variant `vix` linked before every tag since `base`, so the variant becomes their parent. The
    /// tag holds the running call's `TGIx`, the text since `base`, and whether no message was recorded since `base`.
    /// Caller obligation: `base` is where the running call started.
    fn adopt(&mut self, vix: VIx, base: Snapshot<'a>) {
        let group = self.track.last().expect("peggen: `adopt` runs inside `call`").group;
        let span = &base.input[..base.input.len() - self.input.len()];
        let quiet = self.error.len() == base.error;
        self.stack.push(Tag::Variant(vix, group, span, quiet), base.stack);
    }

    /// One call of `group`: skips `Ty::head`, matches through `trimmed`, then skips `Ty::tail` after `Success`, or
    /// puts the input back where it was after `Mismatch`.
    /// Caller obligation: `group` is `Ty::BARE.with(list).tgix()`; `kinds` is `branches::<Ty, _>(list)`.
    fn call<Ty: Match>(
        &mut self, group: TGIx, list: &'static [VIx], kinds: &'static [(Branch, Branch)],
    ) -> Failable {
        let before = self.input;
        if let Some(rx) = Ty::head() {
            self.skip(rx);
        }
        match self.trimmed::<Ty>(group, list, kinds) {
            Failable::Success => {
                if let Some(rx) = Ty::tail() {
                    self.skip(rx);
                }
                Failable::Success
            }
            Failable::Mismatch => {
                self.input = before;
                Failable::Mismatch
            }
            done => done,
        }
    }

    /// The call after `Ty::head`. It `skip`s a quiet `Variant` or a `Hole` of `group` from here that `ahead` gives
    /// first. Where no running call started here, `Memo::skip` may give `Mismatch` or a `Hole`, and else `run`'s
    /// quiet `Success` or `Mismatch` goes to `Memo::cache`. Elsewhere it just `run`s.
    /// Caller obligation: as `call`.
    fn trimmed<Ty: Match>(
        &mut self, group: TGIx, list: &'static [VIx], kinds: &'static [(Branch, Branch)],
    ) -> Failable {
        let reuse = match self.stack.ahead().next() {
            Some(&Tag::Variant(_, old, span, true)) if old == group && span.as_ptr() == self.input.as_ptr() => {
                Some(span.len())
            }
            Some(&Tag::Hole(old, text)) if old == group && text.as_ptr() == self.input.as_ptr() => Some(text.len()),
            _ => None,
        };
        if let Some(len) = reuse {
            self.stack.skip();
            self.input = &self.input[len..];
            return Failable::Success;
        }
        let place = self.input.len();
        if !self.free(place) {
            return self.run::<Ty>(group, list, kinds).0;
        }
        match self.cache.skip(place, group) {
            Some(Known::Fails) => return Failable::Mismatch,
            Some(Known::Takes(len, Rerun::Group(..))) => {
                self.hole(group, len);
                return Failable::Success;
            }
            _ => {}
        }
        let error = self.error.len();
        match self.run::<Ty>(group, list, kinds) {
            (Failable::Success, forks) if self.error.len() == error => {
                let rerun = Rerun::Group(Self::again::<Ty>, list, kinds);
                self.cache.cache(place, group, Known::Takes(place - self.input.len(), rerun), forks);
                Failable::Success
            }
            (Failable::Mismatch, forks) => {
                self.cache.cache(place, group, Known::Fails, forks);
                Failable::Mismatch
            }
            (done, _) => done,
        }
    }

    /// `call` with no spaces skipped, no reuse and no `Memo`: `run`s here. A `Hole` of `group`, whose text lies
    /// between the call's spaces, runs through it in `end`.
    /// Caller obligation: as `call`.
    fn again<Ty: Match>(
        &mut self, group: TGIx, list: &'static [VIx], kinds: &'static [(Branch, Branch)],
    ) -> Failable {
        self.run::<Ty>(group, list, kinds).0
    }

    /// Loop detection: `Mismatch` and a mark if a call of `group` runs at the input left now. Else `choose`, and
    /// `grow` if marked, with `kinds`, on a `track` entry; at the end it `settle`s and pops the entry, adding its
    /// forks to its caller's. Returns the call's forks too.
    /// Caller obligation: as `call`.
    fn run<Ty: Match>(&mut self, group: TGIx, list: &[VIx], kinds: &[(Branch, Branch)]) -> (Failable, usize) {
        let place = self.input.len();
        let looping = self.track.iter_mut().rev()
            .take_while(|call| call.place == place)
            .find(|call| call.group == group)
            .map(|call| call.found = true)
            .is_some();
        if looping {
            return (Failable::Mismatch, 0);
        }
        self.track.push(Call { group, place, found: false, forks: 0 });
        let start = self.snapshot();
        let done = match self.choose::<Ty>(start, list, kinds) {
            (Failable::Success, Some(seed)) if self.track.last().is_some_and(|call| call.found) => {
                self.grow::<Ty>(start, list, kinds, seed)
            }
            (done, _) => done,
        };
        self.stack.settle();
        let call = self.track.pop().expect("peggen: `run` pops the entry it pushed");
        if let Some(outer) = self.track.last_mut() {
            outer.forks += call.forks;
        }
        (done, call.forks)
    }

    /// Tries `Ty::variant(…, None)` for `list` in order from `start`, rewinding after each `Mismatch`; passes over a
    /// variant whose first branch in `kinds` is `Skips`, and marks the running call at one that is `Marks`. The first
    /// `Success` becomes the parent of its match and the seed; a `Failure` goes to `rescue` with no seed; `Fatal`
    /// passes on. `Mismatch` if none matches.
    fn choose<Ty: Match>(
        &mut self, start: Snapshot<'a>, list: &[VIx], kinds: &[(Branch, Branch)],
    ) -> (Failable, Option<VIx>) {
        for (&vix, &(kind, _)) in list.iter().zip(kinds) {
            match kind {
                Branch::Tries => {}
                Branch::Skips => continue,
                Branch::Marks => {
                    self.track.last_mut().expect("peggen: `choose` runs inside `call`").found = true;
                    continue;
                }
            }
            self.fork();
            match Ty::variant(self, vix, None) {
                Failable::Success => {
                    self.adopt(vix, start);
                    return (Failable::Success, Some(vix));
                }
                Failable::Mismatch => self.rewind(start),
                Failable::Failure => return (self.rescue::<Ty>(start, vix), None),
                Failable::Fatal => return (Failable::Fatal, None),
            }
        }
        (Failable::Mismatch, None)
    }

    /// Grows the match since `start` from variant `seed`: each round tries `Ty::variant(…, Some(seed))` for each
    /// variant of `list` whose seeded branch in `kinds` is `Tries`, in order, and the first that matches and eats
    /// input becomes the parent of everything since `start` and the next seed. Stops at a round with no such variant;
    /// a `Failure` goes to `rescue`; `Fatal` passes on.
    fn grow<Ty: Match>(
        &mut self, start: Snapshot<'a>, list: &[VIx], kinds: &[(Branch, Branch)], seed: VIx,
    ) -> Failable {
        let mut seed = seed;
        'round: loop {
            let snap = self.snapshot();
            for (&vix, &(_, kind)) in list.iter().zip(kinds) {
                if kind == Branch::Skips {
                    continue;
                }
                self.fork();
                match Ty::variant(self, vix, Some(seed)) {
                    Failable::Success if self.input.len() < snap.input.len() => {
                        self.adopt(vix, start);
                        seed = vix;
                        continue 'round;
                    }
                    Failable::Success | Failable::Mismatch => self.rewind(snap),
                    Failable::Failure => return self.rescue::<Ty>(start, vix),
                    Failable::Fatal => return Failable::Fatal,
                }
            }
            return Failable::Success;
        }
    }

    /// After variant `vix` failed here: rewinds to `start` and tries `Ty::variant(…, None)` for `Ty::errors(vix)` in
    /// order; the first match becomes the parent of its match. If none matches, `Fatal` with "no match after `%`, and
    /// no `#[error]` variant matched" over the text from `start` to here.
    fn rescue<Ty: Match>(&mut self, start: Snapshot<'a>, vix: VIx) -> Failable {
        let span = &start.input[..start.input.len() - self.input.len()];
        self.rewind(start);
        for &fix in Ty::errors(vix) {
            self.fork();
            match Ty::variant(self, fix, None) {
                Failable::Success => {
                    self.adopt(fix, start);
                    return Failable::Success;
                }
                Failable::Mismatch | Failable::Failure | Failable::Fatal => self.rewind(start),
            }
        }
        self.message(span, MessageKind::Fatal, "no match after `%`, and no `#[error]` variant matched");
        Failable::Fatal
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
    fn hole(&mut self, owner: TGIx, len: usize) {
        let now = self.stack.snapshot();
        self.stack.push(Tag::Hole(owner, &self.input[..len]), now);
        self.input = &self.input[len..];
    }

    /// Runs the `Hole` of `owner` over `text` again on this matcher, from `text` to the end of `whole`, pushing its
    /// tags at the current point. Panics unless `Memo::skip` gives a `Takes` for it, and the run, with no new
    /// message, eats exactly `text` and, for items, the decided count.
    /// Caller obligation: as `expand`; `Chain::open` gave this hole.
    fn fill(&mut self, owner: TGIx, text: &'a str) {
        let from = (text.as_ptr() as usize).checked_sub(self.whole.as_ptr() as usize);
        let from = from.filter(|&from| from + text.len() <= self.whole.len());
        let rest = &self.whole[from.expect("peggen: a hole's text lies outside the input")..];
        let (error, len) = (self.error.len(), text.len());
        self.input = rest;
        let (done, found, wanted) = match self.cache.skip(rest.len(), owner) {
            Some(Known::Takes(took, Rerun::Group(again, list, kinds))) if took == len => {
                (again(self, owner, list, kinds), 0, 0)
            }
            Some(Known::Takes(took, Rerun::Items(sep, item, after, max, count))) if took == len && count > 0 => {
                let step = match after {
                    true => match sep(self) {
                        Failable::Success => item(self),
                        other => other,
                    },
                    false => item(self),
                };
                match step {
                    Failable::Success if self.input.len() < rest.len() => {
                        let (done, more) = self.items(sep, item, true, max - 1);
                        (done, more + 1, count)
                    }
                    other => (other, 0, count),
                }
            }
            _ => panic!("peggen: a hole has no decision that takes its text"),
        };
        let same = self.error.len() == error && rest.len() - self.input.len() == len && found == wanted;
        assert!(done == Failable::Success && same, "peggen: a hole ran again to another result");
    }

    /// If `Memo::everskip`, replaces each `Hole` in reading order with the tags `fill` pushes in its place, through
    /// `Chain::open` and `Chain::close`, holes among those tags included, in one walk. Fulfills `Chain::open`'s
    /// obligation: it closes each gap before the next `open`. Caller obligation: no call runs.
    fn expand(&mut self) {
        if !self.cache.everskip() {
            return;
        }
        let mut from = Scan::FRONT;
        while let Some((tag, gap)) = self.stack.open(from, |tag| matches!(tag, Tag::Hole(..))) {
            let Tag::Hole(owner, text) = tag else {
                unreachable!("peggen: `Chain::open` gave a tag that is not a `Hole`");
            };
            self.fill(owner, text);
            from = self.stack.close(gap);
        }
    }

    /// The current stack length, message count and input.
    fn snapshot(&self) -> Snapshot<'a> {
        Snapshot { stack: self.stack.snapshot(), error: self.error.len(), input: self.input }
    }

    /// Rewinds stack, messages and input to `snap`; the tags since `snap` stay as old ones for `ahead`. Panics if
    /// `snap` holds more tags or messages than the matcher.
    /// Caller obligation: `snap` was taken from this matcher by a method that is still running.
    fn rewind(&mut self, snap: Snapshot<'a>) {
        assert!(
            snap.error <= self.error.len(),
            "peggen: `rewind` got a snapshot from another matcher or from a later point"
        );
        self.stack.rewind(snap.stack);
        self.error.truncate(snap.error);
        self.input = snap.input;
    }
}
