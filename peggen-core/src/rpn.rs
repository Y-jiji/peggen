use alloc::vec::Vec;

/// **NONODE** the index of no value, past either end of the list; a value's index is its place in push order
const SENTINEL: usize = usize::MAX;

/// **RPNWriter** a list built on one rule: open segments nest, and only the innermost one takes pushes
/// - `V` the value type
/// - `node` every stored value, in push order
/// - `last` the last value in the list, or none
/// - `span` the open segments, outermost first
/// - `seal` how many open segments are sealed: one sealed, and each opened in it; while above 0, nothing is stored
pub(crate) struct RPNWriter<V> {
    node: Vec<RPNNode<V>>,
    last: usize,
    span: Vec<RPNSegment>,
    seal: usize,
}

/// **RPNNode** a stored value
/// - `V` the value type
/// - `prv` the value before it in the list, or none at the front
/// - `val` the value
struct RPNNode<V> {
    prv: usize,
    val: V,
}

/// **RPNSegment** an open stretch of the list between two neighbouring values
/// - `size` how many values were stored when it was opened
/// - `prev` the value just before it in list order, or none at the front
/// - `next` the value just after it in list order, or none at the end; pushes go right before it
/// - `head` its first value in list order, or none while it is empty
struct RPNSegment {
    size: usize,
    prev: usize,
    next: usize,
    head: usize,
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

impl<V: Copy> RPNWriter<V> {
    /// **new** makes an empty list
    /// - `@return` a list with no value, whose outermost segment spans all of it; nothing is sealed
    pub(crate) fn new() -> Self {
        let span = Vec::from([RPNSegment { size: 0, prev: SENTINEL, next: SENTINEL, head: SENTINEL }]);
        RPNWriter { node: Vec::new(), last: SENTINEL, span, seal: 0 }
    }

    /// **finalize** ends inserting; panics unless only the outermost segment is open and nothing is sealed
    /// - `@return` a reader of the values from last to first
    pub(crate) fn finalize(self) -> RPNReader<V> {
        let done = self.span.len() == 1 && self.seal == 0;
        assert!(done, "peggen: `RPNWriter::finalize` found a segment still open");
        RPNReader { node: self.node, next: self.last }
    }

    /// **push** inserts `v` at the end of the innermost segment; drops it while sealed
    /// - `v` the value
    pub(crate) fn push(&mut self, v: V) {
        if self.seal > 0 {
            return;
        }
        let stored = self.node.len();
        let [.., seg] = &mut self.span[..] else { unreachable!("peggen: the outermost segment never closes") };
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
        self.span.push(RPNSegment { size, prev, next, head: SENTINEL });
        RPNToken(())
    }

    /// **close** closes the innermost segment; panics if only the outermost one is open
    /// - `token` what its `open` gave; `close` forgets it before any check that can panic
    /// - `reset` whether its values go; else they stay, in the segment around it; true to end a seal, else it panics
    pub(crate) fn close(&mut self, token: RPNToken, reset: bool) {
        core::mem::forget(token);
        if self.seal > 0 {
            assert!(self.seal > 1 || reset, "peggen: `RPNWriter::close` ends a seal only with a reset");
            self.seal -= 1;
            return;
        }
        let [.., outer, seg] = &mut self.span[..] else {
            panic!("peggen: `RPNWriter::close` found no segment to close")
        };
        if reset {
            self.node.truncate(seg.size);
            match seg.next {
                SENTINEL => self.last = seg.prev,
                next => self.node[next].prv = seg.prev,
            }
        } else if seg.head != SENTINEL && (outer.head == SENTINEL || seg.next == outer.head) {
            outer.head = seg.head;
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
        if outer.head != SENTINEL {
            (seg.prev, seg.next) = (outer.prev, outer.head);
        }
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
    use super::RPNWriter;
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
                        if roll(seed, 3) == 0 {
                            let token = list.open(false);
                            list.rewind();
                            play(list, &build(seed, 3), seed);
                            list.close(token, true);
                        }
                        let round = list.open(false);
                        list.rewind();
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
}
