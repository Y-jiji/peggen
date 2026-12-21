use alloc::vec::Vec;

/// **NONODE** the index of no value, past either end of the list; a value's index is its place in push order
const SENTINEL: usize = usize::MAX;

/// **RPNList** a list built on one rule: open segments nest, and only the innermost one takes pushes
/// - `V` the value type
/// - `node` every stored value, in push order
/// - `last` the last value in the list, or none
/// - `span` the open segments, outermost first
pub(crate) struct RPNList<V> {
    node: Vec<RPNNode<V>>,
    last: usize,
    span: Vec<RPNSegment>,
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

impl<V: Copy> RPNList<V> {
    /// **new** makes an empty list
    /// - `@return` a list with no value, whose outermost segment spans all of it
    pub(crate) fn new() -> Self {
        let span = Vec::from([RPNSegment { size: 0, prev: SENTINEL, next: SENTINEL, head: SENTINEL }]);
        RPNList { node: Vec::new(), last: SENTINEL, span }
    }

    /// **finalize** ends inserting; panics unless only the outermost segment is open
    /// - `@return` a reader of the values from last to first
    pub(crate) fn finalize(self) -> RPNReader<V> {
        assert!(self.span.len() == 1, "peggen: `RPNList::finalize` found a segment still open");
        let next = self.last;
        RPNReader { list: self, next }
    }

    /// **push** inserts `v` at the end of the innermost segment
    /// - `v` the value
    pub(crate) fn push(&mut self, v: V) {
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
    pub(crate) fn open(&mut self) {
        let [.., seg] = &self.span[..] else { unreachable!("peggen: the outermost segment never closes") };
        let (size, next) = (self.node.len(), seg.next);
        let prev = match next {
            SENTINEL => self.last,
            next => self.node[next].prv,
        };
        self.span.push(RPNSegment { size, prev, next, head: SENTINEL });
    }

    /// **close** closes the innermost segment; panics if only the outermost one is open
    /// - `reset` whether its values go; else they stay, in the segment around it
    pub(crate) fn close(&mut self, reset: bool) {
        let [.., outer, seg] = &mut self.span[..] else {
            panic!("peggen: `RPNList::close` found no segment to close")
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

    /// **rewind** moves the empty innermost segment to the front of the one around it; else it panics
    pub(crate) fn rewind(&mut self) {
        let [.., outer, seg] = &mut self.span[..] else {
            panic!("peggen: `RPNList::rewind` found no segment to move")
        };
        assert!(seg.head == SENTINEL, "peggen: `RPNList::rewind` found values in the segment");
        if outer.head != SENTINEL {
            (seg.prev, seg.next) = (outer.prev, outer.head);
        }
    }
}

/// **RPNReader** a finalized list, read from its last value to its first
/// - `V` the value type
/// - `list` the finalized list
/// - `next` the value to give next, or none when done
pub(crate) struct RPNReader<V> {
    list: RPNList<V>,
    next: usize,
}

impl<V: Copy> Iterator for RPNReader<V> {
    type Item = V;

    /// **next** gives the next value, from the last toward the first
    /// - `@return` the value, or none after the first
    fn next(&mut self) -> Option<V> {
        let node = self.list.node.get(self.next)?;
        self.next = node.prv;
        Some(node.val)
    }
}

#[cfg(test)]
mod correct {
    use super::RPNList;
    use alloc::vec::Vec;

    /// **Run** one step of a fuzzed run
    /// - `Leaf` a value pushed
    /// - `Many` a repetition, each item a run
    /// - `Fail` a run pushed, then undone
    enum Run {
        Leaf(u32),
        Many(Vec<Vec<Run>>),
        Fail(Vec<Run>),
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
            _ => Run::Fail(build(seed, depth + 1)),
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
                Run::Fail(_) => {}
            }
        }
    }

    /// **play** pushes `run` as a parser would
    /// - `list` the list
    /// - `run` the run; a repetition of `n` items: each item in front of the one before, then `1000 + n`
    /// - `seed` adds a random attempt, undone, before some items
    fn play(list: &mut RPNList<u32>, run: &[Run], seed: &mut u64) {
        for elem in run {
            match elem {
                Run::Leaf(v) => list.push(*v),
                Run::Fail(inner) => {
                    list.open();
                    play(list, inner, seed);
                    list.close(true);
                }
                Run::Many(items) => {
                    list.open();
                    for item in items {
                        if roll(seed, 3) == 0 {
                            list.open();
                            list.rewind();
                            play(list, &build(seed, 3), seed);
                            list.close(true);
                        }
                        list.open();
                        list.rewind();
                        play(list, item, seed);
                        list.close(false);
                    }
                    list.close(false);
                    list.push(1000 + items.len() as u32);
                }
            }
        }
    }

    /// **stream** for 20000 random runs, the reader gives the values each run should leave
    #[test]
    fn stream() {
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        for _ in 0..20000 {
            let run = build(&mut seed, 0);
            let mut list = RPNList::new();
            play(&mut list, &run, &mut seed);
            let mut want = Vec::new();
            expect(&run, &mut want);
            assert_eq!(list.finalize().collect::<Vec<u32>>(), want);
        }
    }
}
