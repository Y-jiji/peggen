use crate::matcher::Tag;
use crate::rpn::RPNReader;

/// **Assemble** builds the value of a peggen type from its recorded derivation
/// - `'a` the input's lifetime
/// - `Ex` the extra value's type: `T` under `extra = T`, any type without `extra`
pub trait Assemble<'a, Ex>: Sized {
    /// **assemble** builds the value of the next matched variant, reading its elements from the last
    /// - `assembler` records starting with a variant of this type
    /// - `input` the complete input from which regex fields borrow
    /// - `extra` the extra value; under `extra = T`, each closure gets it after its values
    /// - `@return` the value
    fn assemble(assembler: &mut impl Assembler<'a>, input: &'a str, extra: &mut Ex) -> Self;
}

/// **Assembler** reads a derivation from the outermost case down to its fields
/// - `'a` the input's lifetime
pub trait Assembler<'a> {
    /// **variant** takes the next case
    /// - `@return` the variant's declaration index
    fn variant(&mut self) -> u8;

    /// **text** takes the next regex match
    /// - `input` the complete input for this derivation
    /// - `@return` the matched slice
    fn text(&mut self, input: &'a str) -> &'a str;

    /// **many** takes the count of an option or repetition
    /// - `@return` how many items follow, first to last
    fn many(&mut self) -> usize;
}

impl<'a> Assembler<'a> for RPNReader<Tag<'a>> {
    fn variant(&mut self) -> u8 {
        let Some(Tag::Case(numb)) = self.next() else { unreachable!() };
        numb
    }

    fn text(&mut self, _: &'a str) -> &'a str {
        let Some(Tag::Text(text)) = self.next() else { unreachable!() };
        text
    }

    fn many(&mut self) -> usize {
        let Some(Tag::Many(count)) = self.next() else { unreachable!() };
        count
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
