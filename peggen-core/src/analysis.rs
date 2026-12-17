use crate::ix::{TIx, VIx};

/// How many types a `Reach` holds; a type that reaches more fails to compile.
const REACH_CAP: usize = 128;

/// How many slots the open-addressing type table of each `analyze*` function probes: twice `REACH_CAP`.
const REACH_SLOTS: usize = 256;

/// **Node** a peggen type's static analysis input, one `static` per type, so nodes of types that call each other
/// point at each other.
/// * `name` the type's `Match::TITLE`.
/// * `errs` the type's `Match::ERROR`.
/// * `head` the bytes a caller's skip of its `SPACE` may eat, bit `b % 64` of word `b / 64` for byte `b`; none
///   unless `TRIMHEAD`.
/// * `rule` per variant, in declaration order, its calls before it eats input.
pub struct Node {
    name: &'static str,
    errs: u128,
    head: [u64; 4],
    rule: &'static [Rule],
}

impl Node {
    /// A node of `name` (`Match::TITLE`), `errs` (`Match::ERROR`), `head` and one `Rule` per variant; `#[peggen]`
    /// emits it.
    pub const fn new(name: &'static str, errs: u128, head: [u64; 4], rule: &'static [Rule]) -> Node {
        Node { name, errs, head, rule }
    }
}

/// **Rule** the calls one variant makes before it eats input (docs/ARCH_STATIC_ANALYSIS.md).
/// * `head` whether `call[0]` is the variant's first item, outside `?`, `*` and `+`.
/// * `lead` the FIRST set of its leading items other than calls, as `Node::head` holds bytes; every byte if it can
///   fail before eating input.
/// * `call` each call with its group; group `0` is every `#[parse]` variant.
/// * `rest` if its first item is `call[0]`, outside `?`, `*`, `+` and, in a `#[parse]` rule, before `%`: the FIRST
///   set of the items after it, at the place past the skips right after it (the trailing trim of its type, then,
///   unless `_` stands there, the skip between items), every byte if unknown; and whether `_` stands there.
pub struct Rule {
    head: bool,
    lead: [u64; 4],
    call: &'static [(&'static Node, u128)],
    rest: Option<([u64; 4], bool)>,
}

impl Rule {
    /// A rule whose calls before eating input are `call`, `head` telling whether `call[0]` is its first item, whose
    /// other leading items start with `lead`, and whose items after a first call start with `rest`.
    pub const fn new(
        head: bool, lead: [u64; 4], call: &'static [(&'static Node, u128)], rest: Option<([u64; 4], bool)>,
    ) -> Rule {
        Rule { head, lead, call, rest }
    }
}

/// **NodeRef** a type's `Node` behind a raw pointer. Constant validation follows references into statics, so two
/// `#[peggen]` statics that read each other's `Match::NODE` as `&'static Node` form a cycle; it does not follow raw
/// pointers, so through `NodeRef` they do not.
#[derive(Clone, Copy)]
pub struct NodeRef(*const Node);

impl NodeRef {
    /// Points at `node`.
    pub const fn new(node: &'static Node) -> Self {
        NodeRef(node)
    }

    /// The node it points at; sound, as `new` takes only a `&'static Node`.
    pub const fn get(self) -> &'static Node {
        unsafe { &*self.0 }
    }
}

/// **Reach** the types a root type reaches before eating input, and through which of its variants.
/// * `tixs` the reached types, sorted.
/// * `vias` per reached type, the root's variants that, with the `#[error]` variants right after them, reach it.
/// * `size` how many types.
pub struct Reach {
    tixs: [TIx; REACH_CAP],
    vias: [u128; REACH_CAP],
    size: usize,
}

impl Reach {
    /// The root's variants that reach `tix`; `0` if none.
    pub(crate) const fn via(&self, tix: TIx) -> u128 {
        let (mut low, mut high) = (0, self.size);
        while low < high {
            let mid = (low + high) / 2;
            if self.tixs[mid].before(tix) {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        if low < self.size && self.tixs[low].same(tix) { self.vias[low] } else { 0 }
    }
}

/// The reach of `node`, its FIRST set of non-terminals (docs/ARCH_STATIC_ANALYSIS.md): each call expanding with its
/// own group, at compile time. Panics in const evaluation, so fails to compile, past `REACH_CAP` types.
/// SADDLER: SHAME(TALLFUNC)
pub(crate) const fn analyzefirstnont(node: &'static Node) -> Reach {
    let mut out = Reach { tixs: [TIx::of(""); REACH_CAP], vias: [0; REACH_CAP], size: 0 };
    let mut root = 0;
    while root < node.rule.len() {
        let mut held: [Option<&'static Node>; REACH_SLOTS] = [None; REACH_SLOTS];
        let (mut done, mut todo, mut wait) = ([0u128; REACH_SLOTS], [0u128; REACH_SLOTS], [0usize; REACH_SLOTS]);
        let (mut size, mut seen, mut first) = (0, 0, true);
        while first || size > 0 {
            let (from, bits) = if first {
                (node, 1 << root | VIx::low(1 << root).after(node.errs))
            } else {
                size -= 1;
                let place = wait[size];
                let bits = todo[place];
                (todo[place], done[place]) = (0, done[place] | bits);
                match held[place] {
                    Some(from) => (from, bits),
                    None => (node, 0),
                }
            };
            let mut var = 0;
            first = false;
            while var < from.rule.len() {
                let mut at = 0;
                while bits >> var & 1 == 1 && at < from.rule[var].call.len() {
                    let (callee, group) = from.rule[var].call[at];
                    let tix = TIx::of(callee.name);
                    let mut place = tix.slot(REACH_SLOTS);
                    while let Some(other) = held[place] {
                        if TIx::of(other.name).same(tix) {
                            break;
                        }
                        place = (place + 1) % REACH_SLOTS;
                    }
                    if held[place].is_none() {
                        assert!(seen < REACH_CAP, "peggen: a type reaches more than 128 types before eating input");
                        (held[place], seen) = (Some(callee), seen + 1);
                    }
                    let every = if callee.rule.is_empty() { 0 } else { u128::MAX >> (128 - callee.rule.len()) };
                    let base = if group == 0 { every & !callee.errs } else { group & every };
                    let (mut wide, mut low) = (base, 0);
                    while low < callee.rule.len() {
                        wide |= if base >> low & 1 == 1 { VIx::low(1 << low).after(callee.errs) } else { 0 };
                        low += 1;
                    }
                    let more = wide & every & !done[place] & !todo[place];
                    if more != 0 && todo[place] == 0 {
                        (wait[size], size) = (place, size + 1);
                    }
                    todo[place] |= more;
                    at += 1;
                }
                var += 1;
            }
        }
        let mut place = 0;
        while place < REACH_SLOTS {
            if let Some(other) = held[place] {
                let (tix, mut at) = (TIx::of(other.name), 0);
                while at < out.size && out.tixs[at].before(tix) {
                    at += 1;
                }
                if at == out.size || !out.tixs[at].same(tix) {
                    assert!(out.size < REACH_CAP, "peggen: a type reaches more than 128 types before eating input");
                    let mut back = out.size;
                    while back > at {
                        (out.tixs[back], out.vias[back]) = (out.tixs[back - 1], out.vias[back - 1]);
                        back -= 1;
                    }
                    (out.tixs[at], out.vias[at], out.size) = (tix, 0, out.size + 1);
                }
                out.vias[at] |= 1 << root;
            }
            place += 1;
        }
        root += 1;
    }
    out
}

/// Per byte, `node`'s variants whose FIRST set holds it: a variant's `lead`, with each call's `head` and the FIRST
/// sets of every variant of its type, those worked out to a fixed point over the types the calls reach. Panics in
/// const evaluation past `REACH_CAP` types.
/// SADDLER: SHAME(TALLFUNC)
pub(crate) const fn analyzefirstterm(node: &'static Node) -> [u128; 256] {
    let mut held: [Option<&'static Node>; REACH_SLOTS] = [None; REACH_SLOTS];
    let (mut list, mut seen) = ([TIx::of(node.name).slot(REACH_SLOTS); REACH_CAP], 1);
    held[list[0]] = Some(node);
    let (mut sets, mut table, mut moved) = ([[0u64; 4]; REACH_SLOTS], [0u128; 256], true);
    while moved {
        (table, moved) = ([0; 256], false);
        let mut next = 0;
        while next < seen {
            let place = list[next];
            let Some(from) = held[place] else {
                break;
            };
            let (mut all, mut var) = (sets[place], 0);
            while var < from.rule.len() {
                let (rule, mut at, mut byte) = (&from.rule[var], 0, 0);
                let mut first = rule.lead;
                while at < rule.call.len() {
                    let callee = rule.call[at].0;
                    let tix = TIx::of(callee.name);
                    let mut slot = tix.slot(REACH_SLOTS);
                    while let Some(other) = held[slot] {
                        if TIx::of(other.name).same(tix) {
                            break;
                        }
                        slot = (slot + 1) % REACH_SLOTS;
                    }
                    if held[slot].is_none() {
                        assert!(seen < REACH_CAP, "peggen: a type reaches more than 128 types before eating input");
                        (held[slot], list[seen], seen, moved) = (Some(callee), slot, seen + 1, true);
                    }
                    let mut word = 0;
                    while word < 4 {
                        first[word] |= callee.head[word] | sets[slot][word];
                        word += 1;
                    }
                    at += 1;
                }
                while next == 0 && byte < 256 {
                    table[byte] |= if first[byte / 64] >> (byte % 64) & 1 == 1 { 1 << var } else { 0 };
                    byte += 1;
                }
                let mut word = 0;
                while word < 4 {
                    all[word] |= first[word];
                    word += 1;
                }
                var += 1;
            }
            let old = sets[place];
            if old[0] != all[0] || old[1] != all[1] || old[2] != all[2] || old[3] != all[3] {
                (sets[place], moved) = (all, true);
            }
            next += 1;
        }
    }
    table
}

/// Whether a leading `*` or `+` whose item makes `calls` before eating input puts `Open` after its first item: a
/// type the calls reach reaches itself, so the item can read a seed.
/// SADDLER: SHAME(TALLFUNC)
pub const fn analyzelateopen(calls: &[(&'static Node, u128)]) -> bool {
    let mut reached: [Option<&'static Node>; REACH_CAP] = [None; REACH_CAP];
    let (mut count, mut round) = (0, 0);
    while round <= count {
        let source = if round == 0 { None } else { reached[round - 1] };
        let mut held: [Option<&'static Node>; REACH_SLOTS] = [None; REACH_SLOTS];
        let (mut done, mut todo, mut wait) = ([0u128; REACH_SLOTS], [0u128; REACH_SLOTS], [0usize; REACH_SLOTS]);
        let (mut size, mut seen, mut first) = (0, 0, true);
        while first || size > 0 {
            let (from, bits) = if first {
                (source, u128::MAX)
            } else {
                size -= 1;
                let place = wait[size];
                let bits = todo[place];
                (todo[place], done[place]) = (0, done[place] | bits);
                (held[place], bits)
            };
            let vars = match from {
                Some(from) => from.rule.len(),
                None => 1,
            };
            let mut var = 0;
            first = false;
            while var < vars {
                let list = match from {
                    Some(from) => from.rule[var].call,
                    None => calls,
                };
                let mut at = 0;
                while bits >> var & 1 == 1 && at < list.len() {
                    let (callee, group) = list[at];
                    let tix = TIx::of(callee.name);
                    let mut place = tix.slot(REACH_SLOTS);
                    while let Some(other) = held[place] {
                        if TIx::of(other.name).same(tix) {
                            break;
                        }
                        place = (place + 1) % REACH_SLOTS;
                    }
                    if held[place].is_none() {
                        assert!(seen < REACH_CAP, "peggen: a type reaches more than 128 types before eating input");
                        (held[place], seen) = (Some(callee), seen + 1);
                        if round == 0 {
                            (reached[count], count) = (Some(callee), count + 1);
                        }
                    }
                    let every = if callee.rule.is_empty() { 0 } else { u128::MAX >> (128 - callee.rule.len()) };
                    let base = if group == 0 { every & !callee.errs } else { group & every };
                    let (mut wide, mut low) = (base, 0);
                    while low < callee.rule.len() {
                        wide |= if base >> low & 1 == 1 { VIx::low(1 << low).after(callee.errs) } else { 0 };
                        low += 1;
                    }
                    let more = wide & every & !done[place] & !todo[place];
                    if more != 0 && todo[place] == 0 {
                        (wait[size], size) = (place, size + 1);
                    }
                    todo[place] |= more;
                    at += 1;
                }
                var += 1;
            }
        }
        if let Some(own) = source {
            let tix = TIx::of(own.name);
            let mut place = tix.slot(REACH_SLOTS);
            while let Some(other) = held[place] {
                if TIx::of(other.name).same(tix) {
                    return true;
                }
                place = (place + 1) % REACH_SLOTS;
            }
        }
        round += 1;
    }
    false
}

/// Per variant of `node`, the group of its first item if that item calls `node`'s own type, else `0`.
pub(crate) const fn analyzeheads(node: &'static Node) -> [u128; 128] {
    let (own, count) = (TIx::of(node.name), node.rule.len());
    let every = if count == 0 { 0 } else { u128::MAX >> (128 - count) };
    let (mut out, mut var) = ([0u128; 128], 0);
    while var < count {
        let rule = &node.rule[var];
        if rule.head && !rule.call.is_empty() && TIx::of(rule.call[0].0.name).same(own) {
            out[var] = if rule.call[0].1 == 0 { every & !node.errs } else { rule.call[0].1 & every };
        }
        var += 1;
    }
    out
}

/// Per variant `w` of `node`, the variants whose first item calls `node`'s type with a group holding `w`: those
/// that read a seed of `w` in place.
pub(crate) const fn analyzereads(node: &'static Node) -> [u128; 128] {
    let (heads, count) = (analyzeheads(node), node.rule.len());
    let (mut out, mut seed) = ([0u128; 128], 0);
    while seed < count {
        let mut var = 0;
        while var < count {
            out[seed] |= if heads[var] >> seed & 1 == 1 { 1 << var } else { 0 };
            var += 1;
        }
        seed += 1;
    }
    out
}

/// Per byte, the variants of `node` whose items after a first call can start with it, past the skips right after
/// that call (`Rule::rest`), and every variant without such a call: a variant whose first call ended where the
/// byte there is outside misses.
pub(crate) const fn analyzeafter(node: &'static Node) -> [u128; 256] {
    let (mut out, mut var) = ([0u128; 256], 0);
    while var < node.rule.len() {
        let rest = match node.rule[var].rest {
            Some((rest, _)) => rest,
            None => [u64::MAX; 4],
        };
        let mut byte = 0;
        while byte < 256 {
            out[byte] |= if rest[byte / 64] >> (byte % 64) & 1 == 1 { 1 << var } else { 0 };
            byte += 1;
        }
        var += 1;
    }
    out
}

/// The variants of `node` with `_` right after a first call (`Rule::rest`).
pub(crate) const fn analyzeglued(node: &'static Node) -> u128 {
    let (mut out, mut var) = (0u128, 0);
    while var < node.rule.len() {
        out |= if let Some((_, true)) = node.rule[var].rest { 1 << var } else { 0 };
        var += 1;
    }
    out
}

/// The marked variants of `set` (`marks`) whose first item calls `node`'s type with a group other than `set`, if
/// `node` has no `#[error]` variant and every marked variant of `set` starts with such a call; else `0`.
pub(crate) const fn analyzelower(node: &'static Node, set: u128, marks: u128) -> u128 {
    let (heads, count) = (analyzeheads(node), node.rule.len());
    let (mut lower, mut var) = (0u128, 0);
    while var < count {
        if (set & marks) >> var & 1 == 1 {
            if node.errs != 0 || heads[var] == 0 {
                return 0;
            }
            lower |= if heads[var] != set { 1 << var } else { 0 };
        }
        var += 1;
    }
    lower
}

/// Whether a growth of `node` in group `set`, whose marked variants are `keep`, is `direct`
/// (docs/ARCH_STATIC_ANALYSIS.md), so stored growth tails hold at every start.
pub(crate) const fn analyzedirect(node: &'static Node, set: u128, keep: u128) -> bool {
    let (keep, rest) = (keep & set, set & !keep);
    if keep != 0 && rest != 0 && 127 - keep.leading_zeros() > rest.trailing_zeros() {
        return false;
    }
    let (own, count) = (TIx::of(node.name), node.rule.len());
    let every = if count == 0 { 0 } else { u128::MAX >> (128 - count) };
    let (mut tried, mut var) = (keep & every, 0);
    while var < count {
        tried |= if keep >> var & 1 == 1 { VIx::low(1 << var).after(node.errs) } else { 0 };
        var += 1;
    }
    (tried, var) = (tried & every, 0);
    while keep != 0 && var < count {
        let rule = &node.rule[var];
        if tried >> var & 1 == 1 {
            if !rule.head || rule.call.is_empty() || !TIx::of(rule.call[0].0.name).same(own) {
                return false;
            }
            let group = if rule.call[0].1 == 0 { every & !node.errs } else { rule.call[0].1 & every };
            if group != set && group & !set == 0 {
                return false;
            }
        }
        var += 1;
    }
    true
}

/// Whether every call to `node`'s type that its variants in `set`, and the `#[error]` variants right after each,
/// make before eating input, directly or through calls of other types, has a group inside `set`: a type's groups
/// at one start only shrink (docs/ARCH_VFILTER.md). Panics in const evaluation past `REACH_CAP` types.
/// SADDLER: SHAME(TALLFUNC)
pub(crate) const fn analyzemonotone(node: &'static Node, set: u128) -> bool {
    let (own, count) = (TIx::of(node.name), node.rule.len());
    let every = if count == 0 { 0 } else { u128::MAX >> (128 - count) };
    let (mut source, mut low) = (set & every, 0);
    while low < count {
        source |= if set >> low & 1 == 1 { VIx::low(1 << low).after(node.errs) } else { 0 };
        low += 1;
    }
    let mut held: [Option<&'static Node>; REACH_SLOTS] = [None; REACH_SLOTS];
    let (mut done, mut todo, mut wait) = ([0u128; REACH_SLOTS], [0u128; REACH_SLOTS], [0usize; REACH_SLOTS]);
    let (mut size, mut seen, mut first) = (0, 0, true);
    while first || size > 0 {
        let (from, bits) = if first {
            (node, source & every)
        } else {
            size -= 1;
            let place = wait[size];
            let bits = todo[place];
            (todo[place], done[place]) = (0, done[place] | bits);
            match held[place] {
                Some(from) => (from, bits),
                None => (node, 0),
            }
        };
        let mut var = 0;
        first = false;
        while var < from.rule.len() {
            let mut at = 0;
            while bits >> var & 1 == 1 && at < from.rule[var].call.len() {
                let (callee, group) = from.rule[var].call[at];
                let tix = TIx::of(callee.name);
                let every = if callee.rule.is_empty() { 0 } else { u128::MAX >> (128 - callee.rule.len()) };
                let base = if group == 0 { every & !callee.errs } else { group & every };
                at += 1;
                if tix.same(own) {
                    if base & !set != 0 {
                        return false;
                    }
                    continue;
                }
                let mut place = tix.slot(REACH_SLOTS);
                while let Some(other) = held[place] {
                    if TIx::of(other.name).same(tix) {
                        break;
                    }
                    place = (place + 1) % REACH_SLOTS;
                }
                if held[place].is_none() {
                    assert!(seen < REACH_CAP, "peggen: a type reaches more than 128 types before eating input");
                    (held[place], seen) = (Some(callee), seen + 1);
                }
                let (mut wide, mut low) = (base, 0);
                while low < callee.rule.len() {
                    wide |= if base >> low & 1 == 1 { VIx::low(1 << low).after(callee.errs) } else { 0 };
                    low += 1;
                }
                let more = wide & every & !done[place] & !todo[place];
                if more != 0 && todo[place] == 0 {
                    (wait[size], size) = (place, size + 1);
                }
                todo[place] |= more;
            }
            var += 1;
        }
    }
    true
}

#[cfg(test)]
pub(crate) mod fixture {
    use super::{Node, NodeRef, Rule};
    use crate::{Failable, Match, Matcher, Regex, VIx};
    use alloc::vec::Vec;

    /// `Hop`: 0 calls `Hop@{0, 1}` first; 1 calls `Hip` first; 2, `#[error]`, calls `Top@{0}` then `Hop@{3}`; 3 eats.
    pub(crate) static HOP: Node = Node { name: "hop", errs: 0b0100, head: [0; 4], rule: &[
        Rule { head: true, lead: [0; 4], call: &[(&HOP, 0b0011)], rest: None },
        Rule { head: true, lead: [0; 4], call: &[(&HIP, 0)], rest: None },
        Rule { head: false, lead: [0; 4], call: &[(&TOP, 0b01), (&HOP, 0b1000)], rest: None },
        Rule { head: false, lead: [0; 4], call: &[], rest: None },
    ] };
    /// `Hip`: 0 calls `Hop@{0}` first; 1 eats.
    pub(crate) static HIP: Node = Node { name: "hip", errs: 0, head: [0; 4], rule: &[
        Rule { head: true, lead: [0; 4], call: &[(&HOP, 0b0001)], rest: None },
        Rule { head: false, lead: [0; 4], call: &[], rest: None },
    ] };
    /// `Top`: 0 calls `Top` first; 1, `#[error]`, calls `Top@{0}` first; 2 eats.
    pub(crate) static TOP: Node = Node { name: "top", errs: 0b010, head: [0; 4], rule: &[
        Rule { head: true, lead: [0; 4], call: &[(&TOP, 0)], rest: None },
        Rule { head: true, lead: [0; 4], call: &[(&TOP, 0b001)], rest: None },
        Rule { head: false, lead: [0; 4], call: &[], rest: None },
    ] };
    /// `Lone`: 0 calls `Hip@{1}` after an optional item.
    pub(crate) static LONE: Node = Node { name: "lone", errs: 0, head: [0; 4], rule: &[
        Rule { head: false, lead: [0; 4], call: &[(&HIP, 0b10)], rest: None },
    ] };

    /// Fixture types whose `NODE` is the static of the same name; `variant` panics.
    pub(crate) struct Hop;
    pub(crate) struct Hip;
    pub(crate) struct Top;

    macro_rules! fixture {
        ($($ty:ident $node:ident $names:expr;)*) => {$(
            impl Match for $ty {
                const TITLE: &'static str = $node.name;
                const VNAME: &'static [&'static str] = $names;
                const ERROR: u128 = $node.errs;
                const SPACE: Option<&'static Regex> = None;
                const TRIMHEAD: bool = false;
                const TRIMTAIL: bool = false;
                const NODE: NodeRef = NodeRef::new(&$node);
                const NESTED: bool = true;
                fn variant(_: &mut Matcher<'_>, _: VIx) -> Failable {
                    panic!("fixture types match nothing")
                }
            }
        )*};
    }

    fixture! {
        Hop HOP &["a", "b", "c", "d"];
        Hip HIP &["a", "b"];
        Top TOP &["a", "b", "c"];
    }

    /// The variants of `node` in `mask` (`0`: the `#[parse]` ones), with the `#[error]` variants right after each.
    pub(crate) fn widen(node: &'static Node, mask: u128) -> Vec<usize> {
        let base = |var: usize| if mask == 0 { node.errs >> var & 1 == 0 } else { mask >> var & 1 == 1 };
        let after = |var: usize| (0..var).any(|at| base(at) && (at + 1..=var).all(|mid| node.errs >> mid & 1 == 1));
        (0..node.rule.len()).filter(|&var| base(var) || after(var)).collect()
    }

    /// The names of the types that `node`'s variants in `mask`, with the `#[error]` variants after each, reach, each
    /// call expanding with its own group: a plain search over `(node, variant)` pairs.
    pub(crate) fn naive(node: &'static Node, mask: u128) -> Vec<&'static str> {
        let (mut seen, mut done): (Vec<&'static str>, Vec<(&'static str, usize)>) = (Vec::new(), Vec::new());
        let mut todo: Vec<(&'static Node, usize)> = Vec::new();
        todo.extend(widen(node, mask).into_iter().map(|var| (node, var)));
        while let Some((node, var)) = todo.pop() {
            for &(callee, group) in node.rule[var].call {
                if !seen.contains(&callee.name) {
                    seen.push(callee.name);
                }
                for next in widen(callee, group) {
                    if !done.contains(&(callee.name, next)) {
                        done.push((callee.name, next));
                        todo.push((callee, next));
                    }
                }
            }
        }
        seen
    }
}

#[cfg(test)]
mod correct {
    use super::fixture::{HIP, HOP, LONE, TOP, naive, widen};
    use super::{Node, analyzedirect, analyzefirstnont, analyzelateopen, analyzemonotone};
    use crate::ix::TIx;
    use alloc::vec::Vec;

    /// The fixture's nodes.
    const NODES: [&Node; 4] = [&HOP, &HIP, &TOP, &LONE];

    /// For every node and variant, `analyzefirstnont` and `via` equal the naive search; `analyzelateopen` over every
    /// subset of four calls equals whether a reached type reaches itself; `analyzedirect` over every group and
    /// marking, and `analyzemonotone` over every group, equal their definitions.
    #[test]
    fn graphs() {
        for node in NODES {
            let table = analyzefirstnont(node);
            for var in 0..node.rule.len() {
                for other in NODES {
                    let want = naive(node, 1 << var).contains(&other.name);
                    assert_eq!(table.via(TIx::of(other.name)) >> var & 1 == 1, want, "{} {var} {}", node.name, other.name);
                }
            }
        }
        let calls: [(&'static Node, u128); 4] = [(&HOP, 0b1000), (&HIP, 0b10), (&TOP, 0b100), (&LONE, 0)];
        let looped = |name: &str| {
            let held = NODES.iter().find(|held| held.name == name).expect("a fixture node");
            naive(held, u128::MAX >> (128 - held.rule.len())).contains(&name)
        };
        for subset in 0..16u32 {
            let picked: Vec<_> = (0..4).filter(|at| subset >> at & 1 == 1).map(|at| calls[at]).collect();
            let want = picked.iter().any(|&(node, group)| looped(node.name) || naive(node, group).iter().any(|name| looped(name)));
            assert_eq!(analyzelateopen(&picked), want, "{subset}");
        }
        for node in NODES {
            let every = u128::MAX >> (128 - node.rule.len());
            for set in (1..=every).filter(|set| set & node.errs == 0) {
                for keep in (0..=set).filter(|keep| keep & !set == 0) {
                    let marked: Vec<usize> = (0..node.rule.len()).filter(|var| keep >> var & 1 == 1).collect();
                    let order = marked.iter().all(|&var| (0..var).all(|at| set >> at & 1 == 0 || keep >> at & 1 == 1));
                    let heads = marked.iter().flat_map(|&var| {
                        (var..node.rule.len()).take_while(move |&at| at == var || node.errs >> at & 1 == 1)
                    }).all(|at| {
                        let rule = &node.rule[at];
                        let group = if rule.call.first().is_some_and(|call| call.1 == 0) {
                            every & !node.errs
                        } else {
                            rule.call.first().map_or(0, |call| call.1)
                        };
                        rule.head && rule.call.first().is_some_and(|call| call.0.name == node.name)
                            && (group == set || group & !set != 0)
                    });
                    assert_eq!(analyzedirect(node, set, keep), order && heads, "{} {set:b} {keep:b}", node.name);
                }
                let mut todo: Vec<(&'static Node, usize)> = widen(node, set).iter().map(|&var| (node, var)).collect();
                let (mut done, mut want) = (Vec::new(), true);
                let inside = |at: &usize| set >> at & 1 == 1 || node.errs >> at & 1 == 1;
                while let Some((from, var)) = todo.pop() {
                    for &(callee, group) in from.rule[var].call {
                        if callee.name == node.name {
                            want &= widen(callee, group).iter().all(inside);
                            continue;
                        }
                        for next in widen(callee, group) {
                            if !done.contains(&(callee.name, next)) {
                                done.push((callee.name, next));
                                todo.push((callee, next));
                            }
                        }
                    }
                }
                assert_eq!(analyzemonotone(node, set), want, "{} {set:b}", node.name);
            }
        }
    }
}
