//! Convention: 
//! - `Info` suffix on type name => every field generated from macro expansion time
//! - `Analysis` suffix on type name => contains fields generated using compile-time constants
//! - `Predictor` suffix on type name => can directly be used to skip branches

use crate::matcher::{Failable, Matcher};
use crate::Regex;

/// **WALKCAP** the most groups a `TypeAnalysis` lists
const WALKCAP: usize = 1024;

/// **GROUPCAP** the most variants a group lists
pub(crate) const GROUPCAP: usize = 128;

/// **REACHCAP** the most variants a `GroupAnalysis` lists
const REACHCAP: usize = 1024;

/// **NOGROUP** an empty group of no type, which `all`, `select` and `TypeAnalysis::groups` fill in
const NOGROUP: GroupAnalysis = GroupAnalysis {
    r#type: NOVARIANT.pairtype, list: [NOVARIANT.pairinfo; GROUPCAP], size: 0, pairlist: [NOVARIANT; REACHCAP],
    pairsize: 0, leadbyte: [0; 32],
};

/// **FILLER** an empty variant of an empty type, for the unused places of a `GroupAnalysis`
const NOVARIANT: VariantAnalysis = VariantAnalysis {
    pairtype: &TypeInfo {
        path: "", vars: &[], space: None, trimhead: false, trimtail: false, skipbyte: [0; 32], skipnone: true,
    },
    pairinfo: &VariantInfo {
        numb: 0, name: "", leadcall: &[], leadbyte: [0; 32], rulecall: &[],
    },
};

/// **GroupSelector** the variants selected by a call, shared by calls with the same names
/// - `NAMES` the names in declaration order, empty for all variants
pub trait GroupSelector {
    const NAMES: &'static [&'static str];
}

impl GroupSelector for () {
    const NAMES: &'static [&'static str] = &[];
}

/// **PatternInfo** what only `#[peggen]` knows of a peggen type
/// - `INFO` the static grammar facts, linked by pointer so types can refer to each other
/// - `NULLABLE` whether this type can accept empty input and may only be used as a root
/// - `ERRORS` each handler's message by declaration index, none at ordinary variants, empty without handlers
pub unsafe trait PatternInfo {
    const INFO: *const TypeInfo;
    const NULLABLE: bool = false;
    const ERRORS: &'static [Option<&'static str>] = &[];
    /// **variant** matches one ordinary variant or error handler
    /// - `P` the root type
    /// - `m` the matcher
    /// - `numb` the variant number
    /// - `@return` the outcome, leaving rollback on a miss to the matcher
    fn variant<P: Pattern>(m: &mut Matcher<'_, P>, numb: u8) -> Failable;
}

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

/// **TypeInfo** the static facts of a peggen type
/// - `path` its module path and name, which tells types apart at compile time, where pointers can't be compared
/// - `vars` its ordinary variants, in declaration order, 1 to 128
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
/// - `numb` its place in declaration order including error handlers
/// - `name` its name
/// - `leadcall` each call it can run before it eats input, with what can come right after each
/// - `leadbyte` possible first bytes, with `b` at bit `b % 8` of `[b / 8]` and `0xFF` reserved for EOF
/// - `rulecall` each call in its rule, anywhere: its `calltype` and `callname`; `TypeAnalysis::passcall` follows them
pub struct VariantInfo {
    pub numb: u8,
    pub name: &'static str,
    pub leadcall: &'static [CallInfo],
    pub leadbyte: [u8; 32],
    pub rulecall: &'static [(*const TypeInfo, &'static [&'static str])],
}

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

/// **GroupAnalysis** a call's group, built by `all` or `select`, and what it reaches before it eats input, in place
/// - `r#type` the called type: its `path` tells the group's own variants from the pairs; it starts with its head skip
/// - `list` the variants the call tries, in order, in its first `size` places; the rest hold a filler
/// - `size` how many variants the call tries
/// - `pairlist` the variants reached through calls, in the first `pairsize` places; then `FILLER`
/// - `pairsize` how many pairs it holds
/// - `leadbyte` each byte the group can start with, with the space the call skips first; as `VariantInfo::leadbyte`
pub struct GroupAnalysis {
    pub r#type: &'static TypeInfo,
    pub list: [&'static VariantInfo; GROUPCAP],
    pub size: usize,
    pub pairlist: [VariantAnalysis; REACHCAP],
    pub pairsize: usize,
    pub leadbyte: [u8; 32],
}

/// **VariantAnalysis** what a group's analysis finds for one variant it reaches through calls
/// - `pairtype` the variant's type
/// - `pairinfo` the variant
pub struct VariantAnalysis {
    pub pairtype: &'static TypeInfo,
    pub pairinfo: &'static VariantInfo,
}

/// **ByteSet** a byte membership test, with 0xFF reserved for EOF in predictions
/// - `Mask` a base byte and a 64-bit mask whose bit zero represents the base
/// - `Bits` the full bitmap, with byte `b` at bit `b % 8` of `[b / 8]`
pub enum ByteSet {
    Mask(u8, u64),
    Bits([u8; 32]),
}

impl ByteSet {
    /// **new** selects the representation at compile time
    /// - `bits` the original bitmap
    /// - `@return` a mask if the set fits in 64 consecutive bytes, otherwise the bitmap
    pub const fn new(bits: [u8; 32]) -> Self {
        let (mut base, mut mask, mut index) = (0, 0u64, 0);
        while index < bits.len() {
            let mut word = bits[index];
            while word != 0 {
                let byte = (index * 8) as u8 + word.trailing_zeros() as u8;
                if mask == 0 {
                    base = byte;
                }
                let shift = byte - base;
                if shift >= 64 {
                    return Self::Bits(bits);
                }
                mask |= 1u64 << shift;
                word &= word - 1;
            }
            index += 1;
        }
        Self::Mask(base, mask)
    }

    /// **contains** tests membership
    /// - `byte` the input byte or EOF
    /// - `@return` whether the set contains it
    #[inline]
    pub fn contains(&self, byte: u8) -> bool {
        match self {
            Self::Mask(base, mask) => {
                let shift = u32::from(byte).wrapping_sub(u32::from(*base));
                shift < 64 && (mask >> shift) & 1 != 0
            }
            Self::Bits(bits) => bits[usize::from(byte / 8)] >> (byte % 8) & 1 != 0,
        }
    }
}

/// **GroupPredictor** what `choose` reads of one group of `Pattern::GROUP`
/// - `kind` which type it is of: the place of that type's first group in `GROUP`
/// - `grow` whether it reaches its own type before it eats input, so that a call of it grows
/// - `lead` the group's possible first bytes, including its head skip
/// - `list` its variants' predictors, in order: a segment of `Pattern::VARIANT`
pub struct GroupPredictor {
    pub kind: usize,
    pub grow: bool,
    pub lead: ByteSet,
    pub list: &'static [VariantPredictor],
}

/// **VariantPredictor** predicts whether a variant needs to be accessed in choose
/// - `casenumb` its `numb`, also the seed identity when one of its handlers matched
/// - `leadself` whether leading calls can reach this type before consuming input, directly or indirectly
/// - `leadbyte` all possible first bytes of this variant, right after the call's head skip
/// - `leadcall`: its calls with `callhead`, in order; empty if it has none
pub struct VariantPredictor {
    pub casenumb: u8,
    pub leadself: bool,
    pub leadbyte: ByteSet,
    pub leadcall: &'static [CallPredictor],
}

/// **CallPredictor** predicts whether a variant needs to be accessed given a seed
/// - `callslot`: the call's group, its place in `Pattern::GROUP`: it reads a seed of a variant listed there
/// - `gluetrim`: after this call, whether `choose` skips space before the next byte: no `_`, skip can eat nothing
/// - `nextbyte` possible bytes after the seed, including EOF at `0xFF` if the variant can end or escalate there
pub struct CallPredictor {
    pub callslot: usize,
    pub gluetrim: bool,
    pub nextbyte: ByteSet,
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
    /// - `@return` every variant, with `pass1reach` run on it in place
    pub const fn all(&'static self) -> GroupAnalysis {
        let (vars, size) = (self.vars, self.vars.len());
        assert!(size >= 1 && size <= GROUPCAP, "peggen: a peggen type has 1 to GROUPCAP variants");
        let mut list = [&vars[0]; GROUPCAP];
        let mut place = 0;
        while place < size {
            list[place] = &vars[place];
            place += 1;
        }
        let mut group = GroupAnalysis { r#type: self, list, size, ..NOGROUP };
        group.pass1reach();
        group
    }

    /// **select** the group of a call `Ty@{names}`, at compile time
    /// - `names` variants of the type, in declaration order, each once; else it panics
    /// - `@return` those variants, as `all`; panics past `GROUPCAP`, or if `pass1reach` gets to this type's others
    pub const fn select(&'static self, names: &[&str]) -> GroupAnalysis {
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
        let mut group = GroupAnalysis { r#type: self, list, size, ..NOGROUP };
        group.pass1reach();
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

/// **Sync** a `VariantInfo` sits in a static; it points at statics that nothing writes
unsafe impl Sync for VariantInfo {}

/// **Sync** a `CallInfo` sits in a static; it points at statics that nothing writes
unsafe impl Sync for CallInfo {}

impl TypeAnalysis {
    /// **place** where a call `ty@{names}` finds its group in `grouplist`, at compile time
    /// - `ty` the called type
    /// - `names` the call's `@{…}` names, empty for all; the place lists the same variants, in order
    /// - `@return` its slot in `Pattern::GROUP`, or none if the root never reaches that group
    pub const fn place(&self, ty: &TypeInfo, names: &[&str]) -> Option<usize> {
        let mut place = 0;
        while place < self.groupsize {
            if alike(self.grouplist[place], (ty, names)) {
                return Some(place);
            }
            place += 1;
        }
        None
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

    /// **pass1reach** clears the pairs, then lists what its `leadcall`s reach, and unions their `leadbyte`, in place
    const fn pass1reach(&mut self) {
        let ty = self.r#type;
        self.pairsize = 0;
        self.leadbyte = if ty.trimhead { ty.skipbyte } else { [0; 32] };
        if ty.trimhead && !ty.skipnone {
            return;
        }
        let mut place = 0;
        while place < self.size + self.pairsize {
            let var = if place < self.size { self.list[place] } else { self.pairlist[place - self.size].pairinfo };
            merge(&mut self.leadbyte, &var.leadbyte);
            let mut call = 0;
            while call < var.leadcall.len() {
                self.follow(&var.leadcall[call]);
                call += 1;
            }
            place += 1;
        }
    }

    /// **follow** lists the variants `call` names, and adds `skipbyte` if `trimhead`
    /// - `call` the call; a head skip that must eat lists nothing; panics past `REACHCAP` variants
    const fn follow(&mut self, call: &CallInfo) {
        // [1] the impl's static
        let ty: &'static TypeInfo = unsafe { &*call.calltype };
        if ty.trimhead {
            merge(&mut self.leadbyte, &ty.skipbyte);
        }
        if ty.trimhead && !ty.skipnone {
            return;
        }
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
                    self.pairlist[held] = VariantAnalysis { pairtype: ty, pairinfo: var };
                    self.pairsize += 1;
                }
            }
            place += 1;
        }
    }
}

impl GroupPredictor {
    /// **pool** the predictor of each group of `P::HELPERGROUP`, in order, at compile time
    /// - `P` the root type, whose `VARIANT` holds each group's `list` in turn
    /// - `N` how many: `HELPERTYPE.groupsize`; else it panics
    /// - `@return` per group, its type, growth flag, first bytes and variants
    pub const fn pool<P: Pattern, const N: usize>() -> [GroupPredictor; N] {
        let (groups, vars) = (P::HELPERGROUP, P::VARIANT);
        assert!(N == groups.len(), "peggen: `GroupPredictor::pool` takes `groupsize` as its length");
        let mut found = [const { Self { kind: 0, grow: false, lead: ByteSet::Mask(0, 0), list: &[] } }; N];
        let (mut place, mut done) = (0, 0);
        while place < N {
            let group = &groups[place];
            let mut kind = 0;
            while !same(groups[kind].r#type.path, group.r#type.path) {
                kind += 1;
            }
            let list = vars.split_at(done).1.split_at(group.size).0;
            let lead = ByteSet::new(group.leadbyte);
            found[place] = Self { kind, grow: group.reaches(group.r#type.path), lead, list };
            (place, done) = (place + 1, done + group.size);
        }
        found
    }
}

impl VariantPredictor {
    /// **pool** the predictor of each variant of each group of `P::HELPERGROUP`, in order, at compile time
    /// - `P` the root type, whose `CALL` holds each variant's `leadcall` in turn
    /// - `N` how many: `HELPERTYPE.groupvars`; else it panics
    /// - `@return` each variant's seed dependency, initial bytes and direct seed readers
    pub const fn pool<P: Pattern, const N: usize>() -> [VariantPredictor; N] {
        let (groups, calls, reach) = (P::HELPERGROUP, P::CALL, P::HELPERTYPE);
        let mut found = [const {
            Self { casenumb: 0, leadself: false, leadbyte: ByteSet::Mask(0, 0), leadcall: &[] }
        }; N];
        let (mut place, mut item, mut done) = (0, 0, 0);
        while place < groups.len() {
            let group = &groups[place];
            let path = group.r#type.path;
            let grow = group.reaches(path);
            let mut slot = 0;
            while slot < group.size {
                let var = group.list[slot];
                let mut leadself = false;
                let (mut leadbyte, mut held, mut call) = (var.leadbyte, 0, 0);
                while call < var.leadcall.len() {
                    let lead = &var.leadcall[call];
                    // [1] the impl's static
                    let ty: &'static TypeInfo = unsafe { &*lead.calltype };
                    let slot = reach.place(ty, lead.callname).expect("peggen: missing leading call");
                    let target = &groups[slot];
                    merge(&mut leadbyte, &target.leadbyte);
                    if grow && !leadself {
                        leadself = same(ty.path, path) || target.reaches(path);
                    }
                    held += lead.callhead as usize;
                    call += 1;
                }
                let leadcall = calls.split_at(done).1.split_at(held).0;
                let leadbyte = ByteSet::new(leadbyte);
                found[item] = Self { casenumb: var.numb, leadself, leadbyte, leadcall };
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
        let mut found = [const { Self { callslot: 0, gluetrim: false, nextbyte: ByteSet::Mask(0, 0) } }; N];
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
                    let gluetrim = !lead.callglue && group.r#type.skipnone;
                    let callslot = reach.place(ty, lead.callname).expect("peggen: missing seed reader");
                    found[item] = Self { callslot, gluetrim, nextbyte: ByteSet::new(nextbyte) };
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
const fn merge(into: &mut [u8; 32], from: &[u8; 32]) {
    let mut place = 0;
    while place < 32 {
        into[place] |= from[place];
        place += 1;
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
