use crate::ix::{TIx, VIx};
use crate::{Failable, Matcher, Regex};

/// How many types a `TypeReach` or a `GroupWalk` holds; a type that reaches more fails to compile.
const REACH_CAP: usize = 128;

/// How many slots the open-addressing type tables of `GroupWalk` and `analyzefirstterm` probe: twice `REACH_CAP`.
const REACH_SLOTS: usize = 256;

/// A type's place for the analyses: a reference to the `()` that ends its `TypeNode` static. Constant validation
/// follows a reference into a static, which forms a cycle with the static holding it; a `()` has nothing to follow.
type TypeRef = &'static ();

/// A non-terminal that a variant calls: its type's `MatchType::TYPENODE` and the names of its group's variants, in
/// declaration order; none for every `#[parse]` variant.
type NonTerminal = (TypeRef, &'static [&'static str]);

/// `MatchVariant::RULE`: name; whether `#[error]`; whether `call[0]` is the first item, outside `?`, `*`, `+`, `&`
/// and `!`; the FIRST set of the leading items other than calls, every byte if they can fail before eating input;
/// `call`, the calls before eating input, then the other calls naming a group; how many come before eating input;
/// `rest`.
type VariantRule = (&'static str, bool, bool, [u64; 4], &'static [NonTerminal], usize, Option<([u64; 4], bool)>);

/// The `static` behind `MatchType::TYPENODE`: `TYPEPATH`, `SPACETRIM`, each variant's `MatchVariant::RULE`, and the
/// `()` that `TypeRef` points at.
pub(crate) type TypeNode = (&'static str, Option<(&'static Regex, bool, bool)>, &'static [VariantRule], ());

/// **MatchType** what only `#[peggen]` knows of a peggen type, each fact once, and its dispatch; `MatchGroup` derives
/// the rest.
/// * `TYPEPATH` `module_path!()` and the type's name.
/// * `SPACETRIM` the `space` regex; whether a caller skips it before a call (`trim = true` or `start`), so `Matcher`
///   keys the call by the place after it; and whether after a call that matched (`trim = true` or `end`).
/// * `NULLABLE` whether `nullable` lets its rules match nothing; generated calls assert it is false.
/// * `TYPENODE` the `()` ending its `TypeNode` static. Caller obligation: the static `#[peggen]` emits; another
///   fails to compile or misleads the analyses.
/// * `variant` applies variant `vix` at the front of the input; does not rewind. An `#[error]` variant returns only
///   `Success` or `Mismatch`. Panics past the last variant.
pub trait MatchType {
    const TYPEPATH: &'static str;
    const SPACETRIM: Option<(&'static Regex, bool, bool)>;
    const NULLABLE: bool;
    const TYPENODE: TypeRef;
    fn variant(m: &mut Matcher<'_>, vix: VIx) -> Failable;
}

/// **MatchVariant** what only `#[peggen]` knows of one variant, by its place `VIX` among its type's, and its code;
/// each variant is its own function with its own stack frame.
/// * `RULE` its name, whether it is `#[error]`, its leading items and its calls naming a group (`VariantRule`).
/// * `CALLGROUPS` derived: per call in `RULE`, its group as bits, `0` for none; generated `Type@{…}` calls read it.
///   Fails to compile unless each group names variants of its type in order, each once, at places below 128.
/// * `variant` applies the variant at the front of the input, as `MatchType::variant` does for `VIx(VIX)`.
pub trait MatchVariant<const VIX: u16> {
    const RULE: VariantRule;
    const CALLGROUPS: [u128; 128] = analyzecalls(Self::RULE.4);
    fn variant(m: &mut Matcher<'_>) -> Failable;
}

/// **MatchGroup** what core derives at compile time for a call `Ty@SET`; implemented for every `MatchType`, so
/// nothing overrides it.
/// * `TYPEANALYSIS` the type's own analyses, the same for every `SET`; `Matcher` reads `MatchGroup<0>`'s.
/// * `GROUP` `SET`, or the `#[parse]` variants if `SET` is `0`. Fails to compile unless every call of `Ty` that the
///   group makes before eating input, through other types too, has a group inside it, as `CallStack::trypush` needs.
/// * `LEFTREC` whether the call can left-recurse into itself: `GROWTH.keep` is not empty.
/// * `GROWTH` how its growth rounds run.
/// * `LATEOPEN` whether a leading `*` or `+` whose item calls `Ty@SET` before eating input puts `Open` after its first
///   item: `Ty`, or a type `GROUP` reaches before eating input, reaches itself.
pub trait MatchGroup<const SET: u128>: MatchType {
    const TYPEANALYSIS: TypeAnalysis = TypeAnalysis::of(typenode(Self::TYPENODE));
    const GROUP: u128 = analyzegroup(typenode(Self::TYPENODE), SET);
    const LEFTREC: bool = Self::GROWTH.keep != 0;
    const GROWTH: GroupGrowth = GroupGrowth::of(typenode(Self::TYPENODE), Self::GROUP);
    const LATEOPEN: bool = analyzelateopen(typenode(Self::TYPENODE), Self::GROUP);
}

impl<Ty: MatchType + ?Sized, const SET: u128> MatchGroup<SET> for Ty {}

/// **TypeAnalysis** what core derives for one type; the fields marked global read the types its variants reach
/// before eating input, the others only its own rules.
/// * `ident` its number, `TIx::of(TYPEPATH)`.
/// * `error` its `#[error]` variants: after a `#[parse]` variant fails past `%`, the ones right after its last piece
///   are tried.
/// * `piece` each piece of its variants but the first (docs/ARCH_ELABORATE.md).
/// * `heads` per variant, the group of its first item if that item calls the type, else `0`.
/// * `reads` per variant `w`, the variants that read a seed of `w` in place.
/// * `after` per byte, the variants whose items after a first call can start with it, past the skips right after
///   that call (docs/ARCH_FIRST.md), and every variant without such a call.
/// * `glued` the variants with `_` right after a first call.
/// * `first` per byte, the variants whose FIRST set holds it; global.
/// * `reach` the types its variants reach, and through which; global, read by type at run time.
/// * `loops` whether a variant reaches the type itself, so `CallStack` must find its entries; global.
pub struct TypeAnalysis {
    pub(crate) ident: TIx,
    pub(crate) error: u128,
    pub(crate) piece: u128,
    pub(crate) heads: [u128; 128],
    pub(crate) reads: [u128; 128],
    pub(crate) after: [u128; 256],
    pub(crate) glued: u128,
    pub(crate) first: [u128; 256],
    pub(crate) reach: TypeReach,
    pub(crate) loops: bool,
}

impl TypeAnalysis {
    /// The analyses of `node`'s type.
    const fn of(node: &'static TypeNode) -> TypeAnalysis {
        let (ident, error, piece, reach) = (TIx::of(node.0), errors(node), pieces(node), analyzefirstnont(node));
        let (heads, reads, after) = (analyzeselfcall(node), analyzereaders(node), analyzerest(node));
        let (glued, first, loops) = (analyzenoskip(node), analyzefirstterm(node), reach.via(ident) != 0);
        TypeAnalysis { ident, error, piece, heads, reads, after, glued, first, reach, loops }
    }
}

/// **GroupGrowth** how the growth rounds of a call `Ty@SET` run (docs/ARCH_LEFTREC.md, docs/ARCH_VFILTER.md).
/// * `keep` the variants of the group that, with the `#[error]` variants right after each, reach a call of `Ty` before
///   eating input; rounds try only these and reuse the others' results.
/// * `line` whether its growth is `direct`, so stored growth tails hold at every start (docs/ARCH_MEMO.md).
/// * `skip` the lower variants rounds may skip, those of them outside their own first call's group, and the variants
///   inside every one's first call's group (`analyzelower`).
pub struct GroupGrowth {
    pub(crate) keep: u128,
    pub(crate) line: bool,
    pub(crate) skip: (u128, u128, u128),
}

impl GroupGrowth {
    /// The growth rounds of a call of `node`'s type in group `set`.
    const fn of(node: &'static TypeNode, set: u128) -> GroupGrowth {
        let keep = analyzeleftrec(node, set);
        GroupGrowth { keep, line: analyzedirect(node, set, keep), skip: analyzelower(node, set, keep) }
    }
}

/// **TypeReach** the types a type reaches before eating input, and through which of its variants.
/// * `tixs` the reached types, sorted.
/// * `vias` per reached type, the variants that, with the `#[error]` variants right after them, reach it.
/// * `size` how many types.
pub(crate) struct TypeReach {
    tixs: [TIx; REACH_CAP],
    vias: [u128; REACH_CAP],
    size: usize,
}

impl TypeReach {
    /// The variants that reach `tix`; `0` if none.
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

    /// Adds variant `var` to the ones reaching `tix`. Panics in const evaluation past `REACH_CAP` types.
    const fn add(&mut self, tix: TIx, var: usize) {
        let mut at = 0;
        while at < self.size && self.tixs[at].before(tix) {
            at += 1;
        }
        if at == self.size || !self.tixs[at].same(tix) {
            assert!(self.size < REACH_CAP, "peggen: a type reaches more than 128 types before eating input");
            let mut back = self.size;
            while back > at {
                (self.tixs[back], self.vias[back]) = (self.tixs[back - 1], self.vias[back - 1]);
                back -= 1;
            }
            (self.tixs[at], self.vias[at], self.size) = (tix, 0, self.size + 1);
        }
        self.vias[at] |= 1 << var;
    }
}

/// **GroupWalk** the types that some variants of a type reach before eating input, each call expanding with its own
/// group and the `#[error]` variants right after each of its variants, in an open-addressing table by `TIx`.
/// * `held` per slot, a reached type's node.
/// * `errs` per slot, that type's `#[error]` variants.
/// * `ties` per slot, each piece of that type's variants but the first.
/// * `done` per slot, its variants walked.
/// * `seen` how many types are held.
/// * `fail` whether a call of the walk's own type, under a fence, has a group outside the fence.
struct GroupWalk {
    held: [Option<&'static TypeNode>; REACH_SLOTS],
    errs: [u128; REACH_SLOTS],
    ties: [u128; REACH_SLOTS],
    done: [u128; REACH_SLOTS],
    seen: usize,
    fail: bool,
}

impl GroupWalk {
    /// Walks from `node`'s variants `roots` to a fixed point. With a `fence`, calls of `node`'s type are not expanded,
    /// and `fail` records one whose group leaves the fence. Panics in const evaluation past `REACH_CAP` types.
    const fn from(node: &'static TypeNode, roots: u128, fence: Option<u128>) -> GroupWalk {
        let (own, ownerrs) = (TIx::of(node.0), errors(node));
        let (held, errs, ties, done) = ([None; REACH_SLOTS], [0; REACH_SLOTS], [0; REACH_SLOTS], [0; REACH_SLOTS]);
        let mut walk = GroupWalk { held, errs, ties, done, seen: 0, fail: false };
        let (mut todo, mut wait) = ([0u128; REACH_SLOTS], [0usize; REACH_SLOTS]);
        let (mut size, mut first) = (0, true);
        while first || size > 0 {
            let (from, bits) = if first {
                (node, roots)
            } else {
                size -= 1;
                let place = wait[size];
                let bits = todo[place];
                (todo[place], walk.done[place]) = (0, walk.done[place] | bits);
                match walk.held[place] {
                    Some(from) => (from, bits),
                    None => (node, 0),
                }
            };
            first = false;
            let mut var = 0;
            while var < from.2.len() {
                let (calls, mut at) = (leading(&from.2[var]), 0);
                while bits >> var & 1 == 1 && at < calls.len() {
                    let (callee, names) = (typenode(calls[at].0), calls[at].1);
                    let tix = TIx::of(callee.0);
                    at += 1;
                    if let (Some(fence), true) = (fence, tix.same(own)) {
                        walk.fail |= groupof(callee, names, ownerrs) & !fence != 0;
                        continue;
                    }
                    let place = walk.hold(callee, tix);
                    let base = groupof(callee, names, walk.errs[place]);
                    let wide = widen(base, walk.errs[place], walk.ties[place], callee.2.len());
                    let more = wide & !walk.done[place] & !todo[place];
                    if more != 0 && todo[place] == 0 {
                        (wait[size], size) = (place, size + 1);
                    }
                    todo[place] |= more;
                }
                var += 1;
            }
        }
        walk
    }

    /// The slot of `node`, numbered `tix`, holding it first if new. Panics in const evaluation past `REACH_CAP` types.
    const fn hold(&mut self, node: &'static TypeNode, tix: TIx) -> usize {
        let mut place = tix.slot(REACH_SLOTS);
        while let Some(other) = self.held[place] {
            if TIx::of(other.0).same(tix) {
                return place;
            }
            place = (place + 1) % REACH_SLOTS;
        }
        assert!(self.seen < REACH_CAP, "peggen: a type reaches more than 128 types before eating input");
        (self.held[place], self.errs[place], self.ties[place]) = (Some(node), errors(node), pieces(node));
        self.seen += 1;
        place
    }

    /// Whether it holds the type numbered `tix`.
    const fn holds(&self, tix: TIx) -> bool {
        let mut place = tix.slot(REACH_SLOTS);
        while let Some(other) = self.held[place] {
            if TIx::of(other.0).same(tix) {
                return true;
            }
            place = (place + 1) % REACH_SLOTS;
        }
        false
    }
}

/// The `TypeNode` whose `()` `link` points at, back by that field's offset. Caller obligation: `link` is a
/// `MatchType::TYPENODE` from `#[peggen]`; another fails const evaluation or misleads the analyses, never run time.
const fn typenode(link: TypeRef) -> &'static TypeNode {
    let anchor = core::mem::offset_of!(TypeNode, 3);
    unsafe { &*(link as *const ()).byte_sub(anchor).cast::<TypeNode>() }
}

/// The calls `rule` makes before it eats input.
const fn leading(rule: &'static VariantRule) -> &'static [NonTerminal] {
    rule.4.split_at(rule.5).0
}

/// Every variant of a type with `count` variants, as bits.
const fn every(count: usize) -> u128 {
    if count == 0 { 0 } else { u128::MAX >> (128 - count) }
}

/// The `#[error]` variants of `node`.
const fn errors(node: &'static TypeNode) -> u128 {
    let (mut out, mut var) = (0u128, 0);
    while var < node.2.len() {
        out |= (node.2[var].1 as u128) << var;
        var += 1;
    }
    out
}

/// Each piece of `node`'s variants but the first: a variant named as the one before it.
const fn pieces(node: &'static TypeNode) -> u128 {
    let (mut out, mut var) = (0u128, 1);
    while var < node.2.len() {
        out |= (same(node.2[var].0, node.2[var - 1].0) as u128) << var;
        var += 1;
    }
    out
}

/// Byte equality usable in const evaluation.
const fn same(a: &str, b: &str) -> bool {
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

/// The variants `base` of a type with `count` variants, whose `#[error]` ones are `errs` and later pieces `ties`, with
/// the `#[error]` variants right after each one's last piece.
const fn widen(base: u128, errs: u128, ties: u128, count: usize) -> u128 {
    let (mut wide, mut low) = (base, 0);
    while low < count {
        wide |= if base >> low & 1 == 1 { VIx::low(1 << low).after(errs, ties) } else { 0 };
        low += 1;
    }
    wide & every(count)
}

/// The group of `node` that `names` name, whose `#[error]` variants are `errs`: its `#[parse]` variants if none.
const fn groupof(node: &'static TypeNode, names: &[&str], errs: u128) -> u128 {
    let every = every(node.2.len());
    if names.is_empty() { every & !errs } else { analyzenames(node, names) & every }
}

/// Bit `n` for each piece of each of `names`, `n` being its place among `node`'s variants. Panics in const
/// evaluation, so fails to compile, unless each name is a variant of `node`, in declaration order, each once, its
/// pieces at places below 128.
const fn analyzenames(node: &'static TypeNode, names: &[&str]) -> u128 {
    let (rules, mut set, mut next, mut item) = (node.2, 0u128, 0, 0);
    while item < names.len() {
        let mut place = next;
        while place < rules.len() && !same(rules[place].0, names[item]) {
            place += 1;
        }
        let named = place < rules.len();
        assert!(named, "peggen: a variant group names variants of its type in order, each once");
        let mut last = place;
        while last + 1 < rules.len() && same(rules[last + 1].0, names[item]) {
            last += 1;
        }
        assert!(last < 128, "peggen: a variant group holds variants at places below 128 only");
        set |= every(last + 1) & !every(place);
        next = last + 1;
        item += 1;
    }
    set
}

/// Per call in `calls`, its group as bits, `0` for none (`MatchVariant::CALLGROUPS`). Panics in const evaluation past
/// 128 calls, or as `analyzenames` does.
const fn analyzecalls(calls: &'static [NonTerminal]) -> [u128; 128] {
    assert!(calls.len() <= 128, "peggen: a variant makes at most 128 calls before eating input or with a group");
    let (mut out, mut at) = ([0u128; 128], 0);
    while at < calls.len() {
        out[at] = if calls[at].1.is_empty() { 0 } else { analyzenames(typenode(calls[at].0), calls[at].1) };
        at += 1;
    }
    out
}

/// `set`, or `node`'s `#[parse]` variants if `set` is `0` (`MatchGroup::GROUP`). Panics in const evaluation unless
/// `analyzemonotone` holds for it.
const fn analyzegroup(node: &'static TypeNode, set: u128) -> u128 {
    let group = if set == 0 { every(node.2.len()) & !errors(node) } else { set };
    let shrinks = analyzemonotone(node, group);
    assert!(shrinks, "peggen: a call reaches its own type with a group not inside its own before eating input");
    group
}

/// The reach of `node`, its FIRST set of non-terminals (docs/ARCH_STATIC_ANALYSIS.md): per variant, with the
/// `#[error]` variants right after it, a `GroupWalk`. Panics in const evaluation past `REACH_CAP` types.
const fn analyzefirstnont(node: &'static TypeNode) -> TypeReach {
    let mut out = TypeReach { tixs: [TIx::of(""); REACH_CAP], vias: [0; REACH_CAP], size: 0 };
    let (errs, ties, count, mut root) = (errors(node), pieces(node), node.2.len(), 0);
    while root < count {
        let walk = GroupWalk::from(node, widen(1 << root, errs, ties, count), None);
        let mut place = 0;
        while place < REACH_SLOTS {
            if let Some(other) = walk.held[place] {
                out.add(TIx::of(other.0), root);
            }
            place += 1;
        }
        root += 1;
    }
    out
}

/// The variants of `set` that, with the `#[error]` variants right after each, reach a call of `node`'s type before
/// eating input (`GroupGrowth::keep`): one `GroupWalk` per variant. Panics in const evaluation past `REACH_CAP` types.
const fn analyzeleftrec(node: &'static TypeNode, set: u128) -> u128 {
    let (own, errs, ties, count) = (TIx::of(node.0), errors(node), pieces(node), node.2.len());
    let (mut out, mut root) = (0u128, 0);
    while root < count {
        let roots = widen(1 << root, errs, ties, count);
        let reached = set >> root & 1 == 1 && GroupWalk::from(node, roots, None).holds(own);
        out |= if reached { 1 << root } else { 0 };
        root += 1;
    }
    out
}

/// Whether a variant of `node` reaches `node`'s type before eating input.
const fn analyzeloops(node: &'static TypeNode) -> bool {
    GroupWalk::from(node, every(node.2.len()), None).holds(TIx::of(node.0))
}

/// Whether a leading `*` or `+` whose item calls `node`'s type in group `set` before eating input puts `Open` after
/// its first item: that type, or a type the group reaches, reaches itself, so the item can read a seed.
const fn analyzelateopen(node: &'static TypeNode, set: u128) -> bool {
    if analyzeloops(node) {
        return true;
    }
    let walk = GroupWalk::from(node, widen(set, errors(node), pieces(node), node.2.len()), None);
    let mut place = 0;
    while place < REACH_SLOTS {
        if let Some(other) = walk.held[place] {
            if analyzeloops(other) {
                return true;
            }
        }
        place += 1;
    }
    false
}

/// Whether every call to `node`'s type that its variants in `set`, and the `#[error]` variants right after each,
/// make before eating input, directly or through calls of other types, has a group inside `set`: a type's groups at
/// one start only shrink (docs/ARCH_VFILTER.md). Panics in const evaluation past `REACH_CAP` types.
const fn analyzemonotone(node: &'static TypeNode, set: u128) -> bool {
    !GroupWalk::from(node, widen(set, errors(node), pieces(node), node.2.len()), Some(set)).fail
}

/// The bytes a caller's skip of `node`'s `space` regex may eat before a call: `Regex::first`, if it skips before.
const fn analyzetrim(node: &'static TypeNode) -> [u64; 4] {
    match node.1 {
        Some((rx, true, _)) => rx.first(),
        _ => [0; 4],
    }
}

/// Per byte, `node`'s variants whose FIRST set holds it: a variant's leading bytes, with each call's `analyzetrim`
/// and the FIRST sets of every variant of its type, those worked out to a fixed point over the types the calls
/// reach. Panics in const evaluation past `REACH_CAP` types.
/// SADDLER: SHAME(TALLFUNC)
const fn analyzefirstterm(node: &'static TypeNode) -> [u128; 256] {
    let mut held: [Option<&'static TypeNode>; REACH_SLOTS] = [None; REACH_SLOTS];
    let (mut list, mut seen) = ([TIx::of(node.0).slot(REACH_SLOTS); REACH_CAP], 1);
    let (mut sets, mut trims) = ([[0u64; 4]; REACH_SLOTS], [[0u64; 4]; REACH_SLOTS]);
    (held[list[0]], trims[list[0]]) = (Some(node), analyzetrim(node));
    let (mut table, mut moved) = ([0u128; 256], true);
    while moved {
        (table, moved) = ([0; 256], false);
        let mut next = 0;
        while next < seen {
            let place = list[next];
            let Some(from) = held[place] else {
                break;
            };
            let (mut all, mut var) = (sets[place], 0);
            while var < from.2.len() {
                let (calls, mut at, mut byte) = (leading(&from.2[var]), 0, 0);
                let mut first = from.2[var].3;
                while at < calls.len() {
                    let callee = typenode(calls[at].0);
                    let tix = TIx::of(callee.0);
                    let mut slot = tix.slot(REACH_SLOTS);
                    while let Some(other) = held[slot] {
                        if TIx::of(other.0).same(tix) {
                            break;
                        }
                        slot = (slot + 1) % REACH_SLOTS;
                    }
                    if held[slot].is_none() {
                        assert!(seen < REACH_CAP, "peggen: a type reaches more than 128 types before eating input");
                        (held[slot], trims[slot], list[seen]) = (Some(callee), analyzetrim(callee), slot);
                        (seen, moved) = (seen + 1, true);
                    }
                    let mut word = 0;
                    while word < 4 {
                        first[word] |= trims[slot][word] | sets[slot][word];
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

/// Per variant of `node`, the group of its first item if that item calls `node`'s own type, else `0`.
const fn analyzeselfcall(node: &'static TypeNode) -> [u128; 128] {
    let (own, errs, count) = (TIx::of(node.0), errors(node), node.2.len());
    let (mut out, mut var) = ([0u128; 128], 0);
    while var < count {
        let calls = leading(&node.2[var]);
        if node.2[var].2 && !calls.is_empty() && TIx::of(typenode(calls[0].0).0).same(own) {
            out[var] = groupof(node, calls[0].1, errs);
        }
        var += 1;
    }
    out
}

/// Per variant `w` of `node`, the variants whose first item calls `node`'s type with a group holding `w`: those
/// that read a seed of `w` in place.
const fn analyzereaders(node: &'static TypeNode) -> [u128; 128] {
    let (heads, count) = (analyzeselfcall(node), node.2.len());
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
/// that call (`VariantRule`'s `rest`), and every variant without such a call: a variant whose first call ended where
/// the byte there is outside misses.
const fn analyzerest(node: &'static TypeNode) -> [u128; 256] {
    let (mut out, mut var) = ([0u128; 256], 0);
    while var < node.2.len() {
        let rest = match node.2[var].6 {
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

/// The variants of `node` with `_` right after a first call (`VariantRule`'s `rest`).
const fn analyzenoskip(node: &'static TypeNode) -> u128 {
    let (mut out, mut var) = (0u128, 0);
    while var < node.2.len() {
        out |= if let Some((_, true)) = node.2[var].6 { 1 << var } else { 0 };
        var += 1;
    }
    out
}

/// For group `set` of `node`, whose left-recursive variants are `keep`: those whose first item calls `node`'s type
/// with a group other than `set`, if `node` has no `#[error]` variant and every one starts with such a call, else
/// `0`; those of them outside their own first call's group; and the variants inside the first call's group of each.
const fn analyzelower(node: &'static TypeNode, set: u128, keep: u128) -> (u128, u128, u128) {
    let (heads, errs, count) = (analyzeselfcall(node), errors(node), node.2.len());
    let (mut lower, mut var) = (0u128, 0);
    while var < count {
        if keep >> var & 1 == 1 {
            if errs != 0 || heads[var] == 0 {
                return (0, 0, u128::MAX);
            }
            lower |= if heads[var] != set { 1 << var } else { 0 };
        }
        var += 1;
    }
    let (mut outer, mut common, mut var) = (0u128, u128::MAX, 0);
    while var < count {
        if lower >> var & 1 == 1 {
            outer |= if heads[var] >> var & 1 == 0 { 1 << var } else { 0 };
            common &= heads[var];
        }
        var += 1;
    }
    (lower, outer, common)
}

/// Whether a growth of `node` in group `set`, whose left-recursive variants are `keep`, is `direct`
/// (docs/ARCH_STATIC_ANALYSIS.md), so stored growth tails hold at every start.
const fn analyzedirect(node: &'static TypeNode, set: u128, keep: u128) -> bool {
    let (keep, rest) = (keep & set, set & !keep);
    if keep != 0 && rest != 0 && 127 - keep.leading_zeros() > rest.trailing_zeros() {
        return false;
    }
    let (own, errs, count) = (TIx::of(node.0), errors(node), node.2.len());
    let (tried, mut var) = (widen(keep, errs, pieces(node), count), 0);
    while keep != 0 && var < count {
        let calls = leading(&node.2[var]);
        if tried >> var & 1 == 1 {
            if !node.2[var].2 || calls.is_empty() || !TIx::of(typenode(calls[0].0).0).same(own) {
                return false;
            }
            let group = groupof(node, calls[0].1, errs);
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
    use super::{MatchType, TypeNode, analyzenames, errors};
    use crate::{Failable, Matcher, Regex, VIx};
    use alloc::vec::Vec;

    /// `Hop`: a calls `Hop@{a, b}` first; b calls `Hip` first; c, `#[error]`, calls `Top@{a}` then `Hop@{d}`; d eats.
    pub(crate) static HOP: TypeNode = ("hop", None, &[
        ("a", false, true, [0; 4], &[(&HOP.3, &["a", "b"])], 1, None),
        ("b", false, true, [0; 4], &[(&HIP.3, &[])], 1, None),
        ("c", true, false, [0; 4], &[(&TOP.3, &["a"]), (&HOP.3, &["d"])], 2, None),
        ("d", false, false, [0; 4], &[], 0, None),
    ], ());
    /// `Hip`: a calls `Hop@{a}` first; b eats.
    pub(crate) static HIP: TypeNode = ("hip", None, &[
        ("a", false, true, [0; 4], &[(&HOP.3, &["a"])], 1, None),
        ("b", false, false, [0; 4], &[], 0, None),
    ], ());
    /// `Top`: a, in two pieces, calls `Top` first, then eats; b, `#[error]`, calls `Top@{a}` first; c eats.
    pub(crate) static TOP: TypeNode = ("top", None, &[
        ("a", false, true, [0; 4], &[(&TOP.3, &[])], 1, None),
        ("a", false, false, [0; 4], &[], 0, None),
        ("b", true, true, [0; 4], &[(&TOP.3, &["a"])], 1, None),
        ("c", false, false, [0; 4], &[], 0, None),
    ], ());
    /// `Lone`: a calls `Hip@{b}` after an optional item.
    pub(crate) static LONE: TypeNode = ("lone", None, &[
        ("a", false, false, [0; 4], &[(&HIP.3, &["b"])], 1, None),
    ], ());

    /// Fixture types whose `TYPENODE` is the static of the same name; `variant` panics.
    pub(crate) struct Hop;
    pub(crate) struct Hip;
    pub(crate) struct Top;

    macro_rules! fixture {
        ($($ty:ident $node:ident;)*) => {$(
            impl MatchType for $ty {
                const TYPEPATH: &'static str = $node.0;
                const SPACETRIM: Option<(&'static Regex, bool, bool)> = None;
                const NULLABLE: bool = false;
                const TYPENODE: &'static () = &$node.3;
                fn variant(_: &mut Matcher<'_>, _: VIx) -> Failable {
                    panic!("fixture types match nothing")
                }
            }
        )*};
    }

    fixture! {
        Hop HOP;
        Hip HIP;
        Top TOP;
    }

    /// The group of `node` that a call's `names` name: its `#[parse]` variants if none.
    pub(crate) fn group(node: &'static TypeNode, names: &[&str]) -> u128 {
        let every = u128::MAX >> (128 - node.2.len());
        if names.is_empty() { every & !errors(node) } else { analyzenames(node, names) }
    }

    /// The variants of `node` in `mask`, with the `#[error]` variants right after each one's last piece.
    pub(crate) fn widen(node: &'static TypeNode, mask: u128) -> Vec<usize> {
        let errs = errors(node);
        let tied = |at: usize, mid: usize| errs >> mid & 1 == 1 || node.2[mid].0 == node.2[at].0;
        let between = |at: usize, var: usize| (at + 1..=var).all(|mid| tied(at, mid));
        let after = |var: usize| errs >> var & 1 == 1 && (0..var).any(|at| mask >> at & 1 == 1 && between(at, var));
        (0..node.2.len()).filter(|&var| mask >> var & 1 == 1 || after(var)).collect()
    }

    /// The names of the types that `node`'s variants in `mask`, with the `#[error]` variants after each, reach, each
    /// call expanding with its own group: a plain search over `(node, variant)` pairs.
    pub(crate) fn naive(node: &'static TypeNode, mask: u128) -> Vec<&'static str> {
        let (mut seen, mut done): (Vec<&'static str>, Vec<(&'static str, usize)>) = (Vec::new(), Vec::new());
        let mut todo: Vec<(&'static TypeNode, usize)> = Vec::new();
        todo.extend(widen(node, mask).into_iter().map(|var| (node, var)));
        while let Some((node, var)) = todo.pop() {
            for &(link, names) in super::leading(&node.2[var]) {
                let callee = super::typenode(link);
                if !seen.contains(&callee.0) {
                    seen.push(callee.0);
                }
                for next in widen(callee, group(callee, names)) {
                    if !done.contains(&(callee.0, next)) {
                        done.push((callee.0, next));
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
    use super::fixture::{HIP, HOP, LONE, TOP, group, naive, widen};
    use super::{TypeNode, analyzedirect, analyzefirstnont, analyzelateopen, analyzemonotone, errors, leading, typenode};
    use crate::ix::TIx;
    use alloc::vec::Vec;

    /// The fixture's nodes.
    const NODES: [&TypeNode; 4] = [&HOP, &HIP, &TOP, &LONE];

    /// For every node and variant, `analyzefirstnont` and `via` equal the naive search; `analyzelateopen` over calls
    /// of each type equals whether a reached type reaches itself; `analyzedirect` over every group and marking, and
    /// `analyzemonotone` over every group, equal their definitions.
    /// SADDLER: SHAME(TALLFUNC)
    #[test]
    fn graphs() {
        for node in NODES {
            let table = analyzefirstnont(node);
            for var in 0..node.2.len() {
                for other in NODES {
                    let want = naive(node, 1 << var).contains(&other.0);
                    assert_eq!(table.via(TIx::of(other.0)) >> var & 1 == 1, want, "{} {var} {}", node.0, other.0);
                }
            }
        }
        let calls: [(&'static TypeNode, u128); 4] = [(&HOP, 0b1000), (&HIP, 0b10), (&TOP, 0b1000), (&LONE, 0b1)];
        let looped = |name: &str| {
            let held = NODES.iter().find(|held| held.0 == name).expect("a fixture node");
            naive(held, u128::MAX >> (128 - held.2.len())).contains(&name)
        };
        for (node, set) in calls {
            let want = looped(node.0) || naive(node, set).iter().any(|name| looped(name));
            assert_eq!(analyzelateopen(node, set), want, "{}", node.0);
        }
        for node in NODES {
            let (every, errs) = (u128::MAX >> (128 - node.2.len()), errors(node));
            for set in (1..=every).filter(|set| set & errs == 0) {
                for keep in (0..=set).filter(|keep| keep & !set == 0) {
                    let marked: Vec<usize> = (0..node.2.len()).filter(|var| keep >> var & 1 == 1).collect();
                    let order = marked.iter().all(|&var| (0..var).all(|at| set >> at & 1 == 0 || keep >> at & 1 == 1));
                    let heads = widen(node, keep).into_iter().all(|at| {
                        let (rule, calls) = (&node.2[at], leading(&node.2[at]));
                        let group = calls.first().map_or(0, |call| group(typenode(call.0), call.1));
                        rule.2 && calls.first().is_some_and(|call| typenode(call.0).0 == node.0)
                            && (group == set || group & !set != 0)
                    });
                    assert_eq!(analyzedirect(node, set, keep), order && heads, "{} {set:b} {keep:b}", node.0);
                }
                let mut todo: Vec<(&'static TypeNode, usize)> = widen(node, set).iter().map(|&v| (node, v)).collect();
                let (mut done, mut want) = (Vec::new(), true);
                let inside = |at: &usize| set >> at & 1 == 1 || errs >> at & 1 == 1;
                while let Some((from, var)) = todo.pop() {
                    for &(link, names) in leading(&from.2[var]) {
                        let callee = typenode(link);
                        if callee.0 == node.0 {
                            want &= widen(callee, group(callee, names)).iter().all(inside);
                            continue;
                        }
                        for next in widen(callee, group(callee, names)) {
                            if !done.contains(&(callee.0, next)) {
                                done.push((callee.0, next));
                                todo.push((callee, next));
                            }
                        }
                    }
                }
                assert_eq!(analyzemonotone(node, set), want, "{} {set:b}", node.0);
            }
        }
    }
}
