use alloc::vec::Vec;

/// A singly linked list in prefix order, stored in insertion order. Every stored element is in the list, and the
/// cursor is its last element. `insert` links an element after a recorded position; only `purge` removes elements.
pub(crate) struct Chain<T> {
    /// Every element inserted and not purged, in insertion order.
    stack: Vec<Node<T>>,
    /// The first element in list order, or `NO_NODE`.
    first: usize,
    /// The cursor: the last element in list order, or `NO_NODE` while the list is empty.
    caret: usize,
}

/// One element and the element after it in list order.
struct Node<T> {
    /// The element after it in list order, or `NO_NODE`.
    next: usize,
    /// The element.
    data: T,
}

/// An element of a `Chain`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct NodeId(usize);

/// A point to purge back to: element count, cursor, anchor, and the element after the anchor. The anchor is the
/// position after which a call starting at this point inserts its tag. Only `snapshot` makes one.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct ChainSnapshot {
    /// How many elements the chain held.
    len: usize,
    /// The cursor, or `NO_NODE` for the front.
    cur: usize,
    /// The anchor, or `NO_NODE` for the front.
    anc: usize,
    /// The element after the anchor, or `NO_NODE`.
    nxt: usize,
}

/// Holds `Reader`, so no path outside this file names it; other modules reach it as
/// `<Chain<T> as IntoIterator>::IntoIter`.
mod read {
    /// A chain's items in reading order, taken by value from the front; owns the chain.
    pub(crate) struct Reader<T> {
        /// The chain read; its items stay where they are.
        pub(super) chain: super::Chain<T>,
        /// The next item to give, or `NO_NODE` after the last.
        pub(super) place: usize,
    }
}

/// Stands for "no element" in `first`, `caret`, `next` and `nxt`, and for the front in `cur` and `anc`.
const NO_NODE: usize = usize::MAX;

impl<T: Copy> Chain<T> {
    /// No elements.
    pub(crate) fn new() -> Self {
        Chain { stack: Vec::new(), first: NO_NODE, caret: NO_NODE }
    }

    /// The current point. Its anchor is `base`'s anchor, or the cursor without `base`. Panics if `base`'s anchor is
    /// no longer stored.
    pub(crate) fn snapshot(&self, base: Option<ChainSnapshot>) -> ChainSnapshot {
        let anc = base.map_or(self.caret, |base| base.anc);
        let nxt = match anc {
            NO_NODE => self.first,
            at => self.stack.get(at).expect("peggen: `Chain::snapshot` got an anchor it no longer holds").next,
        };
        ChainSnapshot { len: self.stack.len(), cur: self.caret, anc, nxt }
    }

    /// Links `data` right after `at`'s anchor in list order and returns it; the cursor moves to it if it was there.
    /// Panics if `at`'s anchor is no longer stored.
    pub(crate) fn insert(&mut self, data: T, at: ChainSnapshot) -> NodeId {
        let index = self.stack.len();
        let next = match at.anc {
            NO_NODE => core::mem::replace(&mut self.first, index),
            host => {
                let node = self.stack.get_mut(host).expect("peggen: `Chain::insert` got an anchor it no longer holds");
                core::mem::replace(&mut node.next, index)
            }
        };
        self.stack.push(Node { next, data });
        if self.caret == at.anc {
            self.caret = index;
        }
        NodeId(index)
    }

    /// Removes the elements inserted since `snap`, except, with `keep`, those inserted after `keep`, which stay in
    /// list order; restores the links after `snap`'s cursor and anchor. Panics if it holds fewer elements than `snap`.
    /// Caller obligation: no purge since `snap` went below its element count; `keep` was inserted since `snap`.
    pub(crate) fn purge(&mut self, snap: ChainSnapshot, keep: Option<NodeId>) {
        assert!(snap.len <= self.stack.len(), "peggen: `Chain::purge` got a snapshot from a later point");
        let mut front = Vec::new();
        let mut back = Vec::new();
        if let Some(NodeId(keep)) = keep {
            let mut place = match snap.anc {
                NO_NODE => self.first,
                at => self.stack[at].next,
            };
            let mut older = false;
            while place != NO_NODE {
                let node = &self.stack[place];
                match place {
                    place if place < snap.len => older = true,
                    place if place > keep && older => back.push(node.data),
                    place if place > keep => front.push(node.data),
                    _ => {}
                }
                if place == self.caret {
                    break;
                }
                place = node.next;
            }
        }
        self.stack.truncate(snap.len);
        self.caret = snap.cur;
        match snap.cur {
            NO_NODE => self.first = NO_NODE,
            at => self.stack[at].next = NO_NODE,
        }
        match snap.anc {
            NO_NODE => self.first = snap.nxt,
            at => self.stack[at].next = snap.nxt,
        }
        for data in front.into_iter().rev() {
            self.insert(data, snap);
        }
        for data in back {
            let now = self.snapshot(None);
            self.insert(data, now);
        }
    }
}

impl<T: Copy> IntoIterator for Chain<T> {
    type Item = T;
    type IntoIter = read::Reader<T>;

    /// Its items in reading order, as a `Reader` that owns it.
    fn into_iter(self) -> read::Reader<T> {
        let place = match self.caret {
            NO_NODE => NO_NODE,
            _ => self.first,
        };
        read::Reader { chain: self, place }
    }
}

impl<T: Copy> Iterator for read::Reader<T> {
    type Item = T;

    /// The next item, then the one after it in list order; none after the cursor.
    fn next(&mut self) -> Option<T> {
        let node = self.chain.stack.get(self.place)?;
        self.place = if self.place == self.chain.caret { NO_NODE } else { node.next };
        Some(node.data)
    }
}
