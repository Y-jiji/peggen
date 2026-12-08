use crate::{Branch, Failable, Matcher, TGIx, VIx};
use rustc_hash::FxHashMap;

/// When a parse keeps decisions. `Hotness::default()` is `Hotness::new(1, 16)`; `Hotness::new(255, _)` keeps none,
/// as hits stop at 255.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotness {
    /// A place is hot once its hits pass this; only a hot place gives or keeps decisions.
    hits: u8,
    /// A hot run keeps its decision only with more forks than this.
    fork: usize,
}

/// Runs a call again for its hole: `Matcher::again::<Ty>`.
pub(crate) type Again<'a> = fn(&mut Matcher<'a>, TGIx, &'static [VIx], &'static [(Branch, Branch)]) -> Failable;
/// A repetition's separator or item.
pub(crate) type Step<'a> = fn(&mut Matcher<'a>) -> Failable;

/// What one parse remembers across calls: hits per place, and decisions at hot places. A place is the input left.
pub(crate) struct Memo<'a> {
    /// Hits per place, saturating.
    hit: Vec<u8>,
    /// Decisions per place, usually one.
    map: FxHashMap<usize, Vec<Entry<'a>>>,
    /// When a place is hot, and when a hot run keeps its decision.
    hot: Hotness,
    /// Whether `skip` gave a `Takes`, the only decision that makes a `Hole`.
    got: bool,
}

/// One kept decision: the `TGIx` of its call's group or of its repetition, and the decision.
struct Entry<'a> {
    owner: TGIx,
    known: Known<'a>,
}

/// A decision.
#[derive(Clone, Copy)]
pub(crate) enum Known<'a> {
    /// The call returned `Mismatch`.
    Fails,
    /// It took this many bytes with no message; the `Rerun` runs it again for its tags.
    Takes(usize, Rerun<'a>),
}

/// How `end` runs a decided call or repetition again.
#[derive(Clone, Copy)]
pub(crate) enum Rerun<'a> {
    /// A call: `again` of its type, with the group's list and kinds.
    Group(Again<'a>, &'static [VIx], &'static [(Branch, Branch)]),
    /// Items: separator, item, whether the separator comes first, most items left, and items it matched.
    Items(Step<'a>, Step<'a>, bool, usize, usize),
}

impl Hotness {
    /// A place is hot once its hits pass `hits`; a hot run keeps its decision with more forks than `forks`.
    pub const fn new(hits: u8, forks: usize) -> Hotness {
        Hotness { hits, fork: forks }
    }
}

impl Default for Hotness {
    /// `Hotness::new(1, 16)`.
    fn default() -> Hotness {
        Hotness::new(1, 16)
    }
}

impl<'a> Memo<'a> {
    /// No hits and no decisions, for an input of `len` bytes, with the thresholds `hot`.
    pub(crate) fn new(len: usize, hot: Hotness) -> Memo<'a> {
        Memo { hit: vec![0; len + 1], map: FxHashMap::default(), hot, got: false }
    }

    /// Counts a hit at `pos`; once `pos` is hot, the decision kept there for `owner`, if any, noting a `Takes` for
    /// `everskip`. Panics if `pos` is past the input given to `new`.
    pub(crate) fn skip(&mut self, pos: usize, owner: TGIx) -> Option<Known<'a>> {
        let hit = &mut self.hit[pos];
        *hit = hit.saturating_add(1);
        if *hit <= self.hot.hits {
            return None;
        }
        let known = self.map.get(&pos)?.iter().find(|entry| entry.owner == owner).map(|entry| entry.known);
        self.got |= matches!(known, Some(Known::Takes(..)));
        known
    }

    /// Whether `skip` ever gave a `Takes`; if not, the parse holds no `Hole`.
    pub(crate) fn everskip(&self) -> bool {
        self.got
    }

    /// Keeps `known` for `owner` at `pos` when `pos` is hot and `forks` passes `hot`'s; the first decision kept
    /// for `owner` there stays. Panics if `pos` is past the input given to `new`.
    pub(crate) fn cache(&mut self, pos: usize, owner: TGIx, known: Known<'a>, forks: usize) {
        if self.hit[pos] <= self.hot.hits || forks <= self.hot.fork {
            return;
        }
        let list = self.map.entry(pos).or_default();
        if list.iter().all(|entry| entry.owner != owner) {
            list.push(Entry { owner, known });
        }
    }
}
