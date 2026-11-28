use crate::{Match, TGIx, TIx, VIx};
use std::sync::RwLock;

/// What the skip rule in LEFTREC.md reads about each variant of a peggen type; `#[peggen]` implements it next to
/// `Match`, which requires it.
pub trait LeftRecursion {
    /// When `vix` is a `#[parse]` variant whose first element calls a group of this type before any `%`, directly or
    /// inside a plain or closure group: that group's list, the seeds `variant(…, Some(seed))` accepts. Else `None`.
    fn first(vix: VIx) -> Option<&'static [VIx]>;
    /// Whether variant `vix` without its first element can match empty input, a call of any group counting as able
    /// to; `true` when `first(vix)` is `None`.
    fn empty(vix: VIx) -> bool;
    /// The groups variant `vix` can call before eating input, in order, a call of any group counting as able to match
    /// empty input; when `first(vix)` is `Some`, that call comes first.
    fn early(vix: VIx) -> &'static [Group];
    /// Every group variant `vix` calls, in order, delimiters included.
    fn calls(vix: VIx) -> &'static [Group];
    /// Whether variant `vix` contains `%`, at its top or inside a group.
    fn fails(vix: VIx) -> bool;
}

/// A variant group as the skip rule sees it: its type's facts as function pointers, and the list it tries.
#[derive(Clone, Copy)]
pub struct Group {
    /// `Match::tix` of the type.
    index: fn() -> TIx,
    /// `LeftRecursion::first` of the type.
    first: fn(VIx) -> Option<&'static [VIx]>,
    /// `LeftRecursion::empty` of the type.
    empty: fn(VIx) -> bool,
    /// `LeftRecursion::early` of the type.
    early: fn(VIx) -> &'static [Group],
    /// `LeftRecursion::calls` of the type.
    calls: fn(VIx) -> &'static [Group],
    /// `LeftRecursion::fails` of the type.
    fails: fn(VIx) -> bool,
    /// The variants the group tries, in order.
    items: &'static [VIx],
}

/// How a call of a variant group treats one variant before its first match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Branch {
    /// Tries the variant.
    Tries,
    /// Does not look at the variant.
    Skips,
    /// Does not look at the variant, and marks the call to grow.
    Marks,
}

/// The branches of every group asked for so far, with its `TGIx`.
static BRANCH_LIST: RwLock<Vec<(TGIx, &'static [Branch])>> = RwLock::new(Vec::new());

impl Group {
    /// Group `items` of `Ty`; usable in const evaluation, so the macro emits these inside `const { … }`.
    pub const fn of<Ty: Match>(items: &'static [VIx]) -> Group {
        Group {
            index: Ty::tix,
            first: Ty::first,
            empty: Ty::empty,
            early: Ty::early,
            calls: Ty::calls,
            fails: Ty::fails,
            items,
        }
    }

    /// Whether both name the same type and the same list in the same order, which is when `TGIx::of` gives one `TGIx`.
    fn same(self, other: Group) -> bool {
        (self.index)() == (other.index)() && self.items == other.items
    }
}

/// The branch of each variant of `list`, in order, for a call of `group` of `Ty`. The first ask for `group` runs
/// `branches` on a copy of `list` kept for good; later asks read `BRANCH_LIST`.
/// Caller obligation: `group` is `TGIx::of(Ty::tix(), Ty::PARSE, list)`.
pub(crate) fn branch<Ty: Match>(group: TGIx, list: &[VIx]) -> &'static [Branch] {
    let poisoned = "peggen: the branch list was poisoned by an earlier panic";
    let known = BRANCH_LIST.read().expect(poisoned);
    if let Some(&(_, kinds)) = known.iter().find(|(found, _)| *found == group) {
        return kinds;
    }
    drop(known);
    let items: &'static [VIx] = Box::leak(list.to_vec().into_boxed_slice());
    let kinds = branches(Group::of::<Ty>(items));
    let mut known = BRANCH_LIST.write().expect(poisoned);
    if let Some(&(_, kinds)) = known.iter().find(|(found, _)| *found == group) {
        return kinds;
    }
    let kinds: &'static [Branch] = Box::leak(kinds);
    known.push((group, kinds));
    kinds
}

/// The branch of every variant of `group`, in its order: `Marks` when its first element calls `group`, `Skips` when
/// `skips` holds, `Tries` otherwise.
fn branches(group: Group) -> Box<[Branch]> {
    group.items.iter()
        .map(|&vix| {
            if (group.first)(vix) == Some(group.items) {
                Branch::Marks
            } else if skips(group, vix) {
                Branch::Skips
            } else {
                Branch::Tries
            }
        })
        .collect()
}

/// Whether `group` skips its variant `vix` by the second rule in LEFTREC.md. Checks reach and `%` before `grows`, so
/// every `grows` it starts is on a group that cannot lead back to `group`, and the recursion ends.
fn skips(group: Group, vix: VIx) -> bool {
    let Some(items) = (group.first)(vix) else { return false };
    let head = Group { items, ..group };
    if head.same(group) || !items.contains(&vix) || (group.empty)(vix) {
        return false;
    }
    let rest = (group.early)(vix).get(1..).unwrap_or(&[]);
    !reaches(&[head], group) && !reaches(rest, head) && !breaks(head) && grows(head)
}

/// Whether a call of `group` marks itself before its first match: in its order, a variant whose first element calls
/// `group` comes before every variant it tries. Looks no further than the first variant it tries.
fn grows(group: Group) -> bool {
    for &vix in group.items {
        if (group.first)(vix) == Some(group.items) {
            return true;
        }
        if !skips(group, vix) {
            return false;
        }
    }
    false
}

/// Whether one of `from`, or a call that one of them can lead to through `LeftRecursion::early`, is a call of `goal`.
fn reaches(from: &[Group], goal: Group) -> bool {
    let mut seen: Vec<Group> = Vec::new();
    let mut todo: Vec<Group> = from.to_vec();
    while let Some(call) = todo.pop() {
        if call.same(goal) {
            return true;
        }
        if seen.iter().any(|done| done.same(call)) {
            continue;
        }
        seen.push(call);
        for &vix in call.items {
            todo.extend_from_slice((call.early)(vix));
        }
    }
    false
}

/// Whether a call of `group` can lead, through `LeftRecursion::calls`, to a variant that contains `%`.
fn breaks(group: Group) -> bool {
    let mut seen: Vec<Group> = Vec::new();
    let mut todo: Vec<Group> = vec![group];
    while let Some(call) = todo.pop() {
        if seen.iter().any(|done| done.same(call)) {
            continue;
        }
        seen.push(call);
        for &vix in call.items {
            if (call.fails)(vix) {
                return true;
            }
            todo.extend_from_slice((call.calls)(vix));
        }
    }
    false
}
