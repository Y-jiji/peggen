use crate::matcher::{Failable, Matcher};
use crate::Regex;

/// **Match** what only `#[peggen]` knows of a peggen type
/// - `INFO` its static facts
pub trait Match {
    const INFO: TypeInfo;
}

/// **TypeInfo** the static facts of a peggen type
/// - `vars` its elaborated variants, each variant's in a row, in declaration order, 1 to 128 (docs/ARCH_ELABORATE.md)
/// - `space` its space regex, if any
/// - `trimhead` whether a call of the type skips `space` before it
/// - `trimtail` whether a call of the type skips `space` after it matched
pub struct TypeInfo {
    pub vars: &'static [VariantInfo],
    pub space: Option<&'static Regex>,
    pub trimhead: bool,
    pub trimtail: bool,
}

/// **GroupInfo** the static facts of a call's group, built at compile time where the call is
/// - `vars` the called type's elaborated variants
/// - `bits` the elaborated variants the call tries: bit `n` for the one whose `numb` is `n`
/// - `space` the called type's `space`
/// - `trimhead` the called type's `trimhead`
/// - `trimtail` the called type's `trimtail`
pub struct GroupInfo {
    pub vars: &'static [VariantInfo],
    pub bits: u128,
    pub space: Option<&'static Regex>,
    pub trimhead: bool,
    pub trimtail: bool,
}

/// **VariantInfo** the static facts of one elaborated variant
/// - `numb` its place in the type's `vars`, which `choose` records as `Case`
/// - `name` its variant's name, which each elaborated variant of that variant has
/// - `func` matches it at the front of the input; on Miss, what it took may stay, and `choose` undoes it
pub struct VariantInfo {
    pub numb: u8,
    pub name: &'static str,
    pub func: fn(m: &mut Matcher<'_>) -> Failable,
}

impl TypeInfo {
    /// **all** the group of a bare call `Ty`, at compile time; panics unless it has 1 to 128 elaborated variants
    /// - `@return` every elaborated variant
    pub const fn all(&self) -> GroupInfo {
        let count = self.vars.len();
        assert!(count >= 1 && count <= 128, "peggen: a peggen type has 1 to 128 variants");
        let bits = u128::MAX >> (128 - count);
        GroupInfo { vars: self.vars, bits, space: self.space, trimhead: self.trimhead, trimtail: self.trimtail }
    }

    /// **select** the group of a call `Ty@{names}`, at compile time
    /// - `names` variants of the type, in declaration order, each once; else it panics
    /// - `@return` every elaborated variant of those variants
    pub const fn select(&self, names: &[&str]) -> GroupInfo {
        let (mut bits, mut next, mut item) = (0u128, 0, 0);
        while item < names.len() {
            let mut place = next;
            while place < self.vars.len() && !same(self.vars[place].name, names[item]) {
                place += 1;
            }
            assert!(place < self.vars.len(), "peggen: a variant group names variants of its type in order, each once");
            while place < self.vars.len() && same(self.vars[place].name, names[item]) {
                assert!(place < 128, "peggen: a variant group holds variants at places below 128 only");
                bits |= 1 << place;
                place += 1;
            }
            next = place;
            item += 1;
        }
        GroupInfo { vars: self.vars, bits, space: self.space, trimhead: self.trimhead, trimtail: self.trimtail }
    }
}

impl GroupInfo {
    /// **each** feeds the group's elaborated variants, in order, to `func` until one gives `Pass`
    /// - `Fx` the type of `func`
    /// - `func` takes a variant and gives how it ended
    /// - `@return` `Pass` if a variant gave `Pass`, else `Miss`
    pub fn each<Fx: FnMut(&'static VariantInfo) -> Failable>(&self, mut func: Fx) -> Failable {
        let mut set = self.bits;
        while set != 0 {
            let place = set.trailing_zeros() as usize;
            set &= set - 1;
            if func(&self.vars[place]) == Failable::Pass {
                return Failable::Pass;
            }
        }
        Failable::Miss
    }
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
