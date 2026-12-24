use crate::arena;
use alloc::vec::Vec;
use bumpalo::Bump;
use peggen::{peggen, ErrorMsg};

/// The README calculator, its tree in a `Bump`: `+` and `-` bind looser than `*` and `/`; all four associate to
/// the left.
#[peggen(root, space = r"\s*", extra = &'b Bump)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CalcEx<'b> {
    #[parse(
        _0 = (CalcEx@{Add, Sub, Mul, Div, Paren, Num} ; arena) "+" %
        _1 = (CalcEx@{Mul, Div, Paren, Num} ; arena)
    )]
    Add(&'b CalcEx<'b>, &'b CalcEx<'b>),
    #[parse(
        _0 = (CalcEx@{Add, Sub, Mul, Div, Paren, Num} ; arena) "-" %
        _1 = (CalcEx@{Mul, Div, Paren, Num} ; arena)
    )]
    Sub(&'b CalcEx<'b>, &'b CalcEx<'b>),
    #[parse(
        _0 = (CalcEx@{Mul, Div, Paren, Num} ; arena) "*" %
        _1 = (CalcEx@{Paren, Num} ; arena)
    )]
    Mul(&'b CalcEx<'b>, &'b CalcEx<'b>),
    #[parse(
        _0 = (CalcEx@{Mul, Div, Paren, Num} ; arena) "/" %
        _1 = (CalcEx@{Paren, Num} ; arena)
    )]
    Div(&'b CalcEx<'b>, &'b CalcEx<'b>),
    #[parse("(" % _0 = (CalcEx ; arena) ")")]
    Paren(&'b CalcEx<'b>),
    #[error("unclosed parenthesis" : r"\([^)]*")]
    Unclosed,
    #[parse(_0 = (r"[0-9]+" ; |x: &str, _| x.parse::<usize>().unwrap()))]
    Num(usize),
}

/// Parses an arithmetic expression into `bump`. On any failure, returns every message: each unclosed parenthesis
/// that was skipped, and the one that stopped parsing, if any.
pub fn parse<'b>(input: &'b str, bump: &'b Bump) -> Result<CalcEx<'b>, Vec<ErrorMsg<'b>>> {
    let mut extra = bump;
    match peggen::parse::<CalcEx, &Bump>(input, &mut extra) {
        Ok((tree, messages)) if messages.is_empty() => Ok(tree),
        Ok((_, messages)) | Err(messages) => Err(messages),
    }
}

#[cfg(test)]
mod correct {
    use super::*;
    use crate::fixture::{located, mangle};
    use alloc::boxed::Box;
    use peggen::Generator;
    use peggen_examples::calc::{self as heap, CalcEx as Owned};
    use rand::{SeedableRng, rngs::StdRng};

    /// **differ** the arena and heap parsers agree on generated and edited inputs, including diagnostics
    /// A deletion can join two four-digit numbers, still within a 32-bit integer.
    #[test]
    fn differ() {
        let mut rng = StdRng::seed_from_u64(0x5EED_B0B);
        let mut g = Generator::new(&mut rng, 0).maxregex(4);
        let mut edits = StdRng::seed_from_u64(!0x5EED_B0B_u64);
        let (mut parsed, mut failed) = (0, 0);
        for _ in 0..4000 {
            let (text, _) = g.generate::<Owned, _>(&[], &mut ());
            let text = mangle(&mut edits, text);
            let bump = Bump::new();
            let found = parse(&text, &bump).map(|tree| owned(&tree)).map_err(|list| located(&text, list));
            (parsed, failed) = if found.is_ok() { (parsed + 1, failed) } else { (parsed, failed + 1) };
            assert_eq!(found, heap::parse(&text).map_err(|list| located(&text, list)), "{text:?}");
        }
        assert!(parsed > 2000 && failed > 500, "{parsed} parsed, {failed} failed");
    }

    /// The `Box` tree that `tree` stands for.
    fn owned(tree: &CalcEx) -> Owned {
        let deep = |tree: &CalcEx| Box::new(owned(tree));
        match *tree {
            CalcEx::Add(left, right) => Owned::Add(deep(left), deep(right)),
            CalcEx::Sub(left, right) => Owned::Sub(deep(left), deep(right)),
            CalcEx::Mul(left, right) => Owned::Mul(deep(left), deep(right)),
            CalcEx::Div(left, right) => Owned::Div(deep(left), deep(right)),
            CalcEx::Paren(inner) => Owned::Paren(deep(inner)),
            CalcEx::Unclosed => Owned::Unclosed,
            CalcEx::Num(value) => Owned::Num(value),
        }
    }
}
