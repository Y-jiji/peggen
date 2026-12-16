use alloc::vec::Vec;

/// Stands for no node in `NodeId`, and for the front in `Checkpoint::anc`.
const NO_NODE: usize = usize::MAX;

/// A stored node of a `TTLList`, stable until `undo` drops it; `NodeId(NO_NODE)` is none.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct NodeId(usize);

/// **TTLList** the retroactive linked list of docs/ARCH_UNDO_LINKEDLIST.md.
/// * `nodes` every stored node, in creation order; `undo` truncates it.
/// * `first` the first node in list order.
/// * `caret` the last node in list order; its `nxt` is none.
#[cfg_attr(test, derive(Clone))]
pub(crate) struct TTLList<V> {
    nodes: Vec<TTLNode<V>>,
    first: NodeId,
    caret: NodeId,
}

/// **TTLNode** one stored node.
/// * `nxt` the next node in list order.
/// * `val` what it reads as.
#[cfg_attr(test, derive(Clone))]
struct TTLNode<V> {
    nxt: NodeId,
    val: TTLVal<V>,
}

/// **TTLVal** what a node reads as.
/// * `Item` one value.
/// * `Copy` the nodes from the first through the second along `nxt`; nothing if the first is none.
#[cfg_attr(test, derive(Clone))]
enum TTLVal<V> {
    Item(V),
    Copy(NodeId, NodeId),
}

/// **Checkpoint** made by `ckpt`, refreshed by each `push`, `copy` or `unlink` taking it; equal ones act alike.
/// * `len` the stored node count after its last operation.
/// * `cur` the last node after its last operation.
/// * `anc` the last node when `ckpt` made it, or none: `push` lands after it.
/// * `nxt` the node after `anc` after its last operation.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Checkpoint {
    len: usize,
    cur: NodeId,
    anc: NodeId,
    nxt: NodeId,
}

/// **TTLReader** a finalized list's values in list order.
/// * `chain` the list read.
/// * `place` the next node to read, or none.
/// * `stack` per copy being read: its last node, and the node after the copy.
pub(crate) struct TTLReader<V> {
    chain: TTLList<V>,
    place: NodeId,
    stack: Vec<(NodeId, NodeId)>,
}

impl<V: Copy> TTLList<V> {
    /// No nodes.
    pub(crate) fn new() -> Self {
        TTLList { nodes: Vec::new(), first: NodeId(NO_NODE), caret: NodeId(NO_NODE) }
    }

    /// Its values in list order; a copy reads as its nodes' values.
    pub(crate) fn finalize(self) -> TTLReader<V> {
        let place = self.first;
        TTLReader { chain: self, place, stack: Vec::new() }
    }

    /// A checkpoint here: `push` at it lands after the last node; `undo` to it returns here.
    pub(crate) fn ckpt(&self) -> Checkpoint {
        Checkpoint { len: self.nodes.len(), cur: self.caret, anc: self.caret, nxt: NodeId(NO_NODE) }
    }

    /// Links `v` after the values created before `ckpt` was made, before those created after; refreshes `ckpt`.
    /// Invalidates checkpoints made after `ckpt`. Panics if `ckpt`'s nodes are no longer stored.
    /// Caller obligation: `ckpt` is valid.
    pub(crate) fn push(&mut self, v: V, ckpt: &mut Checkpoint) -> NodeId {
        assert!(ckpt.len <= self.nodes.len(), "peggen: `TTLList::push` got a checkpoint whose nodes are gone");
        let made = NodeId(self.nodes.len());
        let nxt = match ckpt.anc {
            NodeId(NO_NODE) => core::mem::replace(&mut self.first, made),
            NodeId(host) => core::mem::replace(&mut self.nodes[host].nxt, made),
        };
        self.nodes.push(TTLNode { nxt, val: TTLVal::Item(v) });
        if nxt == NodeId(NO_NODE) {
            self.caret = made;
        }
        *ckpt = Checkpoint { len: self.nodes.len(), cur: self.caret, anc: ckpt.anc, nxt: made };
        made
    }

    /// Links, where `push` would, a node reading as what `unlink(seg)` would have removed right after `seg`'s last
    /// operation; refreshes `ckpt`.
    /// Invalidates checkpoints made after `ckpt`. Panics if their nodes are no longer stored.
    /// Caller obligation: `seg` and `ckpt` are valid.
    #[cfg_attr(not(test), expect(dead_code, reason = "the left recursion rewrite calls it"))]
    pub(crate) fn copy(&mut self, seg: Checkpoint, ckpt: &mut Checkpoint) -> NodeId {
        let fits = seg.len <= self.nodes.len() && ckpt.len <= self.nodes.len();
        assert!(fits, "peggen: `TTLList::copy` got a checkpoint whose nodes are gone");
        let made = NodeId(self.nodes.len());
        let nxt = match ckpt.anc {
            NodeId(NO_NODE) => core::mem::replace(&mut self.first, made),
            NodeId(host) => core::mem::replace(&mut self.nodes[host].nxt, made),
        };
        self.nodes.push(TTLNode { nxt, val: TTLVal::Copy(seg.nxt, seg.cur) });
        if nxt == NodeId(NO_NODE) {
            self.caret = made;
        }
        *ckpt = Checkpoint { len: self.nodes.len(), cur: self.caret, anc: ckpt.anc, nxt: made };
        made
    }

    /// Unlinks what was created from `ckpt`'s making through its last operation; they stay stored. Refreshes
    /// `ckpt`; invalidates checkpoints made after it. Panics if a checkpoint sharing its making took `push` or `copy`
    /// since. Caller obligation: `ckpt` is valid, and no checkpoint sharing its making took an operation since.
    pub(crate) fn unlink(&mut self, ckpt: &mut Checkpoint) {
        assert!(ckpt.len <= self.nodes.len(), "peggen: `TTLList::unlink` got a checkpoint whose nodes are gone");
        if ckpt.nxt != NodeId(NO_NODE) {
            let head = match ckpt.anc {
                NodeId(NO_NODE) => self.first,
                NodeId(at) => self.nodes[at].nxt,
            };
            assert!(head == ckpt.nxt, "peggen: `TTLList::unlink` got a checkpoint whose kin took an operation since");
            let after = self.nodes[ckpt.cur.0].nxt;
            match ckpt.anc {
                NodeId(NO_NODE) => self.first = after,
                NodeId(at) => self.nodes[at].nxt = after,
            }
            if after == NodeId(NO_NODE) {
                self.caret = ckpt.anc;
            }
        }
        let nxt = match ckpt.anc {
            NodeId(NO_NODE) => self.first,
            NodeId(at) => self.nodes[at].nxt,
        };
        *ckpt = Checkpoint { len: self.nodes.len(), cur: self.caret, anc: ckpt.anc, nxt };
    }

    /// Returns to right after `ckpt`'s last operation, or to its making; invalidates checkpoints made after that.
    /// Panics if fewer nodes are stored than then. Caller obligation: `ckpt` is valid.
    pub(crate) fn undo(&mut self, ckpt: Checkpoint) {
        assert!(ckpt.len <= self.nodes.len(), "peggen: `TTLList::undo` got a checkpoint whose nodes are gone");
        self.nodes.truncate(ckpt.len);
        self.caret = ckpt.cur;
        match ckpt.cur {
            NodeId(NO_NODE) => self.first = NodeId(NO_NODE),
            NodeId(at) => self.nodes[at].nxt = NodeId(NO_NODE),
        }
        match ckpt.anc {
            NodeId(NO_NODE) => self.first = ckpt.nxt,
            NodeId(at) => self.nodes[at].nxt = ckpt.nxt,
        }
    }
}

impl<V: Copy> Iterator for TTLReader<V> {
    type Item = V;

    /// The next value, entering each copy's nodes; none after the last node.
    fn next(&mut self) -> Option<V> {
        while self.place != NodeId(NO_NODE) {
            let here = self.place;
            let node = &self.chain.nodes[here.0];
            let mut after = node.nxt;
            if self.stack.last().is_some_and(|top| top.0 == here) {
                after = self.stack.pop().map_or(after, |top| top.1);
            }
            match node.val {
                TTLVal::Item(v) => {
                    self.place = after;
                    return Some(v);
                }
                TTLVal::Copy(NodeId(NO_NODE), _) => self.place = after,
                TTLVal::Copy(head, last) => {
                    self.stack.push((last, after));
                    self.place = head;
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod correct {
    use super::{Checkpoint, TTLList};
    use alloc::vec::Vec;

    /// One operation of the stream with its stamps resolved; a stamp counts the values created before it.
    /// * `Push` the value, the stamp its checkpoint was made at, and that checkpoint's making.
    /// * `Copy` the values it reads, the stamp its checkpoint was made at, and that checkpoint's making.
    /// * `Drop` the stamps `unlink` removes, from and before, and its checkpoint's making; `undo` deletes operations.
    enum Op {
        Push(u32, usize, usize),
        Copy(Vec<u32>, usize, usize),
        Drop(usize, usize, usize),
    }

    /// **Held** a checkpoint the fuzz holds, with what the stream says about it.
    /// * `ckpt` the checkpoint.
    /// * `live` whether it is still valid.
    /// * `born` the stamp it was made at.
    /// * `last` the stamp after its last operation.
    /// * `mark` the stream length after its last operation.
    /// * `made` its making: the stream length when made; a duplicate keeps its source's.
    #[derive(Clone, Copy)]
    struct Held {
        ckpt: Checkpoint,
        live: bool,
        born: usize,
        last: usize,
        mark: usize,
        made: usize,
    }

    /// Fuzzes `ckpt`, duplicates, `push`, `copy`, `unlink` (only when its requirement holds) and `undo` on valid
    /// checkpoints; after each operation, `finalize` on a clone must equal a naive rebuild from the stream.
    #[test]
    fn stream() {
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut roll = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        let rebuild = |ops: &[Op]| {
            let mut seq: Vec<(usize, Vec<u32>)> = Vec::new();
            let mut stamp = 0;
            for op in ops {
                let (vals, born) = match op {
                    &Op::Push(value, born, _) => (Vec::from([value]), born),
                    Op::Copy(vals, born, _) => (vals.clone(), *born),
                    &Op::Drop(from, upto, _) => {
                        seq.retain(|elem| elem.0 < from || upto <= elem.0);
                        continue;
                    }
                };
                let at = seq.iter().filter(|elem| elem.0 < born).count();
                assert!(seq[at..].iter().all(|elem| elem.0 >= born), "the model's checkpoint split the stream");
                seq.insert(at, (stamp, vals));
                stamp += 1;
            }
            seq
        };
        for run in 0..1000 {
            let mut list = TTLList::<u32>::new();
            let mut ops: Vec<Op> = Vec::new();
            let mut held: Vec<Held> = Vec::new();
            let mut stamp = 0;
            for tick in 1..80 {
                let live: Vec<usize> = (0..held.len()).filter(|&at| held[at].live).collect();
                let (act, id) = match live.len() {
                    0 => (0, 0),
                    n => (roll(7), live[roll(n)]),
                };
                let tied = act == 5 && ops[held[id].mark..].iter().any(|op| match *op {
                    Op::Push(_, _, kin) | Op::Copy(_, _, kin) | Op::Drop(_, _, kin) => kin == held[id].made,
                });
                match act {
                    0 => {
                        let (ckpt, mark) = (list.ckpt(), ops.len());
                        held.push(Held { ckpt, live: true, born: stamp, last: stamp, mark, made: mark });
                    }
                    1 => held.push(held[id]),
                    5 if tied => {}
                    2..=5 => {
                        let seg = held[live[roll(live.len())]];
                        let (born, made) = (held[id].born, held[id].made);
                        match act {
                            2 | 3 => {
                                list.push(tick as u32, &mut held[id].ckpt);
                                ops.push(Op::Push(tick as u32, born, made));
                                stamp += 1;
                            }
                            4 => {
                                list.copy(seg.ckpt, &mut held[id].ckpt);
                                let span = rebuild(&ops[..seg.mark]).into_iter();
                                let vals = span.filter(|elem| seg.born <= elem.0 && elem.0 < seg.last);
                                ops.push(Op::Copy(vals.flat_map(|elem| elem.1).collect(), born, made));
                                stamp += 1;
                            }
                            _ => {
                                list.unlink(&mut held[id].ckpt);
                                ops.push(Op::Drop(born, held[id].last, made));
                            }
                        }
                        held.iter_mut().filter(|other| other.made > made).for_each(|other| other.live = false);
                        held[id] = Held { last: stamp, mark: ops.len(), ..held[id] };
                    }
                    _ => {
                        let back = held[id];
                        list.undo(back.ckpt);
                        ops.truncate(back.mark);
                        stamp = ops.iter().filter(|op| !matches!(op, Op::Drop(..))).count();
                        let gone = |other: &Held| other.made > back.mark || other.mark > back.mark;
                        held.iter_mut().filter(|other| gone(other)).for_each(|other| other.live = false);
                    }
                }
                let read: Vec<u32> = list.clone().finalize().collect();
                let want: Vec<u32> = rebuild(&ops).into_iter().flat_map(|elem| elem.1).collect();
                assert_eq!(read, want, "run {run}, tick {tick}, act {act}");
            }
        }
    }
}
