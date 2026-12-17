use alloc::vec::Vec;

/// Stands for no node in `NodeId`: the front, or the end.
const NO_NODE: usize = usize::MAX;

/// A stored node of an `RPNList`, stable until `undo` drops it; `NodeId(NO_NODE)` is none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NodeId(usize);

/// **RPNNode** one stored value.
/// * `prv` the node before it in list order, or none at the front.
/// * `val` the value.
struct RPNNode<V> {
    prv: NodeId,
    val: V,
}

/// **Checkpoint** a point of the list; `default` is the front of the empty list; equal ones act alike.
/// * `len` the stored node count after its last `push`, or when `ckpt` made it.
/// * `cur` the node it follows, or none at the front.
/// * `nxt` the node it is in front of, or none at the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Checkpoint {
    len: usize,
    cur: NodeId,
    nxt: NodeId,
}

/// **RPNList** the backward-linked list of docs/ARCH_RPN_LIST.md.
/// * `node` every stored node, in push order; `undo` truncates it.
/// * `last` the last node in list order, or none.
pub(crate) struct RPNList<V> {
    node: Vec<RPNNode<V>>,
    last: NodeId,
}

/// **RPNReader** a finalized list's values from last to first.
/// * `list` the list read.
/// * `next` the next node to read, or none.
pub(crate) struct RPNReader<V> {
    list: RPNList<V>,
    next: NodeId,
}

/// **RPNSplicer** a list's values from last to first, any of which it can replace by another list's values.
/// * `list` the list read.
/// * `next` the next node to read, or none.
/// * `link` the node whose `prv` is `next`, or none if `next` is the list's last.
/// * `read` the node read last; none before the first read and after `splice`.
/// * `came` the node whose `prv` is `read`, or none if `read` is the list's last.
pub(crate) struct RPNSplicer<V> {
    list: RPNList<V>,
    next: NodeId,
    link: NodeId,
    read: NodeId,
    came: NodeId,
}

impl Default for Checkpoint {
    /// The front of the empty list.
    fn default() -> Self {
        Checkpoint { len: 0, cur: NodeId(NO_NODE), nxt: NodeId(NO_NODE) }
    }
}

impl<V: Copy> RPNList<V> {
    /// No nodes.
    pub(crate) fn new() -> Self {
        RPNList { node: Vec::new(), last: NodeId(NO_NODE) }
    }


    /// Its values from last to first.
    pub(crate) fn finalize(self) -> RPNReader<V> {
        let next = self.last;
        RPNReader { list: self, next }
    }

    /// Its values from last to first, each replaceable.
    pub(crate) fn splicer(self) -> RPNSplicer<V> {
        let (next, none) = (self.last, NodeId(NO_NODE));
        RPNSplicer { list: self, next, link: none, read: none, came: none }
    }

    /// Puts `v` after `at.cur`, in front of `at.nxt`; `at` then points after `v` and holds the current count.
    /// Panics if `at`'s nodes are gone.
    pub(crate) fn push(&mut self, v: V, at: &mut Checkpoint) {
        let stored = self.node.len();
        let fits = at.len <= stored && (at.cur.0 == NO_NODE || at.cur.0 < stored);
        assert!(fits && (at.nxt.0 == NO_NODE || at.nxt.0 < stored), "peggen: `RPNList::push` got a gone checkpoint");
        self.node.push(RPNNode { prv: at.cur, val: v });
        match at.nxt {
            NodeId(NO_NODE) => self.last = NodeId(stored),
            NodeId(nxt) => self.node[nxt].prv = NodeId(stored),
        }
        (at.len, at.cur) = (stored + 1, NodeId(stored));
    }

    /// `at`'s point, in front of the first value pushed since `at`'s last change, else in front of `at.nxt`, with
    /// the current count.
    pub(crate) fn ckpt(&self, at: Checkpoint) -> Checkpoint {
        let nxt = if self.node.len() > at.len { NodeId(at.len) } else { at.nxt };
        Checkpoint { len: self.node.len(), cur: at.cur, nxt }
    }

    /// Removes the values pushed since `at`'s last change and links `at.nxt` back to `at.cur`; invalidates the
    /// checkpoints made after it. Panics if fewer nodes are stored than `at` counts.
    pub(crate) fn undo(&mut self, at: Checkpoint) {
        assert!(at.len <= self.node.len(), "peggen: `RPNList::undo` got a checkpoint whose nodes are gone");
        self.node.truncate(at.len);
        match at.nxt {
            NodeId(NO_NODE) => self.last = at.cur,
            NodeId(nxt) => self.node[nxt].prv = at.cur,
        }
    }

    /// `at`'s point with the current count, so `undo` to it keeps every value stored so far: a push-only checkpoint
    /// made valid for `undo` again. Panics if a value was pushed at `at`'s point since its last change.
    pub(crate) fn renew(&self, at: Checkpoint) -> Checkpoint {
        let held = match at.nxt {
            NodeId(NO_NODE) => self.last,
            NodeId(nxt) => self.node[nxt].prv,
        };
        assert!(at.len <= self.node.len() && held == at.cur, "peggen: `RPNList::renew` got a point pushed at since");
        Checkpoint { len: self.node.len(), ..at }
    }
}

impl<V: Copy> RPNSplicer<V> {
    /// The value at `next`, then the node before it.
    pub(crate) fn next(&mut self) -> Option<V> {
        let node = self.list.node.get(self.next.0)?;
        (self.came, self.read, self.link, self.next) = (self.link, self.next, self.next, node.prv);
        Some(node.val)
    }

    /// Puts `other`'s values in place of the value read last, so they are read next, from last to first. Panics if
    /// none was read since the start or the last `splice`.
    pub(crate) fn splice(&mut self, other: RPNList<V>) {
        let read = self.list.node.get(self.read.0).expect("peggen: `RPNSplicer::splice` without a read");
        let (front, base) = (read.prv, self.list.node.len());
        let moved = other.node.into_iter().map(|node| {
            let prv = if node.prv.0 == NO_NODE { front } else { NodeId(node.prv.0 + base) };
            RPNNode { prv, val: node.val }
        });
        self.list.node.extend(moved);
        let back = if other.last.0 == NO_NODE { front } else { NodeId(other.last.0 + base) };
        match self.came {
            NodeId(NO_NODE) => self.list.last = back,
            NodeId(came) => self.list.node[came].prv = back,
        }
        (self.next, self.link, self.read) = (back, self.came, NodeId(NO_NODE));
    }

    /// The list with the values put in, read from its last value.
    pub(crate) fn finalize(self) -> RPNReader<V> {
        self.list.finalize()
    }
}

impl<V: Copy> Iterator for RPNReader<V> {
    type Item = V;

    /// The value at `next`, then the node before it.
    #[inline]
    fn next(&mut self) -> Option<V> {
        let node = self.list.node.get(self.next.0)?;
        self.next = node.prv;
        Some(node.val)
    }
}

#[cfg(test)]
mod correct {
    use super::{Checkpoint, RPNList};
    use alloc::vec::Vec;

    /// **Run** one element of a fuzzed run.
    /// * `Leaf` one value.
    /// * `Many` a repetition's items, each a run.
    /// * `Fail` a run pushed, then dropped by `undo`.
    enum Run {
        Leaf(u32),
        Many(Vec<Vec<Run>>),
        Fail(Vec<Run>),
    }

    /// A pseudo-random generator over `seed`.
    fn roll(seed: &mut u64, n: u64) -> u64 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        *seed % n
    }

    /// A random run, at most 4 deep.
    fn build(seed: &mut u64, depth: u32) -> Vec<Run> {
        (0..roll(seed, 4)).map(|_| match roll(seed, 10) {
            _ if depth > 3 => Run::Leaf(roll(seed, 9) as u32),
            0..5 => Run::Leaf(roll(seed, 9) as u32),
            5..8 => Run::Many((0..roll(seed, 5)).map(|_| build(seed, depth + 1)).collect()),
            _ => Run::Fail(build(seed, depth + 1)),
        }).collect()
    }

    /// The RPN of `run` read from the end: `Many(n)` as `1000 + n`, `Open` as `999`.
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

    /// Pushes `run` through `at` as `Matcher` does: a repetition pushes `Open`, each item at the point after it in
    /// front of the last, and `Many` after the first item that pushed.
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
                        front = list.ckpt(front);
                    }
                    *at = end.unwrap_or(front);
                    list.push(1000 + items.len() as u32, at);
                }
            }
        }
    }

    /// Fuzzes nested runs of values, repetitions (`Open`, each item in front of the last through `ckpt`, `Many` after
    /// the first item that pushed) and failed attempts that `undo` drops; the reader gives the run's RPN from the end.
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
