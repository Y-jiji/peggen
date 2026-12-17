use crate::ix::{ErrorMsg, Failable, TIx, VIx};
use alloc::vec::Vec;
use core::ops::Range;
use hashbrown::HashMap;
use rustc_hash::FxBuildHasher;

/// **Memo** what `Matcher` keeps for docs/ARCH_MEMO.md; `default` keeps nothing.
/// * `tab` per (type, group, start): how the call ended, where, and its messages in `msg`.
/// * `rep` per (item, separator, position) a repetition's item ended at: the rest of the run.
/// * `grw` per (type, group, seed end) of a direct growth: the rest of the growth.
/// * `msg` the stored messages, each run's or growth's copied once.
#[derive(Default)]
pub(crate) struct Memo<'a> {
    tab: HashMap<(TIx, u128, usize), (Failable, usize, Range<usize>), FxBuildHasher>,
    rep: HashMap<(usize, usize, usize), RepeatTail, FxBuildHasher>,
    grw: HashMap<(TIx, u128, usize), GrowthTail, FxBuildHasher>,
    msg: Vec<ErrorMsg<'a>>,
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
    /// The stored end of call `key`, (type, group, start): how it ended, where, and its messages.
    pub(crate) fn call(&self, key: (TIx, u128, usize)) -> Option<(Failable, usize, &[ErrorMsg<'a>])> {
        let (out, end, msg) = self.tab.get(&key)?;
        Some((*out, *end, &self.msg[msg.clone()]))
    }

    /// Stores call `key`'s end: how it ended, where, and a copy of `msgs`.
    pub(crate) fn keep(&mut self, key: (TIx, u128, usize), out: Failable, end: usize, msgs: &[ErrorMsg<'a>]) {
        let base = self.msg.len();
        self.msg.extend_from_slice(msgs);
        self.tab.insert(key, (out, end, base..self.msg.len()));
    }

    /// The stored rest of repetition `key`, (item, separator, position): where its last item ends, how many items,
    /// and their messages.
    pub(crate) fn tail(&self, key: (usize, usize, usize)) -> Option<(usize, usize, &[ErrorMsg<'a>])> {
        let tail = self.rep.get(&key)?;
        Some((tail.end, tail.cnt, &self.msg[tail.msg.clone()]))
    }

    /// Stores the tails of a run of repetition `key`, (item, separator), that ends at `end` after `total` items: per
    /// mark `(position, items so far, message count)`, the rest. `msgs` are the messages recorded so far; those from
    /// the first mark on are copied once. Panics if a mark counts more messages than `msgs` holds.
    pub(crate) fn tails(
        &mut self, key: (usize, usize), end: usize, total: usize, marks: &[(usize, usize, usize)],
        msgs: &[ErrorMsg<'a>],
    ) {
        let Some(&(_, _, first)) = marks.first() else {
            return;
        };
        let base = self.msg.len();
        self.msg.extend_from_slice(&msgs[first..]);
        for &(at, done, msg) in marks {
            let tail = RepeatTail { end, cnt: total - done, msg: base + msg - first..self.msg.len() };
            self.rep.insert((key.0, key.1, at), tail);
        }
    }

    /// The stored rest of direct growth `key`, (type, group, seed end): its last seed's variant and end, how many
    /// rounds, and their messages.
    pub(crate) fn growth(&self, key: (TIx, u128, usize)) -> Option<(VIx, usize, usize, &[ErrorMsg<'a>])> {
        let tail = self.grw.get(&key)?;
        Some((tail.var, tail.end, tail.cnt, &self.msg[tail.msg.clone()]))
    }

    /// Stores the tails of a direct growth `key`, (type, group), whose last seed is `last`, (variant, end), after
    /// `total` rounds: per mark `(seed end, rounds so far, message count)`, the rest; `msgs` as in `tails`.
    pub(crate) fn growths(
        &mut self, key: (TIx, u128), last: (VIx, usize), total: usize, marks: &[(usize, usize, usize)],
        msgs: &[ErrorMsg<'a>],
    ) {
        let Some(&(_, _, first)) = marks.first() else {
            return;
        };
        let base = self.msg.len();
        self.msg.extend_from_slice(&msgs[first..]);
        for &(at, done, msg) in marks {
            let tail = GrowthTail { var: last.0, end: last.1, cnt: total - done, msg: base + msg - first..self.msg.len() };
            self.grw.insert((key.0, key.1, at), tail);
        }
    }
}
