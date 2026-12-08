use crate::{Assembler, Failable, LeftRecursion, Matcher, Regex, VIx};

/// Phase 1 of a peggen type: the rules collected on it, which `Matcher` calls; `LeftRecursion` feeds the skip rule.
pub trait Match: LeftRecursion {
    /// Variant names in declaration order; `vix` finds a name's `VIx` here at compile time.
    const VARIANTS: &'static [&'static str];
    /// The `#[parse]` variants in declaration order: what a bare `Type` tries.
    const PARSE: &'static [VIx];
    /// The `space` regex a call skips before its match, under `trim = true` or `start`; loop detection and `Memo`
    /// key a call by the place after it.
    fn head() -> Option<&'static Regex>;
    /// The `space` regex a call skips after its match, under `trim = true` or `end`.
    fn tail() -> Option<&'static Regex>;
    /// The `#[error]` variants after `#[parse]` variant `vix`, up to the next `#[parse]` one, in order; empty for any
    /// other `vix`.
    fn errors(vix: VIx) -> &'static [VIx];
    /// Applies variant `vix` at the front of the input; does not rewind. With `first` as `Some(seed)`, the match so
    /// far is variant `seed` of this type and stands for the first element, which is skipped; `Mismatch` unless that
    /// element calls this type with `seed` in its list. An `#[error]` variant returns only `Success` or `Mismatch`.
    /// Panics for a variant without `#[parse]` or `#[error]`. Calls `MatchVariant<VIX>::variant` for `vix`.
    fn variant(m: &mut Matcher<'_>, vix: VIx, first: Option<VIx>) -> Failable;
}

/// One variant of a peggen type, by its number `VIX` in `Match::VARIANTS`. `#[peggen]` implements it for each
/// `#[parse]` and `#[error]` variant, so each variant is its own function with its own stack frame.
pub trait MatchVariant<const VIX: u16> {
    /// Applies the variant at the front of the input, as `Match::variant` does for `VIx(VIX)`.
    fn variant(m: &mut Matcher<'_>, first: Option<VIx>) -> Failable;
}

/// Phase 2 of a peggen type.
/// With `extra = T`, `#[peggen]` implements `Assemble<'a, T>`; without it, `Assemble<'a, Ex>` for every `Ex`.
pub trait Assemble<'a, Ex>: Sized {
    /// Takes the next `Variant` tag, then reads the tags of the variant with its `VIx`, runs the closures in input
    /// order, and returns the variant. With `extra` declared, every closure gets `&mut *extra` as its last argument.
    /// Caller obligation: the next tag was pushed for one of this type's variants.
    fn assemble(assembler: &mut Assembler<'a>, extra: &mut Ex) -> Self;
}

/// The `VIx` of variant `name` in `Ty::VARIANTS`; panics in const evaluation, so a wrong variant name fails to compile.
pub const fn vix<Ty: Match>(name: &str) -> VIx {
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
    let names = Ty::VARIANTS;
    let mut place = 0;
    while place < names.len() {
        if same(names[place], name) {
            return VIx(place as u16);
        }
        place += 1;
    }
    panic!("peggen: no variant with this name")
}
