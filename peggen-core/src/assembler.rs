use crate::matcher::Tag;
use crate::rpn::RPNReader;

/// **Assemble** phase 2 of a peggen type: builds its value from what phase 1 matched
/// - `'a` the input's lifetime
/// - `Ex` the extra value's type: `T` under `extra = T`, any type without `extra`
pub trait Assemble<'a, Ex>: Sized {
    /// **assemble** builds the value of the next matched variant, reading its elements from the last
    /// - `assembler` what phase 1 matched; the next one must be a variant of this type
    /// - `extra` the extra value; under `extra = T`, each closure gets it after its values
    /// - `@return` the value
    fn assemble(assembler: &mut Assembler<'a>, extra: &mut Ex) -> Self;
}

/// **Assembler** phase 2: hands out what phase 1 matched, from the last to the first
/// - `'a` the input's lifetime
/// - `stack` what is left to hand out
/// - `place` how many it handed out, for panic messages
pub struct Assembler<'a> {
    stack: RPNReader<Tag<'a>>,
    place: usize,
}

impl<'a> Assembler<'a> {
    /// **new** starts handing out at the last match
    /// - `stack` the matches
    /// - `@return` the assembler
    pub(crate) fn new(stack: RPNReader<Tag<'a>>) -> Self {
        Assembler { stack, place: 0 }
    }

    /// **variant** takes the next match, a variant; panics if it is not one
    /// - `@return` the variant's place in declaration order
    pub fn variant(&mut self) -> u8 {
        match self.stack.next() {
            Some(Tag::Case(place)) => {
                self.place += 1;
                place
            }
            other => panic!("peggen: expected a variant at {}, found {:?}", self.place, other),
        }
    }

    /// **text** takes the next match, a regex's; panics if it is not one
    /// - `@return` the matched text
    pub fn text(&mut self) -> &'a str {
        match self.stack.next() {
            Some(Tag::Text(text)) => {
                self.place += 1;
                text
            }
            other => panic!("peggen: expected a regex's text at {}, found {:?}", self.place, other),
        }
    }

    /// **many** takes the next match, an option's or a repetition's count; panics if it is not one
    /// - `@return` how many items follow, first to last
    pub fn many(&mut self) -> usize {
        match self.stack.next() {
            Some(Tag::Many(count)) => {
                self.place += 1;
                count
            }
            other => panic!("peggen: expected a count at {}, found {:?}", self.place, other),
        }
    }
}

/// **calls** defines one `callN` per line, giving a closure its arguments in one call, so their types are known
macro_rules! calls {
    ($($(#[$tag:meta])* $name:ident($($arg:ident: $ty:ident),*);)*) => {$(
        #[doc = concat!("**", stringify!($name), "** runs `func` on the arguments after it")]
        #[doc = "- `@return` what `func` returns"]
        $(#[$tag])*
        pub fn $name<$($ty,)* R>(func: impl FnOnce($($ty),*) -> R, $($arg: $ty),*) -> R {
            func($($arg),*)
        }
    )*};
}

calls! {
    call0();
    call1(a: A);
    call2(a: A, b: B);
    call3(a: A, b: B, c: C);
    call4(a: A, b: B, c: C, d: D);
    call5(a: A, b: B, c: C, d: D, e: E);
    #[doc = "SHAME(MANYARG)"]
    call6(a: A, b: B, c: C, d: D, e: E, f: F);
    #[doc = "SHAME(MANYARG)"]
    call7(a: A, b: B, c: C, d: D, e: E, f: F, g: G);
    #[doc = "SHAME(MANYARG)"]
    call8(a: A, b: B, c: C, d: D, e: E, f: F, g: G, h: H);
    #[doc = "SHAME(MANYARG)"]
    call9(a: A, b: B, c: C, d: D, e: E, f: F, g: G, h: H, i: I);
    #[doc = "SHAME(MANYARG)"]
    call10(a: A, b: B, c: C, d: D, e: E, f: F, g: G, h: H, i: I, j: J);
    #[doc = "SHAME(MANYARG)"]
    call11(a: A, b: B, c: C, d: D, e: E, f: F, g: G, h: H, i: I, j: J, k: K);
    #[doc = "SHAME(MANYARG)"]
    call12(a: A, b: B, c: C, d: D, e: E, f: F, g: G, h: H, i: I, j: J, k: K, l: L);
    #[doc = "SHAME(MANYARG)"]
    call13(a: A, b: B, c: C, d: D, e: E, f: F, g: G, h: H, i: I, j: J, k: K, l: L, m: M);
}
