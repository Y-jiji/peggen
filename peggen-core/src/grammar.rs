use crate::ix::TIx;
use crate::analysis::{
    Reach, analyzeafter, analyzefirstnont, analyzefirstterm, analyzeglued, analyzeheads, analyzereads,
};
use crate::{Failable, Matcher, NodeRef, Regex, VIx};

/// Phase 1 of a peggen type: the rules collected on it, which `Matcher` calls, and every per-type static analysis
/// result, which `Matcher` and `CallStack` read; `#[peggen]` keeps the defaults.
pub trait Match {
    /// `module_path!()` and the type's name: what `Matcher` hashes into the type's number.
    const TITLE: &'static str;
    /// Variant names in declaration order; `mask` finds each name's place here at compile time.
    const VNAME: &'static [&'static str];
    /// Bit `n` for each `#[error]` variant `VIx(n)`. A bare `Type` tries every other variant; after `#[parse]`
    /// variant `n` fails past `%`, the `#[error]` variants right after it are tried, up to the next `#[parse]` one.
    const ERROR: u128;
    /// The `space` regex, if any.
    const SPACE: Option<&'static Regex>;
    /// Whether a caller skips `SPACE` before a call of this type, under `trim = true` or `start`; `Matcher` keys the
    /// running call by the place after it.
    const TRIMHEAD: bool;
    /// Whether a caller skips `SPACE` after a call of this type matched, under `trim = true` or `end`.
    const TRIMTAIL: bool;
    /// The type's static analysis input: `NodeRef::new(&PEGGEN_NODE)`, a `static` that `#[peggen]` emits, so
    /// `TABLE`, `MARKS` and `FIRST` are computed from it at compile time.
    const NODE: NodeRef;
    /// Whether another peggen type may call it: `#[peggen]` sets it unless `nullable`, so each of its rules eats
    /// input. Generated calls assert it in const evaluation.
    const NESTED: bool;
    /// The type's number, hashed from `TITLE`.
    const TIX: TIx = TIx::of(Self::TITLE);
    /// Bit `n` for each `#[parse]` variant `VIx(n)`: the group of a bare call.
    const PARSE: u128 = (if Self::VNAME.is_empty() { 0 } else { u128::MAX >> (128 - Self::VNAME.len()) }) & !Self::ERROR;
    /// The types its variants reach before eating input, and through which variants (docs/ARCH_STATIC_ANALYSIS.md).
    const TABLE: Reach = analyzefirstnont(Self::NODE.get());
    /// The marked variants: those whose reach holds the type itself.
    const MARKS: u128 = Self::TABLE.via(Self::TIX);
    /// Per byte, the variants whose FIRST set holds it (docs/ARCH_FIRST.md): `choose` tries only those.
    const FIRST: [u128; 256] = analyzefirstterm(Self::NODE.get());
    /// Per variant, the group of its first item if it calls this type, else `0`.
    const HEADS: [u128; 128] = analyzeheads(Self::NODE.get());
    /// Per variant `w`, the variants that read a seed of `w` in place.
    const READS: [u128; 128] = analyzereads(Self::NODE.get());
    /// Per byte, the variants whose items after the first can start with it, past the skips right after the first.
    const AFTER: [u128; 256] = analyzeafter(Self::NODE.get());
    /// The variants with `_` right after their first item.
    const GLUED: u128 = analyzeglued(Self::NODE.get());
    /// Applies variant `vix` at the front of the input; does not rewind. An `#[error]` variant returns only `Success`
    /// or `Mismatch`. Panics for a `vix` past the last variant. Calls `MatchVariant<VIX>::variant` for `vix`.
    fn variant(m: &mut Matcher<'_>, vix: VIx) -> Failable;
}

/// One variant of a peggen type, by its number `VIX` in `Match::VNAME`. `#[peggen]` implements it for each
/// `#[parse]` and `#[error]` variant, so each variant is its own function with its own stack frame.
pub trait MatchVariant<const VIX: u16> {
    /// Applies the variant at the front of the input, as `Match::variant` does for `VIx(VIX)`.
    fn variant(m: &mut Matcher<'_>) -> Failable;
}

/// Bit `n` for each of `names`, `n` being its place in `Ty::VNAME`. Panics in const evaluation, so it fails to
/// compile, unless each name is a variant of `Ty`, in declaration order, each once, at a place below 128.
pub const fn mask<Ty: Match>(names: &[&str]) -> u128 {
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
    let mut set: u128 = 0;
    let mut next = 0;
    let mut item = 0;
    while item < names.len() {
        let mut place = next;
        while place < Ty::VNAME.len() && !same(Ty::VNAME[place], names[item]) {
            place += 1;
        }
        assert!(place < Ty::VNAME.len(), "peggen: a variant group names variants of its type in order, each once");
        assert!(place < 128, "peggen: a variant group holds variants at places below 128 only");
        set |= 1 << place;
        next = place + 1;
        item += 1;
    }
    set
}
