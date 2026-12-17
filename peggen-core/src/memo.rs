use crate::ix::{ErrorMsg, Failable, TIx, VIx};
use alloc::vec::Vec;
use core::ops::Range;
use core::hash::BuildHasher;
use hashbrown::HashMap;
use rustc_hash::FxBuildHasher;

/// How many call key hashes `Memo::again` keeps, one per slot.
const HOT_SLOTS: usize = 1024;

/// **Memo** what `Matcher` keeps for docs/ARCH_MEMO.md; `default` keeps nothing.
/// * `tab` per (type, group, start): how the call ended, where, and its messages in `msg`.
/// * `rep` per (item, separator, position) a repetition's item ended at: the rest of the run.
/// * `grw` per (type, group, seed end) of a direct growth: the rest of the growth.
/// * `msg` the stored messages, each run's or growth's copied once.
/// * `kin` per start in a `tab` key, bit `TIx::slot(8)` of each type there; a lookup whose bit is clear skips
///   hashing.
/// * `has` per tail table above, `rep` then `grw`, the positions its lookups and keys hold; it stores only where it
///   was looked up twice, as one lookup there shows nothing will come back.
/// * `hot` per slot, the hash of the last call key whose run passed the threshold there; a second such run stores it.
#[derive(Default)]
pub(crate) struct Memo<'a> {
    tab: HashMap<(TIx, u128, usize), (Failable, usize, Range<usize>), FxBuildHasher>,
    rep: HashMap<(usize, usize, usize), RepeatTail, FxBuildHasher>,
    grw: HashMap<(TIx, u128, usize), GrowthTail, FxBuildHasher>,
    msg: Vec<ErrorMsg<'a>>,
    kin: Vec<u8>,
    has: [Seen; 2],
    hot: Vec<u64>,
}

/// **Seen** one table's positions, 2 bits each: 0 never looked up, 1 looked up once, 2 looked up twice or more, 3
/// in a key; a lookup at a position below 3 skips hashing.
/// * `bits` the states, 32 per word.
#[derive(Default)]
struct Seen {
    bits: Vec<u64>,
}

impl Seen {
    /// The state of `pos`.
    #[inline]
    fn get(&self, pos: usize) -> u64 {
        self.bits.get(pos >> 5).map_or(0, |word| word >> ((pos & 31) * 2) & 3)
    }

    /// Sets the state of `pos` to `state`, growing.
    #[inline]
    fn set(&mut self, pos: usize, state: u64) {
        if self.bits.len() <= pos >> 5 {
            self.bits.resize((pos >> 5) + 1, 0);
        }
        let (word, shift) = (&mut self.bits[pos >> 5], (pos & 31) * 2);
        *word = *word & !(3 << shift) | state << shift;
    }

    /// Counts a lookup at `pos`; whether `pos` is in a key.
    #[inline]
    fn visit(&mut self, pos: usize) -> bool {
        let state = self.get(pos);
        if state < 2 {
            self.set(pos, state + 1);
        }
        state == 3
    }

    /// Whether lookups came to `pos` twice, so an entry there may serve a third; always under `memo-all`.
    #[inline]
    fn warm(&self, pos: usize) -> bool {
        cfg!(feature = "memo-all") || self.get(pos) >= 2
    }

    /// Records a key at `pos`.
    fn keep(&mut self, pos: usize) {
        self.set(pos, 3);
    }
}

/// **RepeatTail** the rest of a repetition from one of its item ends.
/// * `end` where its last item ends.
/// * `cnt` how many items.
/// * `msg` their messages in `Memo::msg`.
struct RepeatTail {
    end: usize,
    cnt: usize,
    msg: Range<usize>,
}

/// **GrowthTail** the rest of a direct growth from one of its seed ends.
/// * `var` its last seed's variant.
/// * `end` its last seed's end.
/// * `cnt` how many rounds.
/// * `msg` their messages in `Memo::msg`.
struct GrowthTail {
    var: VIx,
    end: usize,
    cnt: usize,
    msg: Range<usize>,
}

impl<'a> Memo<'a> {
    /// Whether a call of `typ` starting at `pos` may be stored: `kin` holds its bit there.
    #[inline]
    pub(crate) fn stored(&self, typ: TIx, pos: usize) -> bool {
        self.kin.get(pos).is_some_and(|&kin| kin >> typ.slot(8) & 1 == 1)
    }

    /// The stored end of call `key`, (type, group, start): how it ended, where, and its messages.
    #[inline]
    pub(crate) fn call(&self, key: (TIx, u128, usize)) -> Option<(Failable, usize, &[ErrorMsg<'a>])> {
        if !self.stored(key.0, key.2) {
            return None;
        }
        let (out, end, msg) = self.tab.get(&key)?;
        Some((*out, *end, &self.msg[msg.clone()]))
    }

    /// Counts a run of call `key`, (type, group, start), that passed the threshold; whether one came before, so
    /// storing it may serve a third; always under `memo-all`. A slot keeps one key, so another key there can hide
    /// the one before.
    #[inline]
    pub(crate) fn again(&mut self, key: (TIx, u128, usize)) -> bool {
        if cfg!(feature = "memo-all") {
            return true;
        }
        if self.hot.is_empty() {
            self.hot.resize(HOT_SLOTS, 0);
        }
        let hash = FxBuildHasher.hash_one(key) | 1;
        let slot = &mut self.hot[(hash >> 32) as usize % HOT_SLOTS];
        let seen = *slot == hash;
        *slot = hash;
        seen
    }

    /// Stores call `key`'s end: how it ended, where, and a copy of `msgs`.
    pub(crate) fn keep(&mut self, key: (TIx, u128, usize), out: Failable, end: usize, msgs: &[ErrorMsg<'a>]) {
        let base = self.msg.len();
        self.msg.extend_from_slice(msgs);
        if self.kin.len() <= key.2 {
            self.kin.resize(key.2 + 1, 0);
        }
        self.kin[key.2] |= 1 << key.0.slot(8);
        self.tab.insert(key, (out, end, base..self.msg.len()));
    }

    /// The stored rest of repetition `key`, (item, separator, position): where its last item ends, how many items,
    /// and their messages; counts a lookup at the position.
    #[inline]
    pub(crate) fn tail(&mut self, key: (usize, usize, usize)) -> Option<(usize, usize, &[ErrorMsg<'a>])> {
        if !self.has[0].visit(key.2) {
            return None;
        }
        let tail = self.rep.get(&key)?;
        Some((tail.end, tail.cnt, &self.msg[tail.msg.clone()]))
    }

    /// Stores the tails of a run of repetition `key`, (item, separator), that ends at `end` after `total` items: per
    /// mark `(position, items so far, message count)` looked up twice, the rest. `msgs` are the messages so far;
    /// those from the first stored mark on are copied once. Panics if a mark counts more messages than `msgs` holds.
    pub(crate) fn tails(
        &mut self, key: (usize, usize), end: usize, total: usize, marks: &[(usize, usize, usize)],
        msgs: &[ErrorMsg<'a>],
    ) {
        let seen = &mut self.has[0];
        let Some(from) = marks.iter().position(|mark| seen.warm(mark.0)) else {
            return;
        };
        let (base, first) = (self.msg.len(), marks[from].2);
        self.msg.extend_from_slice(&msgs[first..]);
        for &(at, done, msg) in &marks[from..] {
            if !seen.warm(at) {
                continue;
            }
            let tail = RepeatTail { end, cnt: total - done, msg: base + msg - first..self.msg.len() };
            seen.keep(at);
            self.rep.insert((key.0, key.1, at), tail);
        }
    }

    /// The stored rest of direct growth `key`, (type, group, seed end): its last seed's variant and end, how many
    /// rounds, and their messages; counts a lookup at the seed end.
    #[inline]
    pub(crate) fn growth(&mut self, key: (TIx, u128, usize)) -> Option<(VIx, usize, usize, &[ErrorMsg<'a>])> {
        if !self.has[1].visit(key.2) {
            return None;
        }
        let tail = self.grw.get(&key)?;
        Some((tail.var, tail.end, tail.cnt, &self.msg[tail.msg.clone()]))
    }

    /// Stores the tails of a direct growth `key`, (type, group), whose last seed is `last`, (variant, end), after
    /// `total` rounds: per mark `(seed end, rounds so far, message count)`, the rest; `msgs` and marks as in `tails`.
    pub(crate) fn growths(
        &mut self, key: (TIx, u128), last: (VIx, usize), total: usize, marks: &[(usize, usize, usize)],
        msgs: &[ErrorMsg<'a>],
    ) {
        let seen = &mut self.has[1];
        let Some(from) = marks.iter().position(|mark| seen.warm(mark.0)) else {
            return;
        };
        let (base, first) = (self.msg.len(), marks[from].2);
        self.msg.extend_from_slice(&msgs[first..]);
        for &(at, done, msg) in &marks[from..] {
            if !seen.warm(at) {
                continue;
            }
            let tail = GrowthTail { var: last.0, end: last.1, cnt: total - done, msg: base + msg - first..self.msg.len() };
            seen.keep(at);
            self.grw.insert((key.0, key.1, at), tail);
        }
    }
}
