use alloc::vec::Vec;

/// Items in reading order. They are stored in push order; links let an item pushed later be read before earlier ones.
/// A rewind only moves the current point back: the items past it stay, for `ahead`, until a push clears them.
/// `open` and `close` replace one item with the items pushed between them.
pub(crate) struct Chain<T> {
    /// Every item pushed and not cleared, in push order; the items past `limit` are old ones.
    stack: Vec<Node<T>>,
    /// The first item in reading order, or `NO_NODE`.
    first: usize,
    /// The last item in reading order up to the current point, or `NO_NODE`.
    trail: usize,
    /// How many items of `stack` lie before the current point.
    limit: usize,
}

/// One item, the item read after it, and the size of its subtree.
struct Node<T> {
    /// The item read after it.
    next: usize,
    /// How many items its subtree spans in push order, itself last: from where its first-read child's subtree
    /// starts, which lies below its snapshot when that child is a subtree `attach` linked.
    /// Stale for an item whose subtree held an item `open` unlinked; `ahead` and `skip` read sizes only past the
    /// current point, where no such item lies.
    size: usize,
    /// The item.
    data: T,
}

/// Where `Chain::open` starts looking: right after an item in reading order, or at the front.
#[derive(Clone, Copy)]
pub(crate) struct Scan {
    /// The item read right before it, or `NO_NODE` at the front.
    place: usize,
}

/// An item `Chain::open` unlinked, for `Chain::close`.
pub(crate) struct Gap {
    /// The item read before it, or `NO_NODE` if it was first.
    front: usize,
    /// The item read after it, or `NO_NODE` if it was last.
    after: usize,
    /// The last item in reading order, or `NO_NODE` if that was the unlinked one.
    trail: usize,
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

/// The old items past a chain's current point, one per subtree, in reading order.
pub(crate) struct Ahead<'c, T> {
    /// The chain read.
    chain: &'c Chain<T>,
    /// The next item to give, or `NO_NODE`.
    place: usize,
    /// Where that item's subtree must start in `stack`, for it to follow the item given before.
    start: usize,
}

/// A point in a `Chain`: how many items it held, and which one was last in reading order.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Snapshot {
    stack: usize,
    trail: usize,
}

/// Stands for "no item" in `first`, `trail` and `next`.
const NO_NODE: usize = usize::MAX;

impl Scan {
    /// The front of any chain's reading order.
    pub(crate) const FRONT: Scan = Scan { place: NO_NODE };
}

impl<T> Chain<T> {
    /// No items.
    pub(crate) fn new() -> Self {
        Chain { stack: Vec::new(), first: NO_NODE, trail: NO_NODE, limit: 0 }
    }

    /// The current point; the old items lie past it.
    pub(crate) fn snapshot(&self) -> Snapshot {
        Snapshot { stack: self.limit, trail: self.trail }
    }

    /// Clears every item past the current point, then appends `data` and links it, in reading order, right before
    /// every item read since `snap`, spanning them in push order; a leaf if none was.
    /// With the current snapshot, that is the end of the reading order.
    /// Panics if `snap` holds more items than the chain.
    /// Caller obligation: `snap` was taken by a scope, repetition or call that is still running.
    pub(crate) fn push(&mut self, data: T, snap: Snapshot) {
        self.settle();
        let index = self.stack.len();
        assert!(snap.stack <= index, "peggen: `Chain::push` got a snapshot from a later point");
        self.limit = index + 1;
        if self.trail == snap.trail {
            self.stack.push(Node { next: NO_NODE, size: 1, data });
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
        let low = snap.stack.min(next + 1 - self.stack[next].size);
        self.stack.push(Node { next, size: index - low + 1, data });
    }

    /// Unlinks the items since `from` from the reading order and keeps them in place: the current point keeps its
    /// push position, and reading ends at `from`'s trail, so pushes go after them. `attach` links them back. Panics
    /// if `from` lies past the current point.
    pub(crate) fn detach(&mut self, from: Snapshot) {
        assert!(from.stack <= self.limit, "peggen: `Chain::detach` got a snapshot from a later point");
        self.trail = from.trail;
    }

    /// Links the subtree pushed right before `after`, which `detach` unlinked, at the current point, and moves the
    /// current point to `after`. Panics unless the current point holds exactly the items `after` holds.
    pub(crate) fn attach(&mut self, after: Snapshot) {
        assert!(after.stack == self.limit && after.stack > 0, "peggen: `Chain::attach` got another point");
        let root = after.stack - 1;
        match self.trail {
            NO_NODE => self.first = root,
            trail => self.stack[trail].next = root,
        }
        self.trail = after.trail;
    }

    /// Moves the current point back to `snap`; every item pushed since stays as an old item. Panics if `snap` lies
    /// past the current point.
    pub(crate) fn rewind(&mut self, snap: Snapshot) {
        assert!(snap.stack <= self.limit, "peggen: `Chain::rewind` got a snapshot from a later point");
        self.limit = snap.stack;
        self.trail = snap.trail;
    }

    /// The old items past the current point, one per subtree, in reading order.
    pub(crate) fn ahead(&self) -> Ahead<'_, T> {
        let place = match self.trail {
            NO_NODE => self.first,
            trail => self.stack[trail].next,
        };
        Ahead { chain: self, place, start: self.limit }
    }

    /// Moves the current point past the first item `ahead` gives, with its subtree. Panics if it gives none.
    pub(crate) fn skip(&mut self) {
        let place = {
            let mut ahead = self.ahead();
            assert!(ahead.next().is_some(), "peggen: `Chain::skip` found no old item past the current point");
            ahead.start - 1
        };
        self.trail = self.last(place);
        self.limit = place + 1;
    }

    /// Clears every item past the current point.
    pub(crate) fn settle(&mut self) {
        self.stack.truncate(self.limit);
    }

    /// The last item in reading order of the subtree of `root`: down its last children, to one of size 1.
    fn last(&self, root: usize) -> usize {
        let mut place = root;
        while self.stack[place].size > 1 {
            place -= 1;
        }
        place
    }

    /// Clears the items past the current point; walks the reading order from `from` to the first item `find`
    /// accepts, unlinks it, and moves the current point to where it was, so pushes take its place. Returns a copy of
    /// it and a `Gap`; `None` if none. Caller obligation: `close` takes the `Gap` before the next `open`;
    /// meanwhile, only snapshots taken after this call are used.
    pub(crate) fn open(&mut self, from: Scan, find: impl Fn(&T) -> bool) -> Option<(T, Gap)>
    where
        T: Copy,
    {
        self.settle();
        if self.trail == NO_NODE || from.place == self.trail {
            return None;
        }
        let mut front = from.place;
        let mut place = match front {
            NO_NODE => self.first,
            front => self.stack[front].next,
        };
        loop {
            let last = place == self.trail;
            let node = &self.stack[place];
            if find(&node.data) {
                let data = node.data;
                let (after, trail) = if last { (NO_NODE, NO_NODE) } else { (node.next, self.trail) };
                match front {
                    NO_NODE => self.first = after,
                    front => self.stack[front].next = after,
                }
                self.trail = front;
                return Some((data, Gap { front, after, trail }));
            }
            if last {
                return None;
            }
            front = place;
            place = node.next;
        }
    }

    /// Links the last item pushed since `open` gave `gap`, or the item before the unlinked one if none, to the item
    /// after it; clears the items past the current point and moves it back to the end of the reading order. Returns
    /// where the next `open` starts: right before the items pushed since, so those are searched too.
    /// Caller obligation: as `open`.
    pub(crate) fn close(&mut self, gap: Gap) -> Scan {
        self.settle();
        match self.trail {
            NO_NODE => self.first = gap.after,
            trail => self.stack[trail].next = gap.after,
        }
        if gap.trail != NO_NODE {
            self.trail = gap.trail;
        }
        Scan { place: gap.front }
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

impl<'c, T> Iterator for Ahead<'c, T> {
    type Item = &'c T;

    /// The next old item, if its subtree starts at `start`; then the one read after its subtree.
    fn next(&mut self) -> Option<&'c T> {
        let stack = &self.chain.stack;
        let node = stack.get(self.place)?;
        if self.place < self.start || self.place + 1 != self.start + node.size {
            self.place = NO_NODE;
            return None;
        }
        let last = self.chain.last(self.place);
        self.start = self.place + 1;
        self.place = stack[last].next;
        Some(&node.data)
    }
}
