use crate::ix::{TIx, VIx};
use crate::grammar::TypeReach;
use crate::{MatchGroup, MatchType};
use crate::rpn::Checkpoint;
use alloc::vec::Vec;

/// **Frame** one entry of `CallStack`: what `trypush` made it with, its seed, what `seek`s found, its cost.
/// * `typ`, `set`, `pos` its non-terminal, group and start.
/// * `var` its seed's variant; none before the first `seed`.
/// * `end`, `err`, `rpn` its seed's end, message count and checkpoint; before the first `seed`, those it was made with.
/// * `hit` how many `seek`s, alone or in `trypush`, found it.
/// * `cnt` its `varcnt`: what `count` and `pop` added.
/// * `rec` the start of the latest entry, it or below, whose type has a marked variant; `usize::MAX` if none. Only
///   such entries are found by `seek` or count for `reach`, so neither looks at a start other than `rec`.
#[derive(Clone, Copy)]
struct Frame {
    typ: TIx,
    set: u128,
    pos: usize,
    var: Option<VIx>,
    end: usize,
    err: usize,
    rpn: Checkpoint,
    hit: usize,
    cnt: usize,
    rec: usize,
}

/// **CallStack** the call stack of docs/ARCH_STACK.md; `default` has no entries.
/// * `run` the entries, bottom first; starts never decrease upward.
#[derive(Default)]
pub(crate) struct CallStack {
    run: Vec<Frame>,
}

impl CallStack {
    /// `seek`, then on `Ok(None)` pushes an entry of `Ty` in group `set` at `pos`, with message count `err` and
    /// checkpoint `rpn`. Panics if `pos` is before the top's start.
    #[inline]
    pub(crate) fn trypush<Ty: MatchType>(&mut self, set: u128, pos: usize, err: usize, rpn: Checkpoint)
        -> Result<Option<usize>, ()> {
        let (typ, loops) = const {
            (<Ty as MatchGroup<0>>::TYPEANALYSIS.ident, <Ty as MatchGroup<0>>::TYPEANALYSIS.loops)
        };
        let (base, near) = self.run.last().map_or((0, usize::MAX), |top| (top.pos, top.rec));
        assert!(pos >= base, "peggen: `CallStack::trypush` got a start before the top's");
        let found = self.seek::<Ty>(set, pos);
        if found == Ok(None) {
            let rec = if loops { pos } else { near };
            self.run.push(Frame { typ, set, pos, var: None, end: pos, err, rpn, hit: 0, cnt: 0, rec });
        }
        found
    }

    /// With `E` the latest entry of `Ty` at `pos`, found only if `Ty` has a marked variant: counts one find of `E`;
    /// `Ok(Some(E.end))` if `E`'s variant is in `set` (the caller reads `E`'s seed in place); `Err(())` if
    /// `set = E.set`; else, or with no `E`, `Ok(None)`. Requires `set ⊆ E.set`, which `choose` meets by
    /// `analyzemonotone` at compile time.
    #[inline]
    pub(crate) fn seek<Ty: MatchType>(&mut self, set: u128, pos: usize) -> Result<Option<usize>, ()> {
        let (typ, loops) = const {
            (<Ty as MatchGroup<0>>::TYPEANALYSIS.ident, <Ty as MatchGroup<0>>::TYPEANALYSIS.loops)
        };
        let look = loops && self.run.last().is_some_and(|top| top.rec == pos);
        let mut here = self.run.iter_mut().rev().take_while(|frame| look && frame.pos == pos);
        let Some(entry) = here.find(|frame| frame.typ == typ) else {
            return Ok(None);
        };
        entry.hit += 1;
        if entry.var.is_some_and(|var| set & var.bit() != 0) {
            return Ok(Some(entry.end));
        }
        if set == entry.set { Err(()) } else { Ok(None) }
    }

    /// Removes the top, adds `1` if `memo`, else its `varcnt`, to the new top's; returns its `(end, err, rpn)`.
    /// Panics if empty.
    #[inline]
    pub(crate) fn pop(&mut self, memo: bool) -> (usize, usize, Checkpoint) {
        let top = self.run.pop().expect("peggen: `CallStack::pop` on an empty stack");
        if let Some(next) = self.run.last_mut() {
            next.cnt += if memo { 1 } else { top.cnt };
        }
        (top.end, top.err, top.rpn)
    }

    /// Sets the top's variant to `var` and its `(end, err, rpn)` to these. Panics if empty, if `var` is outside its
    /// group, or if it has a seed and `end` is not past it.
    #[inline]
    pub(crate) fn seed(&mut self, var: VIx, end: usize, err: usize, rpn: Checkpoint) {
        let top = self.run.last_mut().expect("peggen: `CallStack::seed` on an empty stack");
        let inside = top.set & var.bit() != 0;
        assert!(inside, "peggen: `CallStack::seed` got a variant outside the top's group");
        assert!(end > top.end || top.var.is_none(), "peggen: `CallStack::seed` got a seed no longer than the last");
        (top.var, top.end, top.err, top.rpn) = (Some(var), end, err, rpn);
    }

    /// Adds `varcnt` to the top's; does nothing if empty.
    #[inline]
    pub(crate) fn count(&mut self, varcnt: usize) {
        if let Some(top) = self.run.last_mut() {
            top.cnt += varcnt;
        }
    }

    /// Takes `varcnt` back from the top's `varcnt`, for a call with no entry that `count` charged it for and that
    /// the memo stores; does nothing if empty. Panics if the top has counted less.
    #[inline]
    pub(crate) fn uncount(&mut self, varcnt: usize) {
        if let Some(top) = self.run.last_mut() {
            top.cnt = top.cnt.checked_sub(varcnt).expect("peggen: `CallStack::uncount` past the top's count");
        }
    }

    /// Counts one `trypush` finding the top, as a skipped call would; does nothing if empty.
    #[inline]
    pub(crate) fn poke(&mut self) {
        if let Some(top) = self.run.last_mut() {
            top.hit += 1;
        }
    }

    /// The top's `(pos, end, err, rpn, hitcnt, varcnt)`; none if empty.
    #[inline]
    pub(crate) fn top(&self) -> Option<(usize, usize, usize, Checkpoint, usize, usize)> {
        self.run.last().map(|top| (top.pos, top.end, top.err, top.rpn, top.hit, top.cnt))
    }

    /// Whether an entry below the top, at the top's start, is a type that `Type`'s variants in `mask` reach
    /// (`TypeAnalysis::reach`), not counting entries of `Type`; false if empty.
    pub(crate) fn reach<Type: MatchType>(&self, mask: u128) -> bool {
        let Some((top, below)) = self.run.split_last() else {
            return false;
        };
        Self::scan::<Type>(below, mask, top.pos)
    }

    /// `reach` for a call of `Type` in group `mask` at `pos` that has no entry, so every entry is below it.
    pub(crate) fn above<Type: MatchType>(&self, mask: u128, pos: usize) -> bool {
        Self::scan::<Type>(&self.run, mask, pos)
    }

    /// Whether an entry of `below` at `pos` is a type other than `Type` that `Type` reaches in group `mask`.
    fn scan<Type: MatchType>(below: &[Frame], mask: u128, pos: usize) -> bool {
        let (table, own): (&TypeReach, TIx) = const {
            (&{ <Type as MatchGroup<0>>::TYPEANALYSIS.reach }, <Type as MatchGroup<0>>::TYPEANALYSIS.ident)
        };
        if below.last().is_none_or(|next| next.rec != pos) {
            return false;
        }
        let mut here = below.iter().rev().take_while(|frame| frame.pos == pos);
        here.any(|frame| frame.typ != own && table.via(frame.typ) & mask != 0)
    }
}

#[cfg(test)]
mod correct {
    use super::CallStack;
    use crate::ix::VIx;
    use crate::grammar::TypeNode;
    use crate::grammar::fixture::{HIP, HOP, Hip, Hop, TOP, Top, naive};
    use crate::{MatchGroup, MatchType};
    use crate::rpn::{Checkpoint, RPNList};
    use alloc::vec::Vec;

    /// One entry of the naive model: type, group, start, seed variant, end, messages, checkpoint, making, varcnt.
    type Naive = (usize, u128, usize, Option<u16>, usize, usize, usize, usize, usize);

    /// Fuzzes `trypush`, `seek`, `seed`, `count`, `pop`, `top` and `reach` over the fixture's 3 types, groups inside
    /// the latest entry's of their type at their start, and few starts; after each operation, the results equal a
    /// naive rebuild, `reach` the fixture's naive closure.
    /// SADDLER: SHAME(TALLFUNC)
    #[test]
    fn stream() {
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        let mut roll = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        let mut list = RPNList::<u32>::new();
        let ckpts: Vec<Checkpoint> = (0..64).map(|at| {
            let mut ckpt = list.ckpt(Checkpoint::default());
            list.push(at, &mut ckpt);
            ckpt
        }).collect();
        let nodes: [&'static TypeNode; 3] = [&HOP, &HIP, &TOP];
        let marks = [
            <Hop as MatchGroup<0>>::TYPEANALYSIS.loops, <Hip as MatchGroup<0>>::TYPEANALYSIS.loops,
            <Top as MatchGroup<0>>::TYPEANALYSIS.loops,
        ];
        let sizes = [HOP.2.len(), HIP.2.len(), TOP.2.len()];
        let names = [Hop::TYPEPATH, Hip::TYPEPATH, Top::TYPEPATH];
        for _ in 0..3000 {
            let mut stack = CallStack::default();
            let mut model: Vec<Naive> = Vec::new();
            let mut finds: Vec<(usize, usize)> = Vec::new();
            let mut clock = 0;
            for _ in 0..roll(40) {
                clock += 1;
                let base = model.last().map_or(0, |top| top.2);
                let op = roll(6);
                match op {
                    0 | 1 | 5 => {
                        let (typ, pos) = (roll(3), base + roll(3) / 2);
                        let (mut set, err, rpn) = (1 + roll((1 << sizes[typ]) - 1) as u128, roll(9), roll(64));
                        let shown = |entry: &Naive| marks[entry.0] && entry.0 == typ && entry.2 == pos;
                        let want = match model.iter().rposition(shown) {
                            Some(at) if model[at..].iter().all(|entry| entry.2 == pos) => {
                                let entry = model[at];
                                finds.push((entry.7, at));
                                set = if set & entry.1 == 0 { entry.1 } else { set & entry.1 };
                                if entry.3.is_some_and(|var| set >> var & 1 == 1) {
                                    Ok(Some(entry.4))
                                } else if set == entry.1 {
                                    Err(())
                                } else {
                                    Ok(None)
                                }
                            }
                            _ => Ok(None),
                        };
                        if want == Ok(None) && op != 5 {
                            model.push((typ, set, pos, None, pos, err, rpn, clock, 0));
                        }
                        let got = match (typ, op) {
                            (0, 5) => stack.seek::<Hop>(set, pos),
                            (1, 5) => stack.seek::<Hip>(set, pos),
                            (_, 5) => stack.seek::<Top>(set, pos),
                            (0, _) => stack.trypush::<Hop>(set, pos, err, ckpts[rpn]),
                            (1, _) => stack.trypush::<Hip>(set, pos, err, ckpts[rpn]),
                            _ => stack.trypush::<Top>(set, pos, err, ckpts[rpn]),
                        };
                        assert!(got == want, "trypush or seek");
                    }
                    2 if !model.is_empty() => {
                        let top = model.len() - 1;
                        let vars: Vec<u16> = (0..8).filter(|var| model[top].1 >> var & 1 == 1).collect();
                        let var = vars[roll(vars.len())];
                        let (end, err, rpn) = (model[top].4 + 1 + roll(3), roll(9), roll(64));
                        (model[top].3, model[top].4, model[top].5, model[top].6) = (Some(var), end, err, rpn);
                        stack.seed(VIx::low(1 << var), end, err, ckpts[rpn]);
                    }
                    3 if !model.is_empty() => {
                        let memo = roll(2) == 1;
                        let entry = model.pop().expect("not empty");
                        if let Some(next) = model.last_mut() {
                            next.8 += if memo { 1 } else { entry.8 };
                        }
                        assert!(stack.pop(memo) == (entry.4, entry.5, ckpts[entry.6]), "pop");
                    }
                    4 => {
                        let more = roll(5);
                        if let Some(top) = model.last_mut() {
                            top.8 += more;
                        }
                        stack.count(more);
                    }
                    _ => {}
                }
                let want = model.last().map(|top| {
                    let hit = finds.iter().filter(|find| find.0 == top.7 && find.1 == model.len() - 1).count();
                    (top.2, top.4, top.5, ckpts[top.6], hit, top.8)
                });
                assert!(stack.top() == want, "top");
                let typ = roll(3);
                let mask = 1 + roll((1 << sizes[typ]) - 1) as u128;
                let reached = naive(nodes[typ], mask);
                let want = model.split_last().is_some_and(|(top, below)| {
                    let mut here = below.iter().rev().take_while(|entry| entry.2 == top.2);
                    here.any(|entry| entry.0 != typ && marks[entry.0] && reached.contains(&names[entry.0]))
                });
                let got = match typ {
                    0 => stack.reach::<Hop>(mask),
                    1 => stack.reach::<Hip>(mask),
                    _ => stack.reach::<Top>(mask),
                };
                assert!(got == want, "reach");
            }
        }
    }
}
