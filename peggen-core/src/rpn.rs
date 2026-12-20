use alloc::vec::Vec;

/// **NONODE** no value, past either end of the list
const NONODE: usize = usize::MAX;

/// **NodeId** a value stored in an `RPNList`, kept until an `undo` drops it
/// - `0` its place in push order, or `NONODE` for none
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NodeId(usize);

/// **RPNNode** a stored value
/// - `V` the value type
/// - `prv` the value before it in the list, or none at the front
/// - `val` the value
struct RPNNode<V> {
    prv: NodeId,
    val: V,
}

/// **Checkpoint** a place in the list to insert at, and the time it was set; equal ones act alike
/// - `len` the time: how many values were stored when it was set
/// - `cur` the value just before the place, or none at the front
/// - `nxt` the value just after the place, or none at the end
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Checkpoint {
    len: usize,
    cur: NodeId,
    nxt: NodeId,
}

/// **RPNList** a list that takes values at checkpoints and reads from its last value; see docs/ARCH_RPN_LIST.md
/// - `V` the value type
/// - `node` every stored value, in push order
/// - `last` the last value in the list, or none
pub(crate) struct RPNList<V> {
    node: Vec<RPNNode<V>>,
    last: NodeId,
}

/// **RPNReader** a finalized list, read from its last value to its first
/// - `V` the value type
/// - `list` the finalized list
/// - `next` the value to give next, or none when done
pub(crate) struct RPNReader<V> {
    list: RPNList<V>,
    next: NodeId,
}

impl Default for Checkpoint {
    /// **default** starts an empty list
    /// - `@return` the empty list's only place, set before any push
    fn default() -> Self {
        Checkpoint { len: 0, cur: NodeId(NONODE), nxt: NodeId(NONODE) }
    }
}

impl<V: Copy> RPNList<V> {
    /// **new** makes an empty list
    /// - `@return` a list with no value
    pub(crate) fn new() -> Self {
        RPNList { node: Vec::new(), last: NodeId(NONODE) }
    }

    /// **finalize** ends inserting
    /// - `@return` a reader of the values from last to first
    pub(crate) fn finalize(self) -> RPNReader<V> {
        let next = self.last;
        RPNReader { list: self, next }
    }

    /// **push** inserts `v` at `at`'s place; panics if fewer values are stored than when `at` was set
    /// - `v` the value
    /// - `at` a checkpoint whose place took no value since it was set; it then sits just after `v`, set now
    pub(crate) fn push(&mut self, v: V, at: &mut Checkpoint) {
        let stored = self.node.len();
        let fits = at.len <= stored && (at.cur.0 == NONODE || at.cur.0 < stored);
        assert!(fits && (at.nxt.0 == NONODE || at.nxt.0 < stored), "peggen: `RPNList::push` got a gone checkpoint");
        self.node.push(RPNNode { prv: at.cur, val: v });
        match at.nxt {
            NodeId(NONODE) => self.last = NodeId(stored),
            NodeId(nxt) => self.node[nxt].prv = NodeId(stored),
        }
        (at.len, at.cur) = (stored + 1, NodeId(stored));
    }

    /// **ckpt** a checkpoint at the end of the list, set now
    /// - `@return` the checkpoint; pushing through it appends after the last value
    pub(crate) fn ckpt(&self) -> Checkpoint {
        Checkpoint { len: self.node.len(), cur: self.last, nxt: NodeId(NONODE) }
    }

    /// **renew** the place just before the values inserted at `at` since it was set
    /// - `at` a checkpoint whose place took every value pushed since it was set
    /// - `@return` that place, set now; `at`'s place if nothing was pushed
    pub(crate) fn renew(&self, at: Checkpoint) -> Checkpoint {
        let nxt = if self.node.len() > at.len { NodeId(at.len) } else { at.nxt };
        Checkpoint { len: self.node.len(), cur: at.cur, nxt }
    }

    /// **undo** puts the list back as it was when `at` was set; panics if fewer values are stored than then
    /// - `at` a checkpoint whose place took every value pushed since it was set; later checkpoints become invalid
    pub(crate) fn undo(&mut self, at: Checkpoint) {
        assert!(at.len <= self.node.len(), "peggen: `RPNList::undo` got a checkpoint whose nodes are gone");
        self.node.truncate(at.len);
        match at.nxt {
            NodeId(NONODE) => self.last = at.cur,
            NodeId(nxt) => self.node[nxt].prv = at.cur,
        }
    }
}

impl<V: Copy> Iterator for RPNReader<V> {
    type Item = V;

    /// **next** gives the next value, from the last toward the first
    /// - `@return` the value, or none after the first
    fn next(&mut self) -> Option<V> {
        let node = self.list.node.get(self.next.0)?;
        self.next = node.prv;
        Some(node.val)
    }
}

#[cfg(test)]
mod correct {
    use super::{Checkpoint, NONODE, NodeId, RPNList};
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
    /// - `run` the run; a repetition of `n` items reads `1000 + n`, its items from the first, then `999`
    /// - `out` takes the values
    fn expect(run: &[Run], out: &mut Vec<u32>) {
        for elem in run.iter().rev() {
            match elem {
                Run::Leaf(v) => out.push(*v),
                Run::Many(items) => {
                    out.push(1000 + items.len() as u32);
                    items.iter().for_each(|item| expect(item, out));
                    out.push(999);
                }
                Run::Fail(_) => {}
            }
        }
    }

    /// **play** pushes `run` at `at` as a parser would
    /// - `list` the list
    /// - `run` the run; a repetition of `n` items: `999`, each item in front of the one before, then `1000 + n`
    /// - `at` the place; it then sits after the run
    /// - `seed` adds a random attempt, undone, before some items; pushes some `1000 + n` at the list's end by `ckpt`
    fn play(list: &mut RPNList<u32>, run: &[Run], at: &mut Checkpoint, seed: &mut u64) {
        for elem in run {
            match elem {
                Run::Leaf(v) => list.push(*v, at),
                Run::Fail(inner) => {
                    let back = *at;
                    play(list, inner, at, seed);
                    list.undo(back);
                    *at = back;
                }
                Run::Many(items) => {
                    let tail = at.nxt == NodeId(NONODE) && roll(seed, 2) == 0;
                    list.push(999, at);
                    let (mut front, mut end) = (*at, None);
                    for item in items {
                        if roll(seed, 3) == 0 {
                            *at = front;
                            play(list, &build(seed, 3), at, seed);
                            list.undo(front);
                        }
                        *at = front;
                        play(list, item, at, seed);
                        if end.is_none() && at.len > front.len {
                            end = Some(*at);
                        }
                        front = list.renew(front);
                    }
                    *at = if tail { list.ckpt() } else { end.unwrap_or(front) };
                    list.push(1000 + items.len() as u32, at);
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
            play(&mut list, &run, &mut Checkpoint::default(), &mut seed);
            let mut want = Vec::new();
            expect(&run, &mut want);
            assert_eq!(list.finalize().collect::<Vec<u32>>(), want);
        }
    }
}
