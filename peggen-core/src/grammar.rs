use crate::{Failable, Matcher};

/// **MatchType** what only `#[peggen]` knows of a peggen type, and its dispatch
/// - `VNAME` its variant names, in declaration order, at most 128
pub trait MatchType {
    const VNAME: &'static [&'static str];

    /// **variant** matches variant `vix` at the front of the input, through its `MatchVariant`; does not undo
    /// - `m` the matcher
    /// - `vix` the variant; panics past the last
    /// - `@return` whether it matched
    fn variant(m: &mut Matcher<'_>, vix: VIx) -> Failable;
}

/// **MatchVariant** what only `#[peggen]` knows of one variant of a peggen type, and its code
/// - `VIX` the variant's place in declaration order
pub trait MatchVariant<const VIX: u16>: MatchType {
    /// **variant** matches the variant at the front of the input; does not undo
    /// - `m` the matcher
    /// - `@return` whether it matched
    fn variant(m: &mut Matcher<'_>) -> Failable;
}

/// **MatchGroup** what core works out at compile time for a call `Ty@SET`; every `MatchType` has it
/// - `SET` the variants the call names: bit `n` for the variant at place `n`; `0` names every variant
/// - `GROUP` the variants the call tries; fails to compile if `SET` names a place past the last variant
pub trait MatchGroup<const SET: u128>: MatchType {
    const GROUP: u128 = group(Self::VNAME.len(), SET);
}

impl<Ty: MatchType, const SET: u128> MatchGroup<SET> for Ty {}

/// **VIx** a variant of a peggen type, the `VIX` of its `MatchVariant`
/// - `0` its place in declaration order, below 128
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VIx(u16);

impl VIx {
    /// **get** the variant's place in declaration order
    /// - `@return` the place
    pub const fn get(self) -> u16 {
        self.0
    }

    /// **low** the first variant of a group
    /// - `set` the group: bit `n` for the variant at place `n`; panics if empty
    /// - `@return` that variant
    pub(crate) const fn low(set: u128) -> VIx {
        assert!(set != 0, "peggen: `VIx::low` got an empty group");
        VIx(set.trailing_zeros() as u16)
    }
}

/// **mask** the group a call `Ty@{names}` names, at compile time
/// - `Ty` the called type
/// - `names` variants of `Ty`, in declaration order, each once; else it fails to compile
/// - `@return` bit `n` for each name at place `n`
pub const fn mask<Ty: MatchType>(names: &[&str]) -> u128 {
    let (mut set, mut next, mut item) = (0u128, 0, 0);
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

/// **group** the variants a call tries, at compile time
/// - `count` how many variants the called type has
/// - `set` the variants the call names, `0` for every one; panics if it names a place at or past `count`
/// - `@return` the variants
const fn group(count: usize, set: u128) -> u128 {
    assert!(count <= 128, "peggen: a peggen type has at most 128 variants");
    let every = if count == 0 { 0 } else { u128::MAX >> (128 - count) };
    if set == 0 {
        return every;
    }
    assert!(set & !every == 0, "peggen: a variant group names a place past its type's last variant");
    set
}

/// **same** whether two names are equal, at compile time
/// - `a` one name
/// - `b` the other
/// - `@return` whether they have the same bytes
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
