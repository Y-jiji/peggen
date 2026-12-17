use crate::ix::TIx;

/// How many types a `Reach` holds; a type that reaches more fails to compile.
const REACH_CAP: usize = 128;

/// How many slots the scratch tables of `Reach::of` and `lateopen` probe: twice `REACH_CAP`.
const REACH_SLOTS: usize = 256;

/// **Node** a peggen type's static analysis input, one `static` per type, so nodes of types that call each other
/// point at each other.
/// * `name` the type's `Match::TITLE`.
/// * `errs` the type's `Match::ERROR`.
/// * `rule` per variant, in declaration order, its calls before it eats input.
pub struct Node {
    name: &'static str,
    errs: u128,
    rule: &'static [Rule],
}

impl Node {
    /// A node of `name` (`Match::TITLE`), `errs` (`Match::ERROR`) and one `Rule` per variant; `#[peggen]` emits it.
    pub const fn new(name: &'static str, errs: u128, rule: &'static [Rule]) -> Node {
        Node { name, errs, rule }
    }
}

/// **Rule** the calls one variant makes before it eats input (docs/ARCH_STATIC_ANALYSIS.md).
/// * `head` whether `call[0]` is the variant's first item, outside `?`, `*` and `+`.
/// * `call` each call with its group; group `0` is every `#[parse]` variant.
pub struct Rule {
    head: bool,
    call: &'static [(&'static Node, u128)],
}

impl Rule {
    /// A rule whose calls before eating input are `call`, `head` telling whether `call[0]` is its first item.
    pub const fn new(head: bool, call: &'static [(&'static Node, u128)]) -> Rule {
        Rule { head, call }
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

/// **Scratch** an open-addressing table of the types one closure reached, keyed by `TIx`.
/// * `node` per slot, its type's node, or none if the slot is free.
/// * `done` per slot, the variants expanded.
/// * `todo` per slot, the variants still to expand.
/// * `wait` the slots with variants still to expand.
/// * `size` how many slots `wait` holds.
/// * `seen` how many slots are taken.
struct Scratch {
    node: [Option<&'static Node>; REACH_SLOTS],
    done: [u128; REACH_SLOTS],
    todo: [u128; REACH_SLOTS],
    wait: [usize; REACH_SLOTS],
    size: usize,
    seen: usize,
}

impl Scratch {
    /// No type reached.
    const fn new() -> Scratch {
        Scratch {
            node: [None; REACH_SLOTS],
            done: [0; REACH_SLOTS],
            todo: [0; REACH_SLOTS],
            wait: [0; REACH_SLOTS],
            size: 0,
            seen: 0,
        }
    }

    /// The slot of `node`, taking a free one if it has none. Panics past `REACH_CAP` types.
    const fn slot(&mut self, node: &'static Node) -> usize {
        let tix = TIx::of(node.name);
        let mut place = tix.slot(REACH_SLOTS);
        loop {
            match self.node[place] {
                Some(held) if TIx::of(held.name).same(tix) => return place,
                Some(_) => place = (place + 1) % REACH_SLOTS,
                None => {
                    assert!(self.seen < REACH_CAP, "peggen: a type reaches more than 128 types before eating input");
                    self.node[place] = Some(node);
                    self.seen += 1;
                    return place;
                }
            }
        }
    }

    /// Marks `node` reached with its variants `widen(node, mask)` to expand, if not yet.
    const fn expand(&mut self, node: &'static Node, mask: u128) {
        let place = self.slot(node);
        let more = widen(node, mask) & !self.done[place] & !self.todo[place];
        if more != 0 && self.todo[place] == 0 {
            self.wait[self.size] = place;
            self.size += 1;
        }
        self.todo[place] |= more;
    }

    /// Expands `node`'s variants in `bits`: each call they make, with its group.
    const fn calls(&mut self, node: &'static Node, bits: u128) {
        let mut var = 0;
        while var < node.rule.len() {
            if bits >> var & 1 == 1 {
                let mut at = 0;
                while at < node.rule[var].call.len() {
                    let (callee, group) = node.rule[var].call[at];
                    self.expand(callee, group);
                    at += 1;
                }
            }
            var += 1;
        }
    }

    /// Expands until no slot has variants left to expand.
    const fn drain(&mut self) {
        while self.size > 0 {
            self.size -= 1;
            let place = self.wait[self.size];
            let bits = self.todo[place];
            self.todo[place] = 0;
            self.done[place] |= bits;
            if let Some(node) = self.node[place] {
                self.calls(node, bits);
            }
        }
    }

    /// Whether `tix` was reached.
    const fn holds(&self, tix: TIx) -> bool {
        let mut place = tix.slot(REACH_SLOTS);
        loop {
            match self.node[place] {
                Some(held) if TIx::of(held.name).same(tix) => return true,
                Some(_) => place = (place + 1) % REACH_SLOTS,
                None => return false,
            }
        }
    }
}

/// `mask` over `node`'s variants, `0` meaning every `#[parse]` one.
const fn resolve(node: &'static Node, mask: u128) -> u128 {
    let count = node.rule.len();
    let every = if count == 0 { 0 } else { u128::MAX >> (128 - count) };
    if mask == 0 { every & !node.errs } else { mask & every }
}

/// `resolve(node, mask)` with the `#[error]` variants right after each.
const fn widen(node: &'static Node, mask: u128) -> u128 {
    let count = node.rule.len();
    let base = resolve(node, mask);
    let mut out = base;
    let mut var = 0;
    while var < count {
        if base >> var & 1 == 1 && var + 1 < 128 {
            let width = (!(node.errs >> (var + 1))).trailing_zeros();
            let run = if width >= 128 { u128::MAX } else { (1u128 << width) - 1 };
            out |= run << (var + 1);
        }
        var += 1;
    }
    out & resolve(node, u128::MAX)
}

impl Reach {
    /// The reach of `node`, each call expanding with its own group, at compile time. Panics in const evaluation, so
    /// fails to compile, past `REACH_CAP` types.
    pub(crate) const fn of(node: &'static Node) -> Reach {
        let mut total = Scratch::new();
        let mut vias = [0u128; REACH_SLOTS];
        let mut var = 0;
        while var < node.rule.len() {
            let mut one = Scratch::new();
            one.calls(node, widen(node, 1 << var));
            one.drain();
            let mut place = 0;
            while place < REACH_SLOTS {
                if let Some(held) = one.node[place] {
                    let slot = total.slot(held);
                    vias[slot] |= 1 << var;
                }
                place += 1;
            }
            var += 1;
        }
        let mut out = Reach { tixs: [TIx::of(""); REACH_CAP], vias: [0; REACH_CAP], size: 0 };
        let mut place = 0;
        while place < REACH_SLOTS {
            if let Some(held) = total.node[place] {
                let (tix, via) = (TIx::of(held.name), vias[place]);
                let mut at = out.size;
                while at > 0 && tix.before(out.tixs[at - 1]) {
                    out.tixs[at] = out.tixs[at - 1];
                    out.vias[at] = out.vias[at - 1];
                    at -= 1;
                }
                out.tixs[at] = tix;
                out.vias[at] = via;
                out.size += 1;
            }
            place += 1;
        }
        out
    }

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

/// Whether a leading `*` or `+` whose item makes `calls` before eating input puts `Open` after its first item: a
/// type the calls reach reaches itself, so the item can read a seed.
pub const fn lateopen(calls: &[(&'static Node, u128)]) -> bool {
    let mut reached = Scratch::new();
    let mut at = 0;
    while at < calls.len() {
        reached.expand(calls[at].0, calls[at].1);
        at += 1;
    }
    reached.drain();
    let mut place = 0;
    while place < REACH_SLOTS {
        if let Some(held) = reached.node[place] {
            let mut own = Scratch::new();
            own.calls(held, u128::MAX);
            own.drain();
            if own.holds(TIx::of(held.name)) {
                return true;
            }
        }
        place += 1;
    }
    false
}

/// Whether a growth of `node` in group `set`, whose marked variants are `keep`, is `direct`
/// (docs/ARCH_STATIC_ANALYSIS.md), so stored growth tails hold at every start.
pub(crate) const fn direct(node: &'static Node, set: u128, keep: u128) -> bool {
    let (keep, rest) = (keep & set, set & !keep);
    if keep != 0 && rest != 0 && 127 - keep.leading_zeros() > rest.trailing_zeros() {
        return false;
    }
    let own = TIx::of(node.name);
    let tried = widen(node, keep);
    let mut var = 0;
    while var < node.rule.len() {
        if keep != 0 && tried >> var & 1 == 1 {
            let rule = &node.rule[var];
            if !rule.head || rule.call.is_empty() || !TIx::of(rule.call[0].0.name).same(own) {
                return false;
            }
            let group = resolve(node, rule.call[0].1);
            if group != set && group & !set == 0 {
                return false;
            }
        }
        var += 1;
    }
    true
}

#[cfg(test)]
pub(crate) mod fixture {
    use super::{Node, NodeRef, Rule};
    use crate::{Failable, Match, Matcher, Regex, VIx};
    use alloc::vec::Vec;

    /// `Hop`: 0 calls `Hop@{0, 1}` first; 1 calls `Hip` first; 2, `#[error]`, calls `Top@{0}` then `Hop@{3}`; 3 eats.
    pub(crate) static HOP: Node = Node { name: "hop", errs: 0b0100, rule: &[
        Rule { head: true, call: &[(&HOP, 0b0011)] },
        Rule { head: true, call: &[(&HIP, 0)] },
        Rule { head: false, call: &[(&TOP, 0b01), (&HOP, 0b1000)] },
        Rule { head: false, call: &[] },
    ] };
    /// `Hip`: 0 calls `Hop@{0}` first; 1 eats.
    pub(crate) static HIP: Node = Node { name: "hip", errs: 0, rule: &[
        Rule { head: true, call: &[(&HOP, 0b0001)] },
        Rule { head: false, call: &[] },
    ] };
    /// `Top`: 0 calls `Top` first; 1, `#[error]`, calls `Top@{0}` first; 2 eats.
    pub(crate) static TOP: Node = Node { name: "top", errs: 0b010, rule: &[
        Rule { head: true, call: &[(&TOP, 0)] },
        Rule { head: true, call: &[(&TOP, 0b001)] },
        Rule { head: false, call: &[] },
    ] };
    /// `Lone`: 0 calls `Hip@{1}` after an optional item.
    pub(crate) static LONE: Node = Node { name: "lone", errs: 0, rule: &[
        Rule { head: false, call: &[(&HIP, 0b10)] },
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

    /// The names of the types that `node`'s variants in `mask`, with the `#[error]` variants after each, reach, each
    /// call expanding with its own group: a plain search over `(node, variant)` pairs.
    pub(crate) fn naive(node: &'static Node, mask: u128) -> Vec<&'static str> {
        let (mut seen, mut done): (Vec<&'static str>, Vec<(&'static str, usize)>) = (Vec::new(), Vec::new());
        let mut todo: Vec<(&'static Node, usize)> = Vec::new();
        let widen = |node: &'static Node, mask: u128| -> Vec<usize> {
            let base = |var: usize| if mask == 0 { node.errs >> var & 1 == 0 } else { mask >> var & 1 == 1 };
            let after = |var: usize| (0..var).any(|at| base(at) && (at + 1..=var).all(|mid| node.errs >> mid & 1 == 1));
            (0..node.rule.len()).filter(|&var| base(var) || after(var)).collect()
        };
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
    use super::fixture::{HIP, HOP, LONE, TOP, naive};
    use super::{Node, Reach, direct, lateopen};
    use crate::ix::TIx;
    use alloc::vec::Vec;

    /// The fixture's nodes.
    const NODES: [&Node; 4] = [&HOP, &HIP, &TOP, &LONE];

    /// For every node and variant, `Reach::of` and `via` equal the naive search; `lateopen` over every subset of four
    /// calls equals whether a reached type reaches itself; `direct` over every group and marking equals its definition.
    #[test]
    fn graphs() {
        for node in NODES {
            let table = Reach::of(node);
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
            assert_eq!(lateopen(&picked), want, "{subset}");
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
                    assert_eq!(direct(node, set, keep), order && heads, "{} {set:b} {keep:b}", node.name);
                }
            }
        }
    }
}
