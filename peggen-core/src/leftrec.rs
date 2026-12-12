use crate::{TGIx, VIx};

/// The most groups `reaches` can see; a group that can lead to more before eating input fails to compile.
const SEEN_SIZE: usize = 256;

/// What the skip rule in LEFTREC.md reads about a peggen type, as constants; `#[peggen]` implements it next to
/// `Match`, which requires it.
pub trait LeftRecursion {
    /// The start of a bare call's group, over `Match::PARSE`; `#[peggen]` emits its variants' starts as a `static` in
    /// this const.
    const BARE: GroupStart;
    /// `branches` of `BARE`.
    const BRANCHES: &'static [(Branch, Branch)];
}

/// What one variant does before it eats input.
pub struct VariantStart {
    /// When the variant is `#[parse]` and its first element calls a group of its type, directly or inside a plain or
    /// closure group: that group's list, the seeds `variant(…, Some(seed))` accepts. Else `None`.
    first: Option<&'static [VIx]>,
    /// Whether the variant without its first element can match empty input, a call of any group counting as able
    /// to; `true` when `first` is `None`.
    empty: bool,
    /// The groups the variant can call before eating input, in order, a call of any group counting as able to match
    /// empty input; when `first` is `Some`, that call comes first.
    early: &'static [GroupStart],
}

/// The start of one variant group: its type, by name and by the starts of the type's variants, and the list it tries.
#[derive(Clone, Copy)]
pub struct GroupStart {
    /// `module_path!()` and the type's name; const evaluation tells types apart by it, as it cannot compare addresses.
    title: &'static str,
    /// The starts of the type's variants, one per variant by `VIx`. A raw pointer: as a reference, the consts of types
    /// that call each other would be a cycle (E0391).
    table: *const [VariantStart],
    /// The variants the group tries, in order.
    items: &'static [VIx],
}

/// Safety: `GroupStart::new` takes `table` as `&'static`, so the pointer is to immutable data that lives forever.
unsafe impl Sync for GroupStart {}

/// How a call of a variant group treats one of its variants: before its first match `Tries`, `Skips` or `Marks`, in
/// a seeded round `Tries`, `Skips` or `Replays`. `branches` gives each variant of a group one of each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Branch {
    /// Tries the variant.
    Tries,
    /// Does not look at the variant.
    Skips,
    /// Does not look at the variant, and marks the call to grow.
    Marks,
    /// In a seeded round only: tries the variant whole from where the call started; an inner call of the group
    /// there takes the match so far.
    Replays,
}

impl VariantStart {
    /// One variant's start, each argument as the field of its name says.
    pub const fn new(first: Option<&'static [VIx]>, empty: bool, early: &'static [GroupStart]) -> VariantStart {
        VariantStart { first, empty, early }
    }
}

impl GroupStart {
    /// The start of group `items` of the type `title`, whose variants' starts `table` holds by `VIx`. Panics, failing
    /// to compile, unless `items` follows declaration order without repeats.
    pub const fn new(title: &'static str, table: &'static [VariantStart], items: &'static [VIx]) -> GroupStart {
        assert!(
            ordered(items),
            "peggen: a variant group `Type@{{…}}` must list its variants in the order `Type` declares them, each once",
        );
        GroupStart { title, table: table as *const [VariantStart], items }
    }

    /// The start of group `items` of the same type. Panics, failing to compile, unless `items` follows declaration
    /// order without repeats.
    pub const fn with(self, items: &'static [VIx]) -> GroupStart {
        assert!(
            ordered(items),
            "peggen: a variant group `Type@{{…}}` must list its variants in the order `Type` declares them, each once",
        );
        GroupStart { items, ..self }
    }

    /// This group's `TGIx`, from its type's name and its list.
    pub const fn tgix(self) -> TGIx {
        TGIx::of(self.title, self.items)
    }

    /// Whether both name the same type and the same list in the same order.
    const fn same(self, other: GroupStart) -> bool {
        equal(self.items, other.items) && alike(self.title, other.title)
    }

    /// The start of variant `vix` of the type.
    const fn variant(self, vix: VIx) -> &'static VariantStart {
        let table: &'static [VariantStart] = unsafe { &*self.table };
        &table[vix.0 as usize]
    }
}

/// The two branches of each variant of group `items` of `Ty`, in order. Before the first match: `Marks` when its first
/// element calls the group, `Skips` when `skips` holds, `Tries` otherwise. In a seeded round: `Tries` when its first
/// element takes a variant of the group as seed, else `Replays` when `reaches` finds the group among the calls it
/// can make before eating input, `Skips` otherwise. Panics, failing to compile, unless `items` has `N`.
pub const fn branches<Ty: LeftRecursion, const N: usize>(items: &'static [VIx]) -> [(Branch, Branch); N] {
    assert!(items.len() == N, "peggen: `branches` got a list whose length is not `N`");
    let group = Ty::BARE.with(items);
    let mut kinds = [(Branch::Tries, Branch::Skips); N];
    let mut place = 0;
    while place < N {
        let vix = items[place];
        let start = group.variant(vix);
        if let Some(first) = start.first {
            if equal(first, items) {
                kinds[place].0 = Branch::Marks;
            } else if skips(group, vix) {
                kinds[place].0 = Branch::Skips;
            }
            let mut seed = 0;
            while seed < N {
                if holds(first, items[seed]) {
                    kinds[place].1 = Branch::Tries;
                }
                seed += 1;
            }
        }
        if matches!(kinds[place].1, Branch::Skips) && !start.early.is_empty() && reaches(start.early, group) {
            kinds[place].1 = Branch::Replays;
        }
        place += 1;
    }
    kinds
}

/// Whether `group` skips its variant `vix` by the second rule in LEFTREC.md. Checks reach before `grows`, so every
/// `grows` it starts is on a group that cannot lead back to `group`, and the recursion ends.
const fn skips(group: GroupStart, vix: VIx) -> bool {
    let start = group.variant(vix);
    let Some(items) = start.first else { return false };
    let head = group.with(items);
    if head.same(group) || !holds(items, vix) || start.empty {
        return false;
    }
    let rest = match start.early.split_first() {
        Some((_, rest)) => rest,
        None => &[],
    };
    !reaches(&[head], group) && !reaches(rest, head) && grows(head)
}

/// Whether a call of `group` marks itself before its first match: in its order, a variant whose first element calls
/// `group` comes before every variant it tries. Looks no further than the first variant it tries.
const fn grows(group: GroupStart) -> bool {
    let mut place = 0;
    while place < group.items.len() {
        let vix = group.items[place];
        if let Some(first) = group.variant(vix).first {
            if equal(first, group.items) {
                return true;
            }
        }
        if !skips(group, vix) {
            return false;
        }
        place += 1;
    }
    false
}

/// Whether one of `from`, or a call that one of them can lead to through `early`, is a call of `goal`. Panics, failing
/// to compile, past `SEEN_SIZE` groups.
const fn reaches(from: &[GroupStart], goal: GroupStart) -> bool {
    let mut seen = [goal; SEEN_SIZE];
    let mut count = 0;
    let (mut node, mut item) = (0, 0);
    let mut calls = from;
    loop {
        let mut place = 0;
        while place < calls.len() {
            let call = calls[place];
            if call.same(goal) {
                return true;
            }
            let mut known = 0;
            while known < count && !seen[known].same(call) {
                known += 1;
            }
            if known == count {
                assert!(count < SEEN_SIZE, "peggen: a group leads to over `SEEN_SIZE` groups before eating input");
                seen[count] = call;
                count += 1;
            }
            place += 1;
        }
        while node < count && item == seen[node].items.len() {
            (node, item) = (node + 1, 0);
        }
        if node == count {
            return false;
        }
        calls = seen[node].variant(seen[node].items[item]).early;
        item += 1;
    }
}

/// Whether each `VIx` of `list` is greater than the one before it: declaration order without repeats.
const fn ordered(list: &[VIx]) -> bool {
    let mut place = 1;
    while place < list.len() {
        if list[place - 1].0 >= list[place].0 {
            return false;
        }
        place += 1;
    }
    true
}

/// Byte equality usable in const evaluation.
const fn alike(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut place = 0;
    while place < a.len() {
        if a[place] != b[place] {
            return false;
        }
        place += 1;
    }
    true
}

/// Element equality of two lists, usable in const evaluation.
const fn equal(a: &[VIx], b: &[VIx]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut place = 0;
    while place < a.len() {
        if a[place].0 != b[place].0 {
            return false;
        }
        place += 1;
    }
    true
}

/// Whether `list` holds `vix`, usable in const evaluation.
const fn holds(list: &[VIx], vix: VIx) -> bool {
    let mut place = 0;
    while place < list.len() {
        if list[place].0 == vix.0 {
            return true;
        }
        place += 1;
    }
    false
}
