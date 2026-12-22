//! Convention: 
//! - `Info` suffix on type name => every field generated from macro expansion time
//! - `Analysis` suffix on type name => contains fields generated using compile-time constants
//! - `Predictor` suffix on type name => can directly be used to skip branches

use crate::matcher::{Failable, Matcher};
use crate::Regex;

/// **GROUPCAP** the most variants a group lists
const GROUPCAP: usize = 128;

/// **REACHCAP** the most variants a `GroupAnalysis` lists
const REACHCAP: usize = 1024;

/// **FILLER** an empty variant of an empty type, for the unused places of a `GroupAnalysis`
const NOVARIANT: VariantAnalysis = VariantAnalysis {
    pairtype: &TypeInfo {
        path: "", vars: &[], space: None, trimhead: false, trimtail: false, skipbyte: [0; 32], skipnone: true,
    },
    pairinfo: &VariantInfo {
        numb: 0, name: "", leadcall: &[], leadbyte: [0; 32], rulecall: &[],
    },
    nextbyte: [0; 32],
    tailbyte: [0; 32],
};

/// **NOGROUP** an empty group of no type, which `all`, `select` and `TypeAnalysis::groups` fill in
const NOGROUP: GroupAnalysis = GroupAnalysis {
    path: "", list: [NOVARIANT.pairinfo; GROUPCAP], size: 0, space: None, trimhead: false, trimtail: false,
    skipbyte: [0; 32], skipnone: true, pairlist: [NOVARIANT; REACHCAP], pairsize: 0, leadbyte: [0; 32],
};

/// **WALKCAP** the most groups a `TypeAnalysis` lists
const WALKCAP: usize = 1024;

/// **Pattern** what `#[peggen(root)]` generates for a type fed into `parse`: each group a bare call of it reaches
/// - `GROUP` per group of `HELPERTYPE`, in order: its predictor; a call finds its own with `TypeAnalysis::place`
/// - `CALL` all call predictors of `VARIANT` (flattened); read only through `GROUP`
/// - `VARIANT` all variant predictors of `GROUP` (flattened), each referring to a segment of `CALL`
/// - `HELPERTYPE` the type's analysis as a root: each group it reaches, and how many of each; compile time only
/// - `HELPERGROUP` per group of `HELPERTYPE`, in order, its head analysis; compile time only
pub trait Pattern: PatternInfo {
    const GROUP: &'static [GroupPredictor];
    const CALL: &'static [CallPredictor];
    const VARIANT: &'static [VariantPredictor];
    const HELPERTYPE: &'static TypeAnalysis = &TypeInfo::of::<Self>().gather();
    const HELPERGROUP: &'static [GroupAnalysis];
}

/// **PatternInfo** what only `#[peggen]` knows of a peggen type
/// - `INFO` facts filled in by macro, in a static the impl keeps alive; a pointer, so types can point at each other
pub unsafe trait PatternInfo {
    const INFO: *const TypeInfo;
    /// **variant** matches the variant `numb` of the type at the front of the input, as `VariantInfo::func` did
    /// - `P` the root type, which `m` reads `GROUP` from
    /// - `m` the matcher
    /// - `numb` the variant's `numb`; on Miss, what it took may stay, and `choose` undoes it
    /// - `@return` whether it matched
    fn variant<P: Pattern>(m: &mut Matcher<'_, P>, numb: u8) -> Failable;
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

/// **VariantInfo** the static facts of one variant
/// - `numb` its place in declaration order, which `choose` records as `Case`
/// - `name` its name
/// - `leadcall` each call it can run before it eats input, with what can come right after each
/// - `leadbyte` each byte its leading terminals or the space among them start with: `b` at bit `b % 8` of `[b / 8]`
/// - `rulecall` each call in its rule, anywhere: its `calltype` and `callname`; `TypeAnalysis::passcall` follows them
pub struct VariantInfo {
    pub numb: u8,
    pub name: &'static str,
    pub leadcall: &'static [CallInfo],
    pub leadbyte: [u8; 32],
    pub rulecall: &'static [(*const TypeInfo, &'static [&'static str])],
}

/// **Sync** a `VariantInfo` sits in a static; it points at statics that nothing writes
unsafe impl Sync for VariantInfo {}

/// **CallInfo** one call a variant can run before it eats input, and what can come right after it
/// - `calltype` the called type's `INFO`
/// - `callname` the call's `@{…}` names, empty for all
/// - `callhead` whether it calls its variant's own type, and such calls start each way the variant eats input
/// - `callglue` whether `_` stands right after it, so that its variant skips no space there
/// - `nextnont` each call that can run right after it, before more input is eaten: its `calltype` and `callname`
/// - `nextbyte` each byte the terminals or the space right after it start with
/// - `nextnone` whether its variant can end right after it
pub struct CallInfo {
    pub calltype: *const TypeInfo,
    pub callname: &'static [&'static str],
    pub callhead: bool,
    pub callglue: bool,
    pub nextnont: &'static [(*const TypeInfo, &'static [&'static str])],
    pub nextbyte: [u8; 32],
    pub nextnone: bool,
}

/// **Sync** a `CallInfo` sits in a static; it points at statics that nothing writes
unsafe impl Sync for CallInfo {}

/// **GroupAnalysis** a call's group, built by `all` or `select`, and what it reaches before it eats input, in place
/// - `path` the called type's `path`, which tells the group's own variants apart from the pairs
/// - `list` the variants the call tries, in order, in its first `size` places; the rest hold a filler
/// - `size` how many variants the call tries
/// - `space` the called type's `space`
/// - `trimhead` the called type's `trimhead`
/// - `trimtail` the called type's `trimtail`
/// - `skipbyte` the called type's `skipbyte`
/// - `skipnone` the called type's `skipnone`
/// - `pairlist` the variants reached through calls, in the first `pairsize` places; then `FILLER`
/// - `pairsize` how many pairs it holds
/// - `leadbyte` each byte the group can start with, with the space the call skips first; as `VariantInfo::leadbyte`
pub struct GroupAnalysis {
    pub path: &'static str,
    pub list: [&'static VariantInfo; GROUPCAP],
    pub size: usize,
    pub space: Option<&'static Regex>,
    pub trimhead: bool,
    pub trimtail: bool,
    pub skipbyte: [u8; 32],
    pub skipnone: bool,
    pub pairlist: [VariantAnalysis; REACHCAP],
    pub pairsize: usize,
    pub leadbyte: [u8; 32],
}

/// **TypeAnalysis** each group a bare call of a root type reaches, through any call in any rule; compile time only
/// - `grouplist` per group, its type and `@{…}` names, in the first `groupsize` places, the root's bare group first
/// - `groupsize` how many groups it lists: the length of `Pattern::GROUP`
/// - `groupvars` how many variants its groups list in all: the length of `Pattern::VARIANT`
/// - `groupcall` how many calls with `callhead` those variants hold: the length of `Pattern::CALL`
pub struct TypeAnalysis {
    pub grouplist: [(&'static TypeInfo, &'static [&'static str]); WALKCAP],
    pub groupsize: usize,
    pub groupvars: usize,
    pub groupcall: usize,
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

/// **GroupPredictor** what `choose` reads of one group of `Pattern::GROUP`
/// - `kind` which type it is of: the place of that type's first group in `GROUP`
/// - `grow` whether it reaches its own type before it eats input, so that a call of it grows
/// - `list` its variants' predictors, in order: a segment of `Pattern::VARIANT`
pub struct GroupPredictor {
    pub kind: usize,
    pub grow: bool,
    pub list: &'static [VariantPredictor],
}

/// **VariantPredictor** predicts whether a variant needs to be accessed in choose
/// - `casenumb` its `numb`, which `choose` passes to `PatternInfo::variant` and records as `Case`
/// - `leadbyte`: bitset of all possible first bytes of this variant, right after the call's head skip
/// - `leadcall`: its calls with `callhead`, in order; empty if it has none
pub struct VariantPredictor {
    pub casenumb: u8,
    pub leadbyte: [u8; 32],
    pub leadcall: &'static [CallPredictor],
}

/// **CallPredictor** predicts whether a variant needs to be accessed given a seed
/// - `callslot`: the call's group, its place in `Pattern::GROUP`: it reads a seed of a variant listed there
/// - `gluetrim`: after this call, whether `choose` skips space before the next byte: no `_`, skip can eat nothing
/// - `nextbyte`: a set of all possible next bytes right after a seed; every byte if its variant can end there
pub struct CallPredictor {
    pub callslot: usize,
    pub gluetrim: bool,
    pub nextbyte: [u8; 32]
}

impl TypeInfo {
    /// **of** the static facts of `Ty`, at compile time
    /// - `Ty` the peggen type
    /// - `@return` what `Ty::INFO` points at
    pub const fn of<Ty: PatternInfo + ?Sized>() -> &'static TypeInfo {
        // [1] the impl's static
        unsafe { &*Ty::INFO }
    }

    /// **all** a bare call `Ty`'s group, at compile time; panics unless it has 1 to `GROUPCAP` variants
    /// - `@return` every variant, with `pass1reach` run on it in place, without `deep`
    pub const fn all(&self) -> GroupAnalysis {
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
        let mut group = GroupAnalysis { path, list, size, space, trimhead, trimtail, skipbyte, skipnone, ..NOGROUP };
        group.pass1reach(false);
        group
    }

    /// **select** the group of a call `Ty@{names}`, at compile time
    /// - `names` variants of the type, in declaration order, each once; else it panics
    /// - `@return` those variants, as `all`; panics past `GROUPCAP`, or if `pass1reach` gets to this type's others
    pub const fn select(&self, names: &[&str]) -> GroupAnalysis {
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
        let mut group = GroupAnalysis { path, list, size, space, trimhead, trimtail, skipbyte, skipnone, ..NOGROUP };
        group.pass1reach(false);
        let fits = group.inside(self, names);
        assert!(fits, "peggen: a call `Ty@…` reaches `Ty` before eating input, naming a variant outside its own");
        group
    }

    /// **gather** the type's analysis as a root, at compile time: its own bare group, then `passcall` in place
    /// - `@return` the analysis
    pub const fn gather(&'static self) -> TypeAnalysis {
        let none: &'static [&'static str] = &[];
        let mut found = TypeAnalysis { grouplist: [(self, none); WALKCAP], groupsize: 1, groupvars: 0, groupcall: 0 };
        found.passcall();
        found
    }
}

impl TypeAnalysis {
    /// **place** where a call `ty@{names}` finds its group in `grouplist`, at compile time
    /// - `ty` the called type
    /// - `names` the call's `@{…}` names, empty for all; the place lists the same variants, in order
    /// - `@return` the place, which is also its place in `Pattern::GROUP`; panics if none matches
    pub const fn place(&self, ty: &TypeInfo, names: &[&str]) -> usize {
        let mut place = 0;
        while place < self.groupsize {
            if alike(self.grouplist[place], (ty, names)) {
                return place;
            }
            place += 1;
        }
        panic!("peggen: a call is not reached from the root")
    }

    /// **groups** each listed group, in order, as `all` or `select` gives it, at compile time
    /// - `N` how many: `groupsize`; else it panics
    /// - `@return` the groups, for `Pattern::HELPERGROUP`
    pub const fn groups<const N: usize>(&self) -> [GroupAnalysis; N] {
        assert!(N == self.groupsize, "peggen: `TypeAnalysis::groups` takes `groupsize` as its length");
        let mut found = [NOGROUP; N];
        let mut place = 0;
        while place < N {
            let (ty, names) = self.grouplist[place];
            found[place] = if names.is_empty() { ty.all() } else { ty.select(names) };
            place += 1;
        }
        found
    }

    /// **passcall** lists each new group a listed variant's `rulecall` calls, and counts it, until none is new
    const fn passcall(&mut self) {
        let mut place = 0;
        while place < self.groupsize {
            let (ty, names) = self.grouplist[place];
            let mut item = 0;
            while item < ty.vars.len() {
                let var = &ty.vars[item];
                item += 1;
                if !names.is_empty() && !has(names, var.name) {
                    continue;
                }
                self.groupvars += 1;
                let mut call = 0;
                while call < var.leadcall.len() {
                    self.groupcall += var.leadcall[call].callhead as usize;
                    call += 1;
                }
                let mut call = 0;
                while call < var.rulecall.len() {
                    let (calltype, callname) = var.rulecall[call];
                    // [1] the impl's static
                    let calltype: &'static TypeInfo = unsafe { &*calltype };
                    let mut held = 0;
                    while held < self.groupsize && !alike(self.grouplist[held], (calltype, callname)) {
                        held += 1;
                    }
                    if held == self.groupsize {
                        assert!(self.groupsize < WALKCAP, "peggen: a root reaches at most WALKCAP groups");
                        self.grouplist[held] = (calltype, callname);
                        self.groupsize += 1;
                    }
                    call += 1;
                }
            }
            place += 1;
        }
    }
}

impl GroupAnalysis {
    /// **analyze** runs `pass1reach` with `deep`, then `pass2tail`, in place, at compile time
    pub const fn analyze(&mut self) {
        self.pass1reach(true);
        self.pass2tail();
    }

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

    /// **reaches** whether a pair is of the type `path` names, at compile time
    /// - `path` a type's `path`
    /// - `@return` true if the group reaches a variant of that type through calls before it eats input
    pub const fn reaches(&self, path: &str) -> bool {
        let mut place = 0;
        while place < self.pairsize {
            if same(self.pairlist[place].pairtype.path, path) {
                return true;
            }
            place += 1;
        }
        false
    }

    // I think currently fusing the shallow version (iterate once) and the deep version (actually to
    // fixed point is not a wise choice)
    /// **pass1reach** pass 1 of `analyze`, in place: clears the pairs, then lists what its `leadcall`s reach
    /// - `deep` whether to add what comes right after each call to `nextbyte` and `tailbyte`; `all` skips it
    const fn pass1reach(&mut self, deep: bool) {
        self.pairsize = 0;
        self.leadbyte = if self.trimhead { self.skipbyte } else { [0; 32] };
        if self.trimhead && !self.skipnone {
            return;
        }
        let mut place = 0;
        while place < self.size + self.pairsize {
            let var = if place < self.size { self.list[place] } else { self.pairlist[place - self.size].pairinfo };
            merge(&mut self.leadbyte, &var.leadbyte);
            let mut call = 0;
            while call < var.leadcall.len() {
                let next = if deep { after(&var.leadcall[call]) } else { [0; 32] };
                self.follow(&var.leadcall[call], &next);
                if place >= self.size {
                    merge(&mut self.pairlist[place - self.size].nextbyte, &next);
                }
                call += 1;
            }
            place += 1;
        }
    }

    /// **pass2tail** pass 2 of `analyze`: each call that can end its caller adds its `tailbyte` to those it calls
    const fn pass2tail(&mut self) {
        let mut grew = true;
        while grew {
            grew = false;
            let mut place = 0;
            while place < self.size + self.pairsize {
                let (var, tail) = if place < self.size {
                    (self.list[place], [u8::MAX; 32])
                } else {
                    let pair = &self.pairlist[place - self.size];
                    (pair.pairinfo, pair.tailbyte)
                };
                let mut call = 0;
                while call < var.leadcall.len() {
                    if var.leadcall[call].nextnone {
                        grew |= self.follow(&var.leadcall[call], &tail);
                        if place >= self.size {
                            merge(&mut self.pairlist[place - self.size].nextbyte, &tail);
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
    /// - `bytes` what comes right after the call; a variant of the group's own type starts with every byte instead
    /// - `@return` whether a `tailbyte` grew; panics past `REACHCAP` variants
    const fn follow(&mut self, call: &CallInfo, bytes: &[u8; 32]) -> bool {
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
                    let tailbyte = match (same(ty.path, self.path), ty.trimtail) {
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
/// - `@return` those bytes; each `nextnont` call's group as `all` or `select` gives it
const fn after(call: &CallInfo) -> [u8; 32] {
    let mut bytes = call.nextbyte;
    let mut place = 0;
    while place < call.nextnont.len() {
        let (ty, names) = call.nextnont[place];
        // [1] the impl's static
        let ty: &'static TypeInfo = unsafe { &*ty };
        let group = if names.is_empty() { ty.all() } else { ty.select(names) };
        merge(&mut bytes, &group.leadbyte);
        place += 1;
    }
    bytes
}

/// **alike** whether two calls `ty@{names}` try the same variants, in order, at compile time
/// - `one` a call's type and `@{…}` names, empty for all
/// - `two` the other call's
/// - `@return` whether their types have the same `path` and their names, spelled out, are the same
const fn alike(one: (&TypeInfo, &[&str]), two: (&TypeInfo, &[&str])) -> bool {
    let ((onetype, onename), (twotype, twoname)) = (one, two);
    let size = if onename.is_empty() { onetype.vars.len() } else { onename.len() };
    let more = if twoname.is_empty() { twotype.vars.len() } else { twoname.len() };
    if !same(onetype.path, twotype.path) || size != more {
        return false;
    }
    let mut place = 0;
    while place < size {
        let left = if onename.is_empty() { onetype.vars[place].name } else { onename[place] };
        let right = if twoname.is_empty() { twotype.vars[place].name } else { twoname[place] };
        if !same(left, right) {
            return false;
        }
        place += 1;
    }
    true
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


impl GroupPredictor {
    /// **pool** the predictor of each group of `P::HELPERGROUP`, in order, at compile time
    /// - `P` the root type, whose `VARIANT` holds each group's `list` in turn
    /// - `N` how many: `HELPERTYPE.groupsize`; else it panics
    /// - `@return` per group, its `kind`, its `grow` as it `reaches` its own `path`, and its `list`
    pub const fn pool<P: Pattern, const N: usize>() -> [GroupPredictor; N] {
        let (groups, vars) = (P::HELPERGROUP, P::VARIANT);
        assert!(N == groups.len(), "peggen: `GroupPredictor::pool` takes `groupsize` as its length");
        let mut found = [const { GroupPredictor { kind: 0, grow: false, list: &[] } }; N];
        let (mut place, mut done) = (0, 0);
        while place < N {
            let group = &groups[place];
            let mut kind = 0;
            while !same(groups[kind].path, group.path) {
                kind += 1;
            }
            let list = vars.split_at(done).1.split_at(group.size).0;
            found[place] = GroupPredictor { kind, grow: group.reaches(group.path), list };
            (place, done) = (place + 1, done + group.size);
        }
        found
    }
}

impl VariantPredictor {
    /// **pool** the predictor of each variant of each group of `P::HELPERGROUP`, in order, at compile time
    /// - `P` the root type, whose `CALL` holds each variant's `leadcall` in turn
    /// - `N` how many: `HELPERTYPE.groupvars`; else it panics
    /// - `@return` per variant, its `leadbyte` with that of each `leadcall`'s group in `HELPERGROUP`
    pub const fn pool<P: Pattern, const N: usize>() -> [VariantPredictor; N] {
        let (groups, calls, reach) = (P::HELPERGROUP, P::CALL, P::HELPERTYPE);
        let mut found = [const { VariantPredictor { casenumb: 0, leadbyte: [0; 32], leadcall: &[] } }; N];
        let (mut place, mut item, mut done) = (0, 0, 0);
        while place < groups.len() {
            let group = &groups[place];
            let mut slot = 0;
            while slot < group.size {
                let var = group.list[slot];
                let (mut leadbyte, mut held, mut call) = (var.leadbyte, 0, 0);
                while call < var.leadcall.len() {
                    let lead = &var.leadcall[call];
                    // [1] the impl's static
                    let ty: &'static TypeInfo = unsafe { &*lead.calltype };
                    merge(&mut leadbyte, &groups[reach.place(ty, lead.callname)].leadbyte);
                    held += lead.callhead as usize;
                    call += 1;
                }
                let leadcall = calls.split_at(done).1.split_at(held).0;
                found[item] = VariantPredictor { casenumb: var.numb, leadbyte, leadcall };
                (slot, item, done) = (slot + 1, item + 1, done + held);
            }
            place += 1;
        }
        assert!(N == item, "peggen: `VariantPredictor::pool` takes `groupvars` as its length");
        found
    }
}

impl CallPredictor {
    /// **pool** the predictor of each call with `callhead`, per variant of `P::HELPERGROUP`, in order, at compile time
    /// - `P` the root type
    /// - `N` how many: `HELPERTYPE.groupcall`; else it panics
    /// - `@return` per call, its `callslot` by `TypeAnalysis::place`, and its `gluetrim` and `nextbyte` as documented
    pub const fn pool<P: Pattern, const N: usize>() -> [CallPredictor; N] {
        let (groups, reach) = (P::HELPERGROUP, P::HELPERTYPE);
        let mut found = [const { CallPredictor { callslot: 0, gluetrim: false, nextbyte: [0; 32] } }; N];
        let (mut place, mut item) = (0, 0);
        while place < groups.len() {
            let group = &groups[place];
            let mut slot = 0;
            while slot < group.size {
                let var = group.list[slot];
                let mut call = 0;
                while call < var.leadcall.len() {
                    let lead = &var.leadcall[call];
                    call += 1;
                    if !lead.callhead {
                        continue;
                    }
                    // [1] the impl's static
                    let ty: &'static TypeInfo = unsafe { &*lead.calltype };
                    let nextbyte = if lead.nextnone { [u8::MAX; 32] } else { after(lead) };
                    let (callslot, gluetrim) = (reach.place(ty, lead.callname), !lead.callglue && group.skipnone);
                    found[item] = CallPredictor { callslot, gluetrim, nextbyte };
                    item += 1;
                }
                slot += 1;
            }
            place += 1;
        }
        assert!(N == item, "peggen: `CallPredictor::pool` takes `groupcall` as its length");
        found
    }
}
