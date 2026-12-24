//! `#[peggen]` builds a parser from `#[parse]` rules and their optional `#[error]` variants
//!
//! A miss after `%` tries the following handlers from the start of the rule. The first
//! successful handler supplies the value and a message covering the text it matched.
//!
//! ```
//! use peggen::{parse, peggen};
//!
//! #[peggen(root)]
//! #[derive(Debug, PartialEq)]
//! enum Item {
//!     #[parse("[" % r"[0-9]+" "]")]
//!     Number,
//!     #[error("expected digits" : r"\[[^\]]*\]")]
//!     Invalid,
//! }
//! let (tree, errors) = parse::<Item, ()>("[x]", &mut ()).unwrap();
//! assert_eq!(tree, Item::Invalid);
//! assert_eq!(errors[0].span, "[x]");
//! assert_eq!(errors[0].text, "expected digits");
//! ```
//!
//! A `#[peggen(root, nullable)]` type may accept empty input. Only `parse` can call it.
//!
//! ```compile_fail,E0080
//! #[peggen::peggen(root, nullable)]
//! #[parse(_0 = (r"x" ; 0 ; |count: &mut usize, _| *count += 1) *)]
//! struct Run(usize);
//!
//! #[peggen::peggen(root)]
//! #[parse("[" Run "]")]
//! struct Nested;
//! ```
//!
//! A handler must follow an ordinary rule.
//!
//! ```compile_fail
//! #[peggen::peggen(root)]
//! enum Orphan {
//!     #[error("unexpected input" : "?")]
//!     Unknown,
//! }
//! ```
//!
//! A sequence takes at most one commit point.
//!
//! ```compile_fail
//! #[peggen::peggen(root)]
//! #[parse("(" % "x" % ")")]
//! struct Twice;
//! ```
//!
//! A call `Ty@{…}` that reaches `Ty` before eating input, naming a variant outside it, fails.
//! ```compile_fail,E0080
//! #[peggen::peggen(root)]
//! enum Bad {
//!     #[parse(Bad "+" r"[0-9]")]
//!     Add,
//!     #[parse(r"[0-9]")]
//!     Num,
//!     #[parse("(" Bad@{Add} ")")]
//!     Paren,
//! }
//! fn main() {}
//! ```

pub mod calc;
pub mod json;
pub mod leftrec;
pub mod nest;
#[cfg(test)]
mod oracle;
pub mod space;
pub mod trim;
