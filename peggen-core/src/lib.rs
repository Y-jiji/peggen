#![no_std]

extern crate alloc;
use alloc::vec::Vec;

mod rpn;
#[cfg(feature = "fuzz")]
mod fuzz;
#[cfg(feature = "fuzz")]
pub use fuzz::{Fuzz, Generator};
mod pattern;    pub use pattern::{Pattern, PatternInfo, TypeInfo, VariantInfo, CallInfo, GroupSelector, ByteSet};
                pub use pattern::{TypeAnalysis, GroupAnalysis, VariantAnalysis, GroupPredictor, VariantPredictor, CallPredictor};
mod dfa;        pub use dfa::Regex;
mod matcher;    pub use matcher::{Matcher, Failable, ErrorMsg};
mod assembler;  pub use assembler::{Assemble, Assembler, call0, call1, call10, call11, call12, call13, call2, call3, call4, call5, call6, call7, call8, call9};

/// **parse** matches all of `input` as one `Ty`, then builds its value
/// - `'a` the input's lifetime
/// - `Ty` the root type, marked `#[peggen(root)]`
/// - `Ex` the extra value's type: `T` if `Ty` has `extra = T`; any, such as `()`, if it has none
/// - `input` the text
/// - `extra` the extra value, which `Ty`'s closures get
/// - `@return` the value and any recovery messages, or just the messages ending with where parsing stopped
pub fn parse<'a, Ty: Pattern + Assemble<'a, Ex>, Ex>(
    input: &'a str, extra: &mut Ex,
) -> Result<(Ty, Vec<ErrorMsg<'a>>), Vec<ErrorMsg<'a>>> {
    let (mut assembler, errors) = Matcher::<Ty>::run(input)?;
    Ok((Ty::assemble(&mut assembler, input, extra), errors))
}
