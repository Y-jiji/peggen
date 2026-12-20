#![no_std]

extern crate alloc;
mod rpn;
mod grammar;    pub use grammar::{Match, TypeInfo, GroupInfo, VariantInfo};
mod dfa;        pub use dfa::Regex;
mod matcher;    pub use matcher::{Matcher, Failable};
mod assembler;  pub use assembler::{Assemble, Assembler, call0, call1, call10, call11, call12, call2, call3, call4, call5, call6, call7, call8, call9};

/// **parse** matches all of `input` as one `Ty`, then builds its value
/// - `'a` the input's lifetime
/// - `Ty` the peggen type
/// - `input` the text
/// - `@return` the value; or the input left where the match ended, all of it if `Ty` did not match
pub fn parse<'a, Ty: Match + Assemble<'a>>(input: &'a str) -> Result<Ty, &'a str> {
    let mut assembler = Matcher::run::<Ty>(input)?;
    Ok(Ty::assemble(&mut assembler))
}
