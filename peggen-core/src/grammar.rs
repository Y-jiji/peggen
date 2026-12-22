use crate::matcher::{Failable, Matcher};
use crate::Regex;

/// **GROUPCAP** the most variants a group lists
const GROUPCAP: usize = 128;

/// **REACHCAP** the most variants a `GroupAnalysis` lists
const REACHCAP: usize = 1024;

/// **FILLER** an empty variant of an empty type, for the unused places of a `GroupAnalysis`
const FILLER: VariantAnalysis = VariantAnalysis {
    pairtype: &TypeInfo {
        path: "", vars: &[], space: None, trimhead: false, trimtail: false, skipbyte: [0; 32], skipnone: true,
    },
    pairinfo: &VariantInfo { numb: 0, name: "", func: |_| Failable::Miss, leadnont: &[], leadbyte: [0; 32] },
    nextbyte: [0; 32],
    tailbyte: [0; 32],
};

/// **Match** what only `#[peggen]` knows of a peggen type
/// - `INFO` its static facts, in a static the impl keeps alive; a pointer, so types can point at each other
pub unsafe trait Match {
    const INFO: *const TypeInfo;
}

/// **TypeInfo** the static facts of a peggen type
/// - `path` its module path and name, which tells types apart at compile time, where pointers can't be compared
/// - `vars` its variants, in declaration order, 1 to 128
/// - `space` its space regex, if any
/// - `trimhead` whether a call of the type skips `space` before it
/// - `trimtail` whether a call of the type skips `space` after it matched
/// - `skipbyte` each byte `space` can start with; empty without `space`; laid out as `VariantInfo::leadbyte`
/// - `skipnone` whether a skip can eat nothing: no `space`, or `space` can match the empty string; else it must eat
pub struct TypeInfo {
    pub path: &'static str,
    pub vars: &'static [VariantInfo],
    pub space: Option<&'static Regex>,
    pub trimhead: bool,
    pub trimtail: bool,
    pub skipbyte: [u8; 32],
    pub skipnone: bool,
}

/// **GroupInfo** the static facts of a call's group, built at compile time where the call is
/// - `path` the called type's `path`, which tells the group's own variants apart in a `GroupAnalysis`
/// - `list` the variants the call tries, in order, in its first `size` places; the rest hold a filler
/// - `size` how many variants the call tries
/// - `space` the called type's `space`
/// - `trimhead` the called type's `trimhead`
/// - `trimtail` the called type's `trimtail`
/// - `skipbyte` the called type's `skipbyte`
/// - `skipnone` the called type's `skipnone`
pub struct GroupInfo {
    pub path: &'static str,
    pub list: [&'static VariantInfo; GROUPCAP],
    pub size: usize,
    pub space: Option<&'static Regex>,
    pub trimhead: bool,
    pub trimtail: bool,
    pub skipbyte: [u8; 32],
    pub skipnone: bool,
}

/// **VariantInfo** the static facts of one variant
/// - `numb` its place in declaration order, which `choose` records as `Case`
/// - `name` its name
/// - `func` matches it at the front of the input; on Miss, what it took may stay, and `choose` undoes it
/// - `leadnont` each call it can run before it eats input, with what can come right after each
/// - `leadbyte` each byte its leading terminals or the space among them start with: `b` at bit `b % 8` of `[b / 8]`
pub struct VariantInfo {
    pub numb: u8,
    pub name: &'static str,
    pub func: fn(m: &mut Matcher<'_>) -> Failable,
    pub leadnont: &'static [CallInfo],
    pub leadbyte: [u8; 32],
}

/// **CallInfo** one call a variant can run before it eats input, and what can come right after it
/// - `calltype` the called type's `INFO`
/// - `callname` the call's `@{…}` names, empty for all
/// - `nextnont` each call that can run right after it, before more input is eaten: its `calltype` and `callname`
/// - `nextbyte` each byte the terminals or the space right after it start with
/// - `nextnone` whether its variant can end right after it
pub struct CallInfo {
    pub calltype: *const TypeInfo,
    pub callname: &'static [&'static str],
    pub nextnont: &'static [(*const TypeInfo, &'static [&'static str])],
    pub nextbyte: [u8; 32],
    pub nextnone: bool,
}

/// **Sync** a `CallInfo` sits in a static; it points at statics that nothing writes
unsafe impl Sync for CallInfo {}

/// **GroupAnalysis** what a group can reach and start with before it eats input, through any types; compile time only
/// - `pairlist` the variants reached through calls, in the first `pairsize` places; then `FILLER`
/// - `pairsize` how many pairs it holds
/// - `leadbyte` each byte the group can start with, with the space the call skips first; as `VariantInfo::leadbyte`
pub struct GroupAnalysis {
    pub pairlist: [VariantAnalysis; REACHCAP],
    pub pairsize: usize,
    pub leadbyte: [u8; 32],
}

/// **VariantAnalysis** what a group's analysis finds for one variant it reaches through calls
/// - `pairtype` the variant's type
/// - `pairinfo` the variant
/// - `nextbyte` each byte it accepts right after a leading call; `tailbyte` too where it can end there
/// - `tailbyte` each byte that can come right after it ends; every byte for the group's own variants
pub struct VariantAnalysis {
    pub pairtype: &'static TypeInfo,
    pub pairinfo: &'static VariantInfo,
    pub nextbyte: [u8; 32],
    pub tailbyte: [u8; 32],
}

impl TypeInfo {
    /// **of** the static facts of `Ty`, at compile time
    /// - `Ty` the peggen type
    /// - `@return` what `Ty::INFO` points at
    pub const fn of<Ty: Match>() -> &'static TypeInfo {
        // [1] the impl's static
        unsafe { &*Ty::INFO }
    }

    /// **all** a bare call `Ty`'s group, at compile time; panics unless it has 1 to `GROUPCAP` variants
    /// - `@return` every variant
    pub const fn all(&self) -> GroupInfo {
        let (vars, size) = (self.vars, self.vars.len());
        assert!(size >= 1 && size <= GROUPCAP, "peggen: a peggen type has 1 to GROUPCAP variants");
        let mut list = [&vars[0]; GROUPCAP];
        let mut place = 0;
        while place < size {
            list[place] = &vars[place];
            place += 1;
        }
        let (path, space, trimhead, trimtail) = (self.path, self.space, self.trimhead, self.trimtail);
        let (skipbyte, skipnone) = (self.skipbyte, self.skipnone);
        GroupInfo { path, list, size, space, trimhead, trimtail, skipbyte, skipnone }
    }

    /// **select** the group of a call `Ty@{names}`, at compile time
    /// - `names` variants of the type, in declaration order, each once; else it panics
    /// - `@return` those variants; panics past `GROUPCAP`, or if `pass1reach` gets to this type's others
    pub const fn select(&self, names: &[&str]) -> GroupInfo {
        let vars = self.vars;
        let mut list = [&vars[0]; GROUPCAP];
        let (mut size, mut next, mut item) = (0, 0, 0);
        while item < names.len() {
            let mut place = next;
            while place < vars.len() && !same(vars[place].name, names[item]) {
                place += 1;
            }
            assert!(place < vars.len(), "peggen: a variant group names variants of its type in order, each once");
            assert!(size < GROUPCAP, "peggen: a variant group lists at most GROUPCAP variants");
            list[size] = &vars[place];
            (size, next, item) = (size + 1, place + 1, item + 1);
        }
        let (path, space, trimhead, trimtail) = (self.path, self.space, self.trimhead, self.trimtail);
        let (skipbyte, skipnone) = (self.skipbyte, self.skipnone);
        let group = GroupInfo { path, list, size, space, trimhead, trimtail, skipbyte, skipnone };
        let fits = group.pass1reach(false).inside(self, names);
        assert!(fits, "peggen: a call `Ty@…` reaches `Ty` before eating input, naming a variant outside its own");
        group
    }
}

impl GroupInfo {
    /// **each** feeds the group's variants, in order, to `func` until one gives `Pass`
    /// - `Fx` the type of `func`
    /// - `func` takes a variant and gives how it ended
    /// - `@return` `Pass` if a variant gave `Pass`, else `Miss`
    pub fn each<Fx: FnMut(&'static VariantInfo) -> Failable>(&self, mut func: Fx) -> Failable {
        for &item in &self.list[..self.size] {
            if func(item) == Failable::Pass {
                return Failable::Pass;
            }
        }
        Failable::Miss
    }

    /// **analyze** what the group can reach and start with before it eats input, through any types, at compile time
    /// - `@return` `pass1reach` with `deep`, then `pass2tail`
    pub const fn analyze(&self) -> GroupAnalysis {
        let mut found = self.pass1reach(true);
        found.pass2tail(self);
        found
    }

    /// **pass1reach** pass 1 of `analyze`: lists what its `leadnont`s reach, with `leadbyte` and `tailbyte` starts
    /// - `deep` whether to add what comes right after each call to `nextbyte` and `tailbyte`; `select` skips it
    /// - `@return` the analysis; a head skip adds `skipbyte`, and if it must eat, ends it; panics past `REACHCAP`
    const fn pass1reach(&self, deep: bool) -> GroupAnalysis {
        let leadbyte = if self.trimhead { self.skipbyte } else { [0; 32] };
        let mut found = GroupAnalysis { pairlist: [FILLER; REACHCAP], pairsize: 0, leadbyte };
        if self.trimhead && !self.skipnone {
            return found;
        }
        let mut place = 0;
        while place < self.size + found.pairsize {
            let var = if place < self.size { self.list[place] } else { found.pairlist[place - self.size].pairinfo };
            merge(&mut found.leadbyte, &var.leadbyte);
            let mut call = 0;
            while call < var.leadnont.len() {
                let next = if deep { after(&var.leadnont[call]) } else { [0; 32] };
                found.follow(&var.leadnont[call], self.path, &next);
                if place >= self.size {
                    merge(&mut found.pairlist[place - self.size].nextbyte, &next);
                }
                call += 1;
            }
            place += 1;
        }
        found
    }
}

impl GroupAnalysis {
    /// **inside** whether each pair of type `ty` names one of `names`, at compile time
    /// - `ty` the type, told apart by `path`
    /// - `names` variant names of `ty`
    /// - `@return` true if no pair of `ty` names a variant outside `names`
    pub const fn inside(&self, ty: &TypeInfo, names: &[&str]) -> bool {
        let mut place = 0;
        while place < self.pairsize {
            let pair = &self.pairlist[place];
            if same(pair.pairtype.path, ty.path) && !has(names, pair.pairinfo.name) {
                return false;
            }
            place += 1;
        }
        true
    }

    /// **pass2tail** pass 2 of `analyze`: each call that can end its caller adds its `tailbyte` to those it calls
    /// - `group` the analyzed group; repeats until nothing grows; such a caller adds its `tailbyte` to `nextbyte`
    const fn pass2tail(&mut self, group: &GroupInfo) {
        let mut grew = true;
        while grew {
            grew = false;
            let mut place = 0;
            while place < group.size + self.pairsize {
                let (var, tail) = if place < group.size {
                    (group.list[place], [u8::MAX; 32])
                } else {
                    let pair = &self.pairlist[place - group.size];
                    (pair.pairinfo, pair.tailbyte)
                };
                let mut call = 0;
                while call < var.leadnont.len() {
                    if var.leadnont[call].nextnone {
                        grew |= self.follow(&var.leadnont[call], group.path, &tail);
                        if place >= group.size {
                            merge(&mut self.pairlist[place - group.size].nextbyte, &tail);
                        }
                    }
                    call += 1;
                }
                place += 1;
            }
        }
    }

    /// **follow** lists the variants `call` names, adds `bytes` to their `tailbyte`, and adds `skipbyte` if `trimhead`
    /// - `call` the call; a head skip that must eat lists nothing; a tail skip that must eat keeps `bytes` out
    /// - `path` the analyzed group's `path`; a variant newly listed with it starts with every byte as `tailbyte`
    /// - `bytes` what comes right after the call
    /// - `@return` whether a `tailbyte` grew; panics past `REACHCAP` variants
    const fn follow(&mut self, call: &CallInfo, path: &str, bytes: &[u8; 32]) -> bool {
        // [1] the impl's static
        let ty: &'static TypeInfo = unsafe { &*call.calltype };
        if ty.trimhead {
            merge(&mut self.leadbyte, &ty.skipbyte);
        }
        if ty.trimhead && !ty.skipnone {
            return false;
        }
        let mut grew = false;
        let mut place = 0;
        while place < ty.vars.len() {
            let var = &ty.vars[place];
            if call.callname.is_empty() || has(call.callname, var.name) {
                let mut held = 0;
                while held < self.pairsize {
                    let pair = &self.pairlist[held];
                    if same(pair.pairtype.path, ty.path) && same(pair.pairinfo.name, var.name) {
                        break;
                    }
                    held += 1;
                }
                if held == self.pairsize {
                    assert!(self.pairsize < REACHCAP, "peggen: a group reaches at most REACHCAP variants");
                    let tailbyte = match (same(ty.path, path), ty.trimtail) {
                        (true, _) => [u8::MAX; 32],
                        (false, true) => ty.skipbyte,
                        (false, false) => [0; 32],
                    };
                    self.pairlist[held] = VariantAnalysis { pairtype: ty, pairinfo: var, nextbyte: [0; 32], tailbyte };
                    self.pairsize += 1;
                }
                if ty.skipnone || !ty.trimtail {
                    grew |= merge(&mut self.pairlist[held].tailbyte, bytes);
                }
            }
            place += 1;
        }
        grew
    }
}

/// **after** each byte that can come right after `call`: its `nextbyte`, and what each `nextnont` call starts with
/// - `call` the call
/// - `@return` those bytes; each `nextnont` call's group goes through `pass1reach` without `deep`
const fn after(call: &CallInfo) -> [u8; 32] {
    let mut bytes = call.nextbyte;
    let mut place = 0;
    while place < call.nextnont.len() {
        let (ty, names) = call.nextnont[place];
        // [1] the impl's static
        let ty: &'static TypeInfo = unsafe { &*ty };
        let group = if names.is_empty() { ty.all() } else { ty.select(names) };
        merge(&mut bytes, &group.pass1reach(false).leadbyte);
        place += 1;
    }
    bytes
}

/// **has** whether `names` holds `name`, at compile time
/// - `names` the names
/// - `name` the name to look for
/// - `@return` whether one of `names` is the same as `name`
const fn has(names: &[&str], name: &str) -> bool {
    let mut place = 0;
    while place < names.len() {
        if same(names[place], name) {
            return true;
        }
        place += 1;
    }
    false
}

/// **merge** adds each byte of `from` to `into`, at compile time
/// - `into` the byte set that grows
/// - `from` the byte set to add
/// - `@return` whether `into` grew
const fn merge(into: &mut [u8; 32], from: &[u8; 32]) -> bool {
    let mut grew = false;
    let mut place = 0;
    while place < 32 {
        grew |= (from[place] & !into[place]) != 0;
        into[place] |= from[place];
        place += 1;
    }
    grew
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
