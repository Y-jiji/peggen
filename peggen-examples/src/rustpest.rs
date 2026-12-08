//! The pest grammar `rust.pest`: the productions of `rust`, as pest rules, to compare with peggen.

/// pest's parser of `rust.pest`; `Rule::Crate` reads a source file.
#[derive(pest_derive::Parser)]
#[grammar = "rust.pest"]
pub struct RustParser;
