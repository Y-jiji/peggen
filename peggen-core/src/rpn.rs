use alloc::vec::Vec;

/// **NONODE** the index of no value, past either end of the list; a value's index is its place in push order
const SENTINEL: usize = usize::MAX;

/// **RPNWriter** an ordered tree of segments whose leaves are values, read depth first, left to right: in RPN; the
/// open segments form a path from the root, and only the innermost one takes new children
/// - `V` the value type
/// - `node` every stored value, in store order; each one is in the list or in a live stash, so no slot is wasted
/// - `last` the last value in the list, or none
/// - `span` the open segments, outermost first
/// - `seal` how many open segments are sealed: one sealed, and each opened in it; while above 0, nothing is stored
/// - `held` each live stash, oldest first; the newest ends first, with `settle`
/// - `tied` per stash in the list, its place in `held`, in attach order; a reset cuts it back to the segment's `mark`
pub(crate) struct RPNWriter<V> {
    node: Vec<RPNNode<V>>,
    last: usize,
    span: Vec<RPNSegment>,
    seal: usize,
    held: Vec<RPNHold>,
    tied: Vec<usize>,
}

/// **RPNNode** a stored value
/// - `V` the value type
/// - `prv` the value before it in the list, or none at the front
/// - `val` the value
struct RPNNode<V> {
    prv: usize,
    val: V,
}

/// **RPNSegment** an open segment: the stretch of the list between two neighbouring values that its children fill
/// - `size` how many values were stored when it was opened
/// - `prev` the value just before it in list order, or none at the front
/// - `next` the value just after it in list order, or none at the end; pushes go right before it
/// - `head` its first value in list order, or none while it is empty
/// - `mark` how many entries `tied` had when it was opened
/// - `stow` the place in `held` of the stash it made, or none
struct RPNSegment {
    size: usize,
    prev: usize,
    next: usize,
    head: usize,
    mark: usize,
    stow: usize,
}

/// **RPNHold** one live stash: the values `stash` took out of its origin, still linked first to last
/// - `head` its first value, or none if it took none
/// - `tail` its last value
/// - `base` how many values `node` held when it was made: its own values are those its origin stored before
/// - `from` its origin's place in `span`
/// - `host` the place in `held` of the stash whose values hold it, or none; `attach` copies a held stash
/// - `seat` its entry in `tied` while it is in the list, or none
struct RPNHold {
    head: usize,
    tail: usize,
    base: usize,
    from: usize,
    host: usize,
    seat: usize,
}

/// **RPNToken** what one `open` gives and its `close` takes; with debug assertions, dropping it panics
/// - `0` nothing; private, so only `open` makes one
#[must_use = "pass the token of an `open` to its `close`"]
pub(crate) struct RPNToken(());

#[cfg(debug_assertions)]
impl Drop for RPNToken {
    /// **drop** panics, as each token goes to `close`, which forgets it
    fn drop(&mut self) {
        panic!("peggen: an `RPNWriter::open` has no `close`");
    }
}

/// **RPNStash** what `stash` gives, `attach` borrows and `settle` takes; with debug assertions, dropping it panics
/// - `0` its place in `held`, or none if it was made while sealed
#[must_use = "pass the stash to `settle`"]
pub(crate) struct RPNStash(usize);

#[cfg(debug_assertions)]
impl Drop for RPNStash {
    /// **drop** panics, as each stash goes to `settle`, which forgets it
    fn drop(&mut self) {
        panic!("peggen: an `RPNWriter::stash` has no `settle`");
    }
}

impl<V: Copy> RPNWriter<V> {
    /// **new** makes an empty list
    /// - `@return` a list with no value, whose outermost segment spans all of it; nothing is sealed
    pub(crate) fn new() -> Self {
        let root = RPNSegment { size: 0, prev: SENTINEL, next: SENTINEL, head: SENTINEL, mark: 0, stow: SENTINEL };
        let (span, held, tied) = (Vec::from([root]), Vec::new(), Vec::new());
        RPNWriter { node: Vec::new(), last: SENTINEL, span, seal: 0, held, tied }
    }

    /// **finalize** ends inserting; panics unless only the outermost segment is open, nothing is sealed, and no stash
    /// is live
    /// - `@return` a reader of the values from last to first
    pub(crate) fn finalize(self) -> RPNReader<V> {
        let done = self.span.len() == 1 && self.seal == 0 && self.held.is_empty();
        assert!(done, "peggen: `RPNWriter::finalize` found a segment still open or a stash still live");
        RPNReader { node: self.node, next: self.last }
    }

    /// **push** inserts `v` at the end of the innermost segment; drops it while sealed; panics if it made a stash
    /// - `v` the value
    pub(crate) fn push(&mut self, v: V) {
        if self.seal > 0 {
            return;
        }
        let stored = self.node.len();
        let [.., seg] = &mut self.span[..] else { unreachable!("peggen: the outermost segment never closes") };
        assert!(seg.stow == SENTINEL, "peggen: `RPNWriter::push` found a segment that made a stash");
        let link = match seg.next {
            SENTINEL => &mut self.last,
            next => &mut self.node[next].prv,
        };
        let prv = core::mem::replace(link, stored);
        self.node.push(RPNNode { prv, val: v });
        if seg.head == SENTINEL {
            seg.head = stored;
        }
    }

    /// **open** opens an empty segment at the end of the innermost one, and it becomes the innermost
    /// - `seal` whether to seal it: then it, and each segment opened in it, takes no value and is only counted
    /// - `@return` the token its `close` takes
    pub(crate) fn open(&mut self, seal: bool) -> RPNToken {
        if self.seal > 0 || seal {
            self.seal += 1;
            return RPNToken(());
        }
        let [.., seg] = &self.span[..] else { unreachable!("peggen: the outermost segment never closes") };
        let (size, next) = (self.node.len(), seg.next);
        let prev = match next {
            SENTINEL => self.last,
            next => self.node[next].prv,
        };
        self.span.push(RPNSegment { size, prev, next, head: SENTINEL, mark: self.tied.len(), stow: SENTINEL });
        RPNToken(())
    }

    /// **reset** discards the innermost segment's values and detaches its stashes, leaving it open for another
    /// attempt. A sealed segment has nothing to undo. Panics if the segment made a stash.
    pub(crate) fn reset(&mut self) {
        if self.seal > 0 {
            return;
        }
        let [.., seg] = &mut self.span[..] else { unreachable!("peggen: the outermost segment never closes") };
        assert!(seg.stow == SENTINEL, "peggen: cannot reset a stash's origin");
        if self.node.len() == seg.size && self.tied.len() == seg.mark {
            return;
        }
        for &each in &self.tied[seg.mark..] {
            self.held[each].seat = SENTINEL;
        }
        self.tied.truncate(seg.mark);
        self.node.truncate(seg.size);
        match seg.next {
            SENTINEL => self.last = seg.prev,
            next => self.node[next].prv = seg.prev,
        }
        seg.head = SENTINEL;
    }

    /// **close** closes the innermost segment; panics if only the outermost one is open, if it made a stash, or if
    /// it sits right inside one that did, as `settle` closes it
    /// - `token` what its `open` gave; `close` forgets it before any check that can panic
    /// - `reset` whether its values go, and each stash attached in it is unlinked; else they stay, in the segment
    ///   around it; true to end a seal, else it panics
    pub(crate) fn close(&mut self, token: RPNToken, reset: bool) {
        core::mem::forget(token);
        if self.seal > 0 {
            assert!(self.seal > 1 || reset, "peggen: `RPNWriter::close` ends a seal only with a reset");
            self.seal -= 1;
            return;
        }
        assert!(self.span.len() > 1, "peggen: `RPNWriter::close` found no segment to close");
        let RPNSegment { next, head, stow, .. } = self.span[self.span.len() - 1];
        assert!(stow == SENTINEL, "peggen: `RPNWriter::close` found a segment that made a stash; `settle` closes it");
        let inner = self.span[self.span.len() - 2].stow == SENTINEL;
        assert!(inner, "peggen: `RPNWriter::close` found it right inside a stash's origin; `settle` closes it");
        if reset {
            self.reset();
        } else {
            let [.., outer, _] = &mut self.span[..] else { unreachable!("peggen: two segments are open") };
            if head != SENTINEL && (outer.head == SENTINEL || next == outer.head) {
                outer.head = head;
            }
        }
        self.span.pop();
    }

    /// **rewind** moves the empty innermost segment to the front of the one around it; else it panics; not if sealed
    pub(crate) fn rewind(&mut self) {
        if self.seal > 0 {
            return;
        }
        let [.., outer, seg] = &mut self.span[..] else {
            panic!("peggen: `RPNWriter::rewind` found no segment to move")
        };
        assert!(seg.head == SENTINEL, "peggen: `RPNWriter::rewind` found values in the segment");
        assert!(seg.stow == SENTINEL, "peggen: `RPNWriter::rewind` found a segment that made a stash");
        if outer.head != SENTINEL {
            (seg.prev, seg.next) = (outer.prev, outer.head);
        }
    }

    /// **stash** moves the innermost segment's children out of the list, into a new stash; the segment stays open and
    /// empty, and closes only through `settle`; each stash among those children is now held by the new one
    /// - `token` what the innermost segment's `open` gave; panics on the outermost segment or one that made a stash
    /// - `@return` the stash; while sealed, one that holds nothing
    pub(crate) fn stash(&mut self, token: RPNToken) -> RPNStash {
        core::mem::forget(token);
        if self.seal > 0 {
            return RPNStash(SENTINEL);
        }
        let from = self.span.len() - 1;
        assert!(from > 0, "peggen: `RPNWriter::stash` found only the outermost segment");
        let RPNSegment { prev, next, head, mark, stow, .. } = self.span[from];
        assert!(stow == SENTINEL, "peggen: `RPNWriter::stash` found a segment that made a stash");
        let (id, mut tail) = (self.held.len(), SENTINEL);
        if head != SENTINEL {
            let edge = match next {
                SENTINEL => &mut self.last,
                next => &mut self.node[next].prv,
            };
            tail = core::mem::replace(edge, prev);
        }
        for &each in &self.tied[mark..] {
            (self.held[each].host, self.held[each].seat) = (id, SENTINEL);
        }
        self.tied.truncate(mark);
        let base = self.node.len();
        self.held.push(RPNHold { head, tail, base, from, host: SENTINEL, seat: SENTINEL });
        (self.span[from].head, self.span[from].stow) = (SENTINEL, id);
        RPNStash(id)
    }

    /// **attach** links `stash` at the end of the innermost segment, as if its values were pushed there one by one;
    /// a reset of that segment unlinks it, whole; if another stash holds it, pushes a copy of its values; nothing
    /// while sealed
    /// - `stash` the stash; panics if it is in the list, or if the innermost segment is not inside its origin or
    ///   made a stash
    pub(crate) fn attach(&mut self, stash: &RPNStash) {
        let id = stash.0;
        if id == SENTINEL {
            assert!(self.seal > 0, "peggen: `RPNWriter::attach` got a stash made while sealed, outside the seal");
            return;
        }
        let RPNHold { head, tail, from, seat, host, .. } = self.held[id];
        assert!(seat == SENTINEL, "peggen: `RPNWriter::attach` got a stash already in the list");
        if self.seal > 0 {
            return;
        }
        assert!(self.span.len() - 1 > from, "peggen: `RPNWriter::attach` wants a segment inside the stash's origin");
        let stow = self.span[self.span.len() - 1].stow;
        assert!(stow == SENTINEL, "peggen: `RPNWriter::attach` found a segment that made a stash");
        if host != SENTINEL {
            // [1] held: a copy
            let (mut each, mut vals) = (tail, Vec::new());
            while head != SENTINEL {
                vals.push(self.node[each].val);
                if each == head {
                    break;
                }
                each = self.node[each].prv;
            }
            vals.into_iter().rev().for_each(|v| self.push(v));
            return;
        }
        if head != SENTINEL {
            let [.., seg] = &mut self.span[..] else { unreachable!("peggen: the outermost segment never closes") };
            let edge = match seg.next {
                SENTINEL => &mut self.last,
                next => &mut self.node[next].prv,
            };
            self.node[head].prv = core::mem::replace(edge, tail);
            if seg.head == SENTINEL {
                seg.head = head;
            }
        }
        self.held[id].seat = self.tied.len();
        self.tied.push(id);
    }

    /// **settle** closes the innermost segment, which must sit right inside `stash`'s origin, and ends `stash`
    /// - `token` what the innermost segment's `open` gave
    /// - `stash` the origin's stash
    /// - `grew` whether to keep the segment's children in the origin, with `stash` if it is among them, else freeing
    ///   `stash`'s own values and moving each later value down; if not, drop them and put `stash`'s children back
    /// - `@return` the origin's token, for its `close`
    /// SHAME(TALLFUNC)
    pub(crate) fn settle(&mut self, token: RPNToken, stash: RPNStash, grew: bool) -> RPNToken {
        let id = stash.0;
        core::mem::forget((token, stash));
        if self.seal > 0 {
            assert!(id == SENTINEL, "peggen: `RPNWriter::settle` found its segment sealed, not the stash's origin");
            self.seal -= 1;
            return RPNToken(());
        }
        let (depth, origin) = (self.span.len() - 1, self.span.len().saturating_sub(2));
        let fits = depth >= 2 && self.span[origin].stow == id && self.span[depth].stow == SENTINEL;
        assert!(fits, "peggen: `RPNWriter::settle` wants its segment right inside the stash's origin");
        let RPNHold { head, tail, base, seat, .. } = self.held[id];
        let RPNSegment { next, head: top, .. } = self.span[depth];
        let inside = grew && seat != SENTINEL;
        if !grew {
            self.reset();
        }
        self.span.pop();
        let outer = &mut self.span[origin];
        if grew && top != SENTINEL && (outer.head == SENTINEL || next == outer.head) {
            outer.head = top;
        }
        if grew && inside {
            // [1] kept, with the stash
            self.tied.remove(seat);
            for &each in &self.tied[seat..] {
                self.held[each].seat -= 1;
            }
        } else if grew {
            // [2] kept; the stash's own values freed
            let (from, gap) = (self.span[origin].size, base - self.span[origin].size);
            let shift = |index: usize| if index != SENTINEL && index >= base { index - gap } else { index };
            self.node.drain(from..base);
            for each in &mut self.node[from..] {
                each.prv = shift(each.prv);
            }
            // [3] each older value linked to a moved one, once
            let mut older: Vec<usize> = self.held[..id].iter().map(|hold| hold.head).chain([next]).collect();
            older.retain(|&each| each != SENTINEL && each < from);
            older.sort_unstable();
            older.dedup();
            for each in older {
                self.node[each].prv = shift(self.node[each].prv);
            }
            if next == SENTINEL {
                self.last = shift(self.last);
            }
            for hold in &mut self.held[..id] {
                (hold.head, hold.tail) = (shift(hold.head), shift(hold.tail));
            }
            for seg in &mut self.span {
                (seg.prev, seg.next, seg.head) = (shift(seg.prev), shift(seg.next), shift(seg.head));
            }
        }
        if !grew && head != SENTINEL {
            // [4] the stash back in
            let outer = &mut self.span[origin];
            let edge = match outer.next {
                SENTINEL => &mut self.last,
                next => &mut self.node[next].prv,
            };
            self.node[head].prv = core::mem::replace(edge, tail);
            outer.head = head;
        }
        // [5] stashes it held
        for each in 0..id {
            if self.held[each].host == id {
                self.held[each].host = SENTINEL;
                if (inside || !grew) && self.held[each].seat == SENTINEL {
                    self.held[each].seat = self.tied.len();
                    self.tied.push(each);
                }
            }
        }
        self.held.pop();
        self.span[origin].stow = SENTINEL;
        RPNToken(())
    }
}

/// **RPNReader** the values of a finished list, read from the last to the first
/// - `V` the value type
/// - `node` every stored value, in push order, each linking to the value before it in the list
/// - `next` the value to give next, or none when done
pub(crate) struct RPNReader<V> {
    node: Vec<RPNNode<V>>,
    next: usize,
}

impl<V: Copy> Iterator for RPNReader<V> {
    type Item = V;

    /// **next** gives the next value, from the last toward the first
    /// - `@return` the value, or none after the first
    fn next(&mut self) -> Option<V> {
        let node = self.node.get(self.next)?;
        self.next = node.prv;
        Some(node.val)
    }
}

#[cfg(test)]
mod correct {
    use super::{RPNStash, RPNToken, RPNWriter};
    use alloc::vec::Vec;

    /// **Run** one step of a fuzzed run
    /// - `Leaf` a value pushed
    /// - `Many` a repetition, each item a run
    /// - `Fail` a run pushed, then undone
    /// - `Skip` a run pushed in a sealed segment, closed with a reset, which leaves nothing
    enum Run {
        Leaf(u32),
        Many(Vec<Vec<Run>>),
        Fail(Vec<Run>),
        Skip(Vec<Run>),
    }

    /// **roll** draws a pseudo-random number
    /// - `seed` the generator state
    /// - `n` the bound
    /// - `@return` a number below `n`
    fn roll(seed: &mut u64, n: u64) -> u64 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        *seed % n
    }

    /// **build** draws a random run
    /// - `seed` the generator state
    /// - `depth` how deep the run is nested; past 3, only values
    /// - `@return` the run
    fn build(seed: &mut u64, depth: u32) -> Vec<Run> {
        (0..roll(seed, 4)).map(|_| match roll(seed, 10) {
            _ if depth > 3 => Run::Leaf(roll(seed, 9) as u32),
            0..5 => Run::Leaf(roll(seed, 9) as u32),
            5..8 => Run::Many((0..roll(seed, 5)).map(|_| build(seed, depth + 1)).collect()),
            8 => Run::Fail(build(seed, depth + 1)),
            _ => Run::Skip(build(seed, depth + 1)),
        }).collect()
    }

    /// **expect** the values `run` should leave, read from the last
    /// - `run` the run; a repetition of `n` items reads `1000 + n`, then its items from the first
    /// - `out` takes the values
    fn expect(run: &[Run], out: &mut Vec<u32>) {
        for elem in run.iter().rev() {
            match elem {
                Run::Leaf(v) => out.push(*v),
                Run::Many(items) => {
                    out.push(1000 + items.len() as u32);
                    items.iter().for_each(|item| expect(item, out));
                }
                Run::Fail(_) | Run::Skip(_) => {}
            }
        }
    }

    /// **play** pushes `run` as a parser would
    /// - `list` the list
    /// - `run` the run; a repetition of `n` items: each item in front of the one before, then `1000 + n`
    /// - `seed` adds a random attempt, undone, before some items
    fn play(list: &mut RPNWriter<u32>, run: &[Run], seed: &mut u64) {
        for elem in run {
            match elem {
                Run::Leaf(v) => list.push(*v),
                Run::Fail(inner) => {
                    let token = list.open(false);
                    play(list, inner, seed);
                    list.close(token, true);
                }
                Run::Skip(inner) => {
                    let token = list.open(true);
                    play(list, inner, seed);
                    list.close(token, true);
                }
                Run::Many(items) => {
                    let whole = list.open(false);
                    for item in items {
                        let round = list.open(false);
                        list.rewind();
                        if roll(seed, 3) == 0 {
                            play(list, &build(seed, 3), seed);
                            list.reset();
                        }
                        play(list, item, seed);
                        list.close(round, false);
                    }
                    list.close(whole, false);
                    list.push(1000 + items.len() as u32);
                }
            }
        }
    }

    /// **unsealed** closing a seal without a reset panics
    #[test]
    #[should_panic]
    fn unsealed() {
        let mut list = RPNWriter::<u32>::new();
        let token = list.open(true);
        list.close(token, false);
    }

    /// **dropped** dropping a token, not closing it, panics with debug assertions
    #[cfg(debug_assertions)]
    #[test]
    #[should_panic]
    fn dropped() {
        let mut list = RPNWriter::<u32>::new();
        let _token = list.open(false);
    }

    /// **stream** for 20000 random runs, the reader gives the values each run should leave
    #[test]
    fn stream() {
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        for _ in 0..20000 {
            let run = build(&mut seed, 0);
            let mut list = RPNWriter::new();
            play(&mut list, &run, &mut seed);
            let mut want = Vec::new();
            expect(&run, &mut want);
            assert_eq!(list.finalize().collect::<Vec<u32>>(), want);
        }
    }

    /// **Item** one child in `Shelf`
    /// - `Value` a value
    /// - `Stash` a reference to a stash attached there
    #[derive(Clone, Copy, PartialEq)]
    enum Item {
        Value(u32),
        Stash(usize),
    }

    /// **Shape** one open segment in `Shelf`
    /// - `kids` its children
    /// - `seal` whether it is sealed
    /// - `ends` whether closing it ends a seal
    /// - `back` whether it was rewound to the front of its parent
    /// - `stow` the stash it made, or none
    struct Shape {
        kids: Vec<Item>,
        seal: bool,
        ends: bool,
        back: bool,
        stow: Option<usize>,
    }

    /// **Kept** one stash in `Shelf`
    /// - `kids` its children
    /// - `from` its origin's place in `span`
    /// - `host` the stash whose children hold it, or none
    /// - `tied` whether it is in the list
    /// - `seal` whether it was made while sealed
    struct Kept {
        kids: Vec<Item>,
        from: usize,
        host: Option<usize>,
        tied: bool,
        seal: bool,
    }

    /// **Shelf** the writer as P706 and P710 describe it, as plainly as it reads
    /// - `span` the open segments, outermost first
    /// - `held` each stash made, none once it ended
    struct Shelf {
        span: Vec<Shape>,
        held: Vec<Option<Kept>>,
    }

    impl Shelf {
        /// **read** the values in the list, last first, as the reader gives them
        /// - `@return` the values
        fn read(&self) -> Vec<u32> {
            let (mut out, mut todo) = (Vec::new(), self.span[0].kids.clone());
            while let Some(item) = todo.pop() {
                match item {
                    Item::Value(v) => out.push(v),
                    Item::Stash(id) => todo.extend(self.held[id].as_ref().expect("live").kids.iter()),
                }
            }
            out
        }
    }

    /// **drive** one random operation that is valid in `shelf`, applied to `shelf` and to `list`
    /// - `shelf` the model
    /// - `list` the writer
    /// - `tokens` per open segment, its token; none while it made a stash
    /// - `stashes` per stash made, the writer's stash; none once it ended
    /// - `seed` the generator state
    /// - `ending` only close, settle, or open a segment to settle, until only the outermost is open
    /// SHAME(MANYARG) SHAME(TALLFUNC)
    fn drive(shelf: &mut Shelf, list: &mut RPNWriter<u32>, tokens: &mut Vec<Option<RPNToken>>,
             stashes: &mut Vec<Option<RPNStash>>, seed: &mut u64, ending: bool) {
        let depth = shelf.span.len() - 1;
        let (seal, stow, ends, kids, back) = {
            let top = &shelf.span[depth];
            (top.seal, top.stow, top.ends, top.kids.len(), top.back)
        };
        let pick = match (ending, stow) {
            (true, Some(_)) => 2,
            (true, None) => 3,
            _ => roll(seed, 10),
        };
        let held = &mut shelf.held;
        match pick {
            0 | 1 if stow.is_none() => {
                let value = roll(seed, 1000) as u32;
                list.push(value);
                if !seal {
                    shelf.span[depth].kids.push(Item::Value(value));
                }
            }
            2 => {
                let fresh = !ending && roll(seed, 8) == 0;
                tokens.push(Some(list.open(fresh)));
                let (kids, back, stow) = (Vec::new(), false, None);
                shelf.span.push(Shape { kids, seal: seal || fresh, ends: fresh && !seal, back, stow });
            }
            3 if depth > 0 && stow.is_none() => {
                let (token, round) = (tokens.pop().flatten().expect("open"), shelf.span.pop().expect("open"));
                let untie = |held: &mut Vec<Option<Kept>>, kids: &[Item]| {
                    for item in kids {
                        if let Item::Stash(id) = item {
                            held[*id].as_mut().expect("live").tied = false;
                        }
                    }
                };
                let origin = shelf.span.last_mut().expect("outermost");
                match origin.stow {
                    Some(id) if !(ends && !held[id].as_ref().expect("live").seal) => {
                        let grew = roll(seed, 2) == 0;
                        tokens[depth - 1] = Some(list.settle(token, stashes[id].take().expect("live"), grew));
                        if !grew {
                            untie(held, &round.kids);
                        }
                        let kept = held[id].take().expect("live");
                        let inside = grew && round.kids.contains(&Item::Stash(id));
                        // [1] the origin's children now
                        origin.kids = match (grew, inside) {
                            (true, true) => round.kids.iter().flat_map(|&item| match item {
                                Item::Stash(each) if each == id => kept.kids.clone(),
                                other => Vec::from([other]),
                            }).collect(),
                            (true, false) => round.kids,
                            (false, _) => kept.kids,
                        };
                        origin.stow = None;
                        for each in held.iter_mut().flatten().filter(|each| each.host == Some(id)) {
                            (each.host, each.tied) = (None, each.tied || inside || !grew);
                        }
                    }
                    _ => {
                        let reset = ends || roll(seed, 2) == 0;
                        list.close(token, reset);
                        if reset {
                            untie(held, &round.kids);
                        } else if round.back {
                            origin.kids.splice(0..0, round.kids);
                        } else {
                            origin.kids.extend(round.kids);
                        }
                    }
                }
            }
            4 if depth > 0 && stow.is_none() && kids == 0 && !back => {
                list.rewind();
                shelf.span[depth].back = !seal;
            }
            5 if depth > 0 && stow.is_none() => {
                stashes.push(Some(list.stash(tokens[depth].take().expect("open"))));
                let (id, kids) = (held.len(), core::mem::take(&mut shelf.span[depth].kids));
                for item in &kids {
                    if let Item::Stash(each) = item {
                        let each = held[*each].as_mut().expect("live");
                        (each.host, each.tied) = (Some(id), false);
                    }
                }
                held.push(Some(Kept { kids, from: depth, host: None, tied: false, seal }));
                shelf.span[depth].stow = Some(id);
            }
            6..=9 if !held.is_empty() => {
                let id = roll(seed, held.len() as u64) as usize;
                let Some(kept) = &held[id] else { return };
                let inside = depth > kept.from && stow.is_none();
                let fits = !kept.tied && (seal || (!kept.seal && inside));
                if !fits {
                    return;
                }
                list.attach(stashes[id].as_ref().expect("live"));
                if seal {
                    return;
                }
                // [2] a held stash comes as a copy of its values
                let (mut copy, mut todo) = (Vec::new(), kept.kids.clone());
                while let Some(item) = todo.pop() {
                    match item {
                        Item::Value(v) => copy.push(Item::Value(v)),
                        Item::Stash(each) => todo.extend(held[each].as_ref().expect("live").kids.iter()),
                    }
                }
                copy.reverse();
                if kept.host.is_none() {
                    held[id].as_mut().expect("live").tied = true;
                    copy = Vec::from([Item::Stash(id)]);
                }
                shelf.span[depth].kids.extend(copy);
            }
            _ => {}
        }
    }

    /// **stashes** for 300000 random streams of up to 120 valid operations, on a writer and on `Shelf`, the reader
    /// gives what `Shelf` reads, and `node` holds exactly those values
    #[test]
    fn stashes() {
        let mut seed = 0x2545_F491_4F6C_DD1D_u64;
        for _ in 0..300000 {
            let root = Shape { kids: Vec::new(), seal: false, ends: false, back: false, stow: None };
            let (mut shelf, mut list) = (Shelf { span: Vec::from([root]), held: Vec::new() }, RPNWriter::new());
            let (mut tokens, mut stashes) = (Vec::from([None]), Vec::new());
            for _ in 0..roll(&mut seed, 120) {
                drive(&mut shelf, &mut list, &mut tokens, &mut stashes, &mut seed, false);
            }
            while shelf.span.len() > 1 {
                drive(&mut shelf, &mut list, &mut tokens, &mut stashes, &mut seed, true);
            }
            let reader = list.finalize();
            let stored = reader.node.len();
            let found: Vec<u32> = reader.take(stored + 1).collect();
            assert_eq!(found, shelf.read());
            assert_eq!(found.len(), stored, "`node` holds a value out of the list");
        }
    }
}
