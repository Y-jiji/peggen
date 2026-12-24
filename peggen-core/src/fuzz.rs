use crate::assembler::{Assemble, Assembler};
use crate::pattern::{GROUPCAP, PatternInfo, TypeInfo};
use crate::Regex;
use alloc::string::String;
use alloc::vec::Vec;
use rand::{Rng, RngCore};

/// **Fuzz** the recursive generation code emitted for each peggen type with the `fuzz` feature
pub trait Fuzz: PatternInfo {
    /// **emit** generates one ordinary variant's sequence
    /// - `g` the active generator
    /// - `numb` the variant's declaration index
    #[doc(hidden)]
    fn emit(g: &mut Generator<'_>, numb: u8);
}

/// **Record** a generated element whose text may still move
/// - `Text` a regex match's start and end byte offsets
/// - `Case` the selected variant's declaration index
/// - `Many` the number of occurrences of an option or repetition
enum Record {
    Text(usize, usize),
    Case(u8),
    Many(usize),
}

impl<'a> Assembler<'a> for Vec<Record> {
    fn variant(&mut self) -> u8 {
        let Some(Record::Case(numb)) = self.pop() else { unreachable!() };
        numb
    }

    fn text(&mut self, input: &'a str) -> &'a str {
        let Some(Record::Text(start, end)) = self.pop() else { unreachable!() };
        &input[start..end]
    }

    fn many(&mut self) -> usize {
        let Some(Record::Many(count)) = self.pop() else { unreachable!() };
        count
    }
}

/// **DEPTH** maximum simultaneously active calls
const DEPTH: usize = 64;

/// **STEPS** attempts and generated elements allowed per derivation, including discarded work
const STEPS: usize = 1 << 16;

/// **BYTES** maximum text length of a derivation
const BYTES: usize = 1 << 20;

/// **Generator** generates a complete input and the value of the chosen derivation
/// - `'a` lifetime of the borrowed RNG
/// - `text` the generated input, borrowed only once generation finishes
/// - `tags` the records, popped in assembly order
/// - `rand` the caller's random number generator
/// - `reps` the inclusive maximum repetition count
/// - `size` the byte limit per generated regex match
/// - `deep` the remaining recursion depth
/// - `left` the remaining work budget
/// - `fail` whether the enclosing choice must roll back this attempt
pub struct Generator<'a> {
    text: String,
    tags: Vec<Record>,
    rand: &'a mut dyn RngCore,
    reps: usize,
    size: usize,
    deep: usize,
    left: usize,
    fail: bool,
}

impl<'a> Generator<'a> {
    /// **new** creates a reusable generator
    /// - `rand` the random number generator
    /// - `maxrep` the inclusive upper bound of `*` and `+` throughout the derivation
    /// - `@return` an empty generator
    pub fn new(rand: &'a mut impl Rng, maxrep: usize) -> Self {
        Self {
            text: String::new(), tags: Vec::new(), rand, reps: maxrep, size: BYTES,
            deep: DEPTH, left: STEPS, fail: false,
        }
    }

    /// **maxregex** limits each sampled regex, including whitespace, to a byte length
    /// - `bytes` the inclusive maximum, with longer required matches failing the current attempt
    /// - `@return` the generator with the limit applied
    pub fn maxregex(mut self, bytes: usize) -> Self {
        self.size = bytes.min(BYTES);
        self
    }

    /// **generate** derives an input and assembles its value directly, even if another rule would match first
    /// - `Ty` any type annotated with `#[peggen]`
    /// - `Ex` the extra value's type
    /// - `names` permitted ordinary variants, empty for all
    /// - `extra` the extra value passed to assembly closures
    /// - `@return` the input and its value, which may both borrow this generator
    ///
    /// # Panics
    /// Panics for unknown or handler names, or if no derivation fits the limits of 64 nested calls,
    /// 65,536 steps and 1 MiB of text. A required `+` needs a positive `maxrep`.
    #[track_caller]
    pub fn generate<'b, Ty, Ex>(&'b mut self, names: &[&str], extra: &mut Ex) -> (&'b str, Ty)
    where Ty: Fuzz + Assemble<'b, Ex> {
        let ty = TypeInfo::of::<Ty>();
        for name in names {
            assert!(ty.vars.iter().any(|var| var.name == *name), "peggen: unknown variant {}::{name}", ty.path);
        }
        self.text.clear();
        self.tags.clear();
        self.deep = DEPTH;
        self.left = STEPS;
        self.fail = false;
        self.choose::<Ty>(names);
        assert!(!self.fail, "peggen: no bounded derivation of {} {:?} with maxrep {}", ty.path, names, self.reps);
        let value = Ty::assemble(&mut self.tags, &self.text, extra);
        debug_assert!(self.tags.is_empty());
        (&self.text, value)
    }

    /// **step** charges work even on paths that will be rolled back
    /// - `@return` whether generation can continue
    fn step(&mut self) -> bool {
        self.fail |= self.left == 0;
        if !self.fail {
            self.left -= 1;
        }
        !self.fail
    }

    /// **restore** removes an unsuccessful attempt, preserving spent work
    /// - `start` the saved text length
    /// - `mark` the saved record count
    fn restore(&mut self, start: usize, mark: usize) {
        self.text.truncate(start);
        self.tags.truncate(mark);
        self.fail = false;
    }

    /// **literal** appends literal text
    /// - `text` the literal
    pub fn literal(&mut self, text: &str) {
        if self.step() {
            self.fail = text.len() > BYTES - self.text.len();
            if !self.fail {
                self.text.push_str(text);
            }
        }
    }

    /// **regex** generates and records a terminal
    /// - `rx` the terminal's DFA
    pub fn regex(&mut self, rx: &Regex) {
        let start = self.text.len();
        self.space(rx);
        if !self.fail {
            self.tags.push(Record::Text(start, self.text.len()));
        }
    }

    /// **space** generates an unrecorded regex match
    /// - `rx` the whitespace DFA
    pub fn space(&mut self, rx: &Regex) {
        if self.step() {
            let limit = (self.text.len() + self.size).min(BYTES);
            self.fail = !rx.sample(&mut self.text, self.rand, limit);
        }
    }

    /// **choose** tries ordinary variants in random order, including the call's head and tail skips
    /// After six nested calls, try variants without calls first to limit branching recursion.
    /// - `Ty` the called type
    /// - `names` the permitted variants, empty for all
    pub fn choose<Ty: Fuzz>(&mut self, names: &[&str]) {
        if self.fail || self.deep == 0 {
            self.fail = true;
            return;
        }
        let ty = TypeInfo::of::<Ty>();
        let (mut cases, mut size, mut leaves) = ([0; GROUPCAP], 0, 0);
        for var in ty.vars {
            if names.is_empty() || names.contains(&var.name) {
                cases[size] = var.numb;
                if self.deep <= DEPTH - 6 && var.rulecall.is_empty() {
                    cases.swap(size, leaves);
                    leaves += 1;
                }
                size += 1;
            }
        }
        let (start, mark) = (self.text.len(), self.tags.len());
        while size > 0 && self.step() {
            let pick = if leaves == 0 {
                self.rand.random_range(0..size)
            } else {
                leaves -= 1;
                cases.swap(leaves, self.rand.random_range(0..=leaves));
                leaves
            };
            size -= 1;
            cases.swap(pick, size);
            let numb = cases[size];
            self.deep -= 1;
            if ty.trimhead && let Some(rx) = ty.space {
                self.space(rx);
            }
            Ty::emit(self, numb);
            if ty.trimtail && let Some(rx) = ty.space {
                self.space(rx);
            }
            self.deep += 1;
            if !self.fail {
                self.tags.push(Record::Case(numb));
                return;
            }
            self.restore(start, mark);
        }
        self.fail = true;
    }

    /// **maybe** generates zero or one occurrence
    /// - `item` the optional sequence
    pub fn maybe(&mut self, item: impl FnOnce(&mut Self)) {
        if !self.step() {
            return;
        }
        let (start, mark) = (self.text.len(), self.tags.len());
        let mut take = self.rand.random_bool(0.5);
        if take {
            item(self);
            if self.fail {
                self.restore(start, mark);
                take = false;
            }
        }
        self.tags.push(Record::Many(take as usize));
    }

    /// **repeat** writes items in text order and arranges their records for a left-to-right fold
    /// Reversing each item and then the whole range reverses item order while preserving each item's records.
    /// - `least` the minimum item count
    /// - `sep` the separator, whose records are discarded
    /// - `item` the repeated sequence
    pub fn repeat(
        &mut self, least: usize, mut sep: impl FnMut(&mut Self), mut item: impl FnMut(&mut Self),
    ) {
        if !self.step() || least > self.reps {
            self.fail = true;
            return;
        }
        let (base, mut count) = (self.tags.len(), 0);
        let limit = self.rand.random_range(least..=self.reps);
        while count < limit {
            let (start, mark) = (self.text.len(), self.tags.len());
            if count > 0 {
                sep(self);
                self.tags.truncate(mark);
            }
            if self.step() {
                item(self);
            }
            if self.fail {
                self.restore(start, mark);
                break;
            }
            self.tags[mark..].reverse();
            count += 1;
        }
        self.tags[base..].reverse();
        self.tags.push(Record::Many(count));
        self.fail = count < least;
    }
}
