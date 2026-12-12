use crate::chain::{self, Chain};
use crate::TGIx;
use alloc::vec::Vec;

/// Calls of variant groups still running, outermost first, one entry each, so it holds O(depth). Its `enter` is the
/// prolog of every call: loop detection, and taking a growing call's match so far.
pub(crate) struct CallStack {
    /// The entries, outermost first. Rewinding leaves them alone.
    calls: Vec<Call>,
}

/// One running call of a variant group.
struct Call {
    /// The type and the ordered variants this call tries.
    group: TGIx,
    /// Input left where it started, after `Ty::head`.
    place: usize,
    /// What loop detection found for it.
    stage: Stage,
    /// Forks so far, those of its ended inner calls included: a fork is a variant tried or an item started.
    forks: usize,
}

/// What loop detection found for one running call.
enum Stage {
    /// No call of its group started at its place inside it.
    Fresh,
    /// One did, so it grows after its first match; such an inner call mismatches.
    Marked,
    /// It replays variants with this match so far; such an inner call takes it.
    Seeded(Seed),
}

/// A growing call's match so far, its tags left in place: the point it was detached at, the point right after it,
/// and the length of its text.
pub(crate) struct Seed {
    /// The stack as `Chain::detach` left it: the push position after the match, the reading order before it.
    pub(crate) front: chain::Snapshot,
    /// The stack right after the match.
    pub(crate) after: chain::Snapshot,
    /// The length of the match's text.
    pub(crate) width: usize,
}

/// What `CallStack::enter` decided for a call.
pub(crate) enum Prolog {
    /// It took a running call's seed, `Chain::attach`ed; the call eats this many bytes and succeeds.
    Takes(usize),
    /// A call of its group runs at its place; the call mismatches.
    Loops,
    /// It pushed a `Fresh` entry; the call runs.
    Enters,
}

impl CallStack {
    /// No entries.
    pub(crate) fn new() -> Self {
        CallStack { calls: Vec::new() }
    }

    /// The prolog of a call of `group` at `place`. If one runs there: `Takes` after `Chain::attach`ing its seed,
    /// when it holds one and `stack` read nothing since the seed was detached; else marks it, `Loops`. Else pushes a
    /// `Fresh` entry, `Enters`.
    pub(crate) fn enter<T>(&mut self, group: TGIx, place: usize, stack: &mut Chain<T>) -> Prolog {
        let found = self.calls.iter_mut().rev().take_while(|call| call.place == place).find(|call| call.group == group);
        let Some(call) = found else {
            self.calls.push(Call { group, place, stage: Stage::Fresh, forks: 0 });
            return Prolog::Enters;
        };
        match &call.stage {
            Stage::Seeded(seed) if stack.snapshot() == seed.front => {
                stack.attach(seed.after);
                Prolog::Takes(seed.width)
            }
            Stage::Seeded(_) | Stage::Marked => Prolog::Loops,
            Stage::Fresh => {
                call.stage = Stage::Marked;
                Prolog::Loops
            }
        }
    }

    /// Pops the last entry, adds its forks to the one before, and returns them. Panics if empty.
    /// Caller obligation: `enter` pushed it and gave `Enters`.
    pub(crate) fn leave(&mut self) -> usize {
        let call = self.calls.pop().expect("peggen: `CallStack::leave` found no running call");
        if let Some(outer) = self.calls.last_mut() {
            outer.forks += call.forks;
        }
        call.forks
    }

    /// Whether the last entry is marked or seeded. Panics if empty.
    pub(crate) fn marked(&self) -> bool {
        let call = self.calls.last().expect("peggen: `CallStack::marked` found no running call");
        !matches!(call.stage, Stage::Fresh)
    }

    /// Marks the last entry, unless seeded. Panics if empty.
    pub(crate) fn mark(&mut self) {
        let call = self.calls.last_mut().expect("peggen: `CallStack::mark` found no running call");
        if let Stage::Fresh = call.stage {
            call.stage = Stage::Marked;
        }
    }

    /// Makes `seed` the last entry's match so far, which marks it. Panics if empty.
    pub(crate) fn plant(&mut self, seed: Seed) {
        self.calls.last_mut().expect("peggen: `CallStack::plant` found no running call").stage = Stage::Seeded(seed);
    }

    /// The last entry's group. Panics if empty.
    pub(crate) fn group(&self) -> TGIx {
        self.calls.last().expect("peggen: `CallStack::group` found no running call").group
    }

    /// Counts one fork on the last entry; nothing when empty.
    pub(crate) fn fork(&mut self) {
        if let Some(call) = self.calls.last_mut() {
            call.forks += 1;
        }
    }

    /// Whether every running call started before `place`, so loop detection here cannot reach one: `enter` looks
    /// back from the last entry only while the entries start at its place, so the last one decides.
    pub(crate) fn free(&self, place: usize) -> bool {
        self.calls.last().is_none_or(|call| call.place > place)
    }
}
