use alloc::vec::Vec;

/// Items in reading order. They are stored in push order; links let an item pushed later be read before earlier ones.
/// A rewind drops the items pushed since.
pub(crate) struct Chain<T> {
    /// Every item pushed and not rewound, in push order.
    stack: Vec<Node<T>>,
    /// The first item in reading order, or `NO_NODE`.
    first: usize,
    /// The last item in reading order up to the current point, or `NO_NODE`.
    trail: usize,
}

/// One item and the item read after it.
struct Node<T> {
    /// The item read after it.
    next: usize,
    /// The item.
    data: T,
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

/// A point in a `Chain`: how many items it held, and which one was last in reading order.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Snapshot {
    stack: usize,
    trail: usize,
}

/// Stands for "no item" in `first`, `trail` and `next`.
const NO_NODE: usize = usize::MAX;

impl<T> Chain<T> {
    /// No items.
    pub(crate) fn new() -> Self {
        Chain { stack: Vec::new(), first: NO_NODE, trail: NO_NODE }
    }

    /// The current point.
    pub(crate) fn snapshot(&self) -> Snapshot {
        Snapshot { stack: self.stack.len(), trail: self.trail }
    }

    /// Appends `data` and links it, in reading order, right before every item read since `snap`; with the current
    /// snapshot, that is the end of the reading order. Panics if `snap` holds more items than the chain.
    /// Caller obligation: `snap` was taken by a scope, repetition or call that is still running.
    pub(crate) fn push(&mut self, data: T, snap: Snapshot) {
        let index = self.stack.len();
        assert!(snap.stack <= index, "peggen: `Chain::push` got a snapshot from a later point");
        if self.trail == snap.trail {
            self.stack.push(Node { next: NO_NODE, data });
            match self.trail {
                NO_NODE => self.first = index,
                trail => self.stack[trail].next = index,
            }
            self.trail = index;
            return;
        }
        let next = match snap.trail {
            NO_NODE => core::mem::replace(&mut self.first, index),
            trail => core::mem::replace(&mut self.stack[trail].next, index),
        };
        self.stack.push(Node { next, data });
    }

    /// Unlinks the items since `from` from the reading order and keeps them in place: the current point keeps its
    /// push position, and reading ends at `from`'s trail, so pushes go after them. `attach` links them back. Panics
    /// if `from` lies past the current point.
    pub(crate) fn detach(&mut self, from: Snapshot) {
        assert!(from.stack <= self.stack.len(), "peggen: `Chain::detach` got a snapshot from a later point");
        self.trail = from.trail;
    }

    /// Links the subtree pushed right before `after`, which `detach` unlinked, at the current point, and moves the
    /// current point to `after`. Panics unless the current point holds exactly the items `after` holds.
    pub(crate) fn attach(&mut self, after: Snapshot) {
        assert!(after.stack == self.stack.len() && after.stack > 0, "peggen: `Chain::attach` got another point");
        let root = after.stack - 1;
        match self.trail {
            NO_NODE => self.first = root,
            trail => self.stack[trail].next = root,
        }
        self.trail = after.trail;
    }

    /// Drops every item pushed since `snap` and moves the current point back to it. Panics if `snap` lies past the
    /// current point.
    pub(crate) fn rewind(&mut self, snap: Snapshot) {
        assert!(snap.stack <= self.stack.len(), "peggen: `Chain::rewind` got a snapshot from a later point");
        self.stack.truncate(snap.stack);
        self.trail = snap.trail;
    }
}

impl<T: Copy> IntoIterator for Chain<T> {
    type Item = T;
    type IntoIter = read::Reader<T>;

    /// Its items in reading order, as a `Reader` that owns it.
    fn into_iter(self) -> read::Reader<T> {
        let place = match self.trail {
            NO_NODE => NO_NODE,
            _ => self.first,
        };
        read::Reader { chain: self, place }
    }
}

impl<T: Copy> Iterator for read::Reader<T> {
    type Item = T;

    /// The next item, then the one read after it; none after the last item of the reading order, since `trail`'s
    /// link may point at a cleared item.
    fn next(&mut self) -> Option<T> {
        let node = self.chain.stack.get(self.place)?;
        self.place = if self.place == self.chain.trail { NO_NODE } else { node.next };
        Some(node.data)
    }
}
