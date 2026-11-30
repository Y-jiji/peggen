/// Items in reading order. They are stored in push order; links let an item pushed later be read before earlier ones.
/// A rewind only moves the current point back: the items past it stay, for `ahead`, until a push clears them.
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
    /// How many items it was linked before, itself included: the items of its subtree.
    size: usize,
    /// The item.
    data: T,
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
    /// every item pushed since `snap`.
    /// With the current snapshot, that is the end of the reading order.
    /// Panics if `snap` holds more items than the chain.
    /// Caller obligation: `snap` was taken by a scope, repetition or call that is still running.
    pub(crate) fn push(&mut self, data: T, snap: Snapshot) {
        self.settle();
        let index = self.stack.len();
        assert!(snap.stack <= index, "peggen: `Chain::push` got a snapshot from a later point");
        let size = index - snap.stack + 1;
        self.limit = index + 1;
        if snap.stack == index {
            self.stack.push(Node { next: NO_NODE, size, data });
            match self.trail {
                NO_NODE => self.first = index,
                trail => self.stack[trail].next = index,
            }
            self.trail = index;
            return;
        }
        let next = match snap.trail {
            NO_NODE => std::mem::replace(&mut self.first, index),
            trail => std::mem::replace(&mut self.stack[trail].next, index),
        };
        self.stack.push(Node { next, size, data });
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

    /// The items in reading order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &T> {
        let mut place = self.first;
        let mut done = self.trail == NO_NODE;
        std::iter::from_fn(move || {
            if done {
                return None;
            }
            let node = &self.stack[place];
            done = place == self.trail;
            place = node.next;
            Some(&node.data)
        })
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
