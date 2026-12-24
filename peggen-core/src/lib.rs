#![no_std]

extern crate alloc;
mod rpn;
mod pattern;    pub use pattern::{Pattern, PatternInfo, TypeInfo, VariantInfo, CallInfo};
                pub use pattern::{TypeAnalysis, GroupAnalysis, VariantAnalysis, GroupPredictor, VariantPredictor, CallPredictor};
mod dfa;        pub use dfa::Regex;
mod matcher;    pub use matcher::{PrimitiveMatcher, Failable};
mod assembler;  pub use assembler::{Assemble, Assembler, call0, call1, call10, call11, call12, call13, call2, call3, call4, call5, call6, call7, call8, call9};

/// **parse** matches all of `input` as one `Ty`, then builds its value
/// - `'a` the input's lifetime
/// - `Ty` the root type, marked `#[peggen(root)]`
/// - `Ex` the extra value's type: `T` if `Ty` has `extra = T`; any, such as `()`, if it has none
/// - `input` the text
/// - `extra` the extra value, which `Ty`'s closures get
/// - `@return` the value; or the input left where the match ended, all of it if `Ty` did not match
pub fn parse<'a, Ty: Pattern + Assemble<'a, Ex>, Ex>(input: &'a str, extra: &mut Ex) -> Result<Ty, &'a str> {
    let mut assembler = PrimitiveMatcher::<Ty>::run(input)?;
    Ok(Ty::assemble(&mut assembler, extra))
}
