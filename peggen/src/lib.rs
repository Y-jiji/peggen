#![no_std]
pub use peggen_core::*;
pub use peggen_macs::peggen;

#[cfg(test)]
extern crate self as peggen;
#[cfg(test)]
extern crate alloc;

#[cfg(test)]
mod correct {
    use crate::{parse, peggen};
    use alloc::boxed::Box;
    use alloc::string::String;
    use core::fmt::Write;

    /// **Expr** a grammar with each kind of element
    /// - `'a` the input's lifetime
    /// - `Pair` `(a,b)`, tried before `Add`, which starts the same
    /// - `Add` `(a+b)`
    /// - `Neg` `-a`, where `a` is a `Neg` or a `Num`
    /// - `Wrap` `<a>`, built by an end-of-rule closure
    /// - `Var` `$x`, a field of a struct type
    /// - `Ref` `&$x`, a group of a struct type's variants
    /// - `Num` a number without leading zeros
    #[peggen]
    #[derive(Debug, PartialEq)]
    enum Expr<'a> {
        #[parse("(" _0 = (Expr ; Box::new) "," _1 = (Expr ; Box::new) ")")]
        Pair(Box<Expr<'a>>, Box<Expr<'a>>),
        #[parse("(" _0 = (Expr ; Box::new) "+" _1 = (Expr ; Box::new) ")")]
        Add(Box<Expr<'a>>, Box<Expr<'a>>),
        #[parse("-" _0 = (Expr@{Neg, Num} ; Box::new))]
        Neg(Box<Expr<'a>>),
        #[parse("<" Expr ">" |_, inner, _| Box::new(inner))]
        Wrap(Box<Expr<'a>>),
        #[parse(name)]
        Var { name: Name<'a> },
        #[parse("&" _0 = (Name@{Name}))]
        Ref(Name<'a>),
        #[parse(_0 = (r"0|[1-9][0-9]{0,5}" ; |x: &str| x.parse::<u32>().unwrap()))]
        Num(u32),
    }

    /// **Name** `$x`: a struct with a lifetime
    /// - `'a` the input's lifetime
    /// - `0` the letters after `$`
    #[peggen]
    #[derive(Debug, PartialEq)]
    #[parse("$" _0 = (r"[a-z]+"))]
    struct Name<'a>(&'a str);

    /// **roll** draws a pseudo-random number
    /// - `seed` the generator state
    /// - `n` the bound
    /// - `@return` a number below `n`
    fn roll(seed: &mut u64, n: u64) -> u64 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        *seed % n
    }

    /// **draw** a random expression
    /// - `seed` the generator state
    /// - `depth` how deep it is nested; past 4, only leaves
    /// - `@return` the expression
    fn draw(seed: &mut u64, depth: u32) -> Expr<'static> {
        let word = |seed: &mut u64| ["a", "zz", "abc", "q"][roll(seed, 4) as usize];
        match roll(seed, if depth > 4 { 3 } else { 7 }) {
            0 => Expr::Num(roll(seed, 1000) as u32),
            1 => Expr::Var { name: Name(word(seed)) },
            2 => Expr::Ref(Name(word(seed))),
            3 => Expr::Pair(Box::new(draw(seed, depth + 1)), Box::new(draw(seed, depth + 1))),
            4 => Expr::Add(Box::new(draw(seed, depth + 1)), Box::new(draw(seed, depth + 1))),
            5 => (0..=roll(seed, 3)).fold(Expr::Num(roll(seed, 1000) as u32), |inner, _| Expr::Neg(Box::new(inner))),
            _ => Expr::Wrap(Box::new(draw(seed, depth + 1))),
        }
    }

    /// **show** writes an expression as `Expr` reads it
    /// - `expr` the expression
    /// - `out` gets the text
    fn show(expr: &Expr, out: &mut String) {
        let pair = |a: &Expr, op: char, b: &Expr, out: &mut String| {
            out.push('(');
            show(a, out);
            out.push(op);
            show(b, out);
            out.push(')');
        };
        match expr {
            Expr::Pair(a, b) => pair(a, ',', b, out),
            Expr::Add(a, b) => pair(a, '+', b, out),
            Expr::Neg(a) => {
                out.push('-');
                show(a, out);
            }
            Expr::Wrap(a) => {
                out.push('<');
                show(a, out);
                out.push('>');
            }
            Expr::Var { name } => _ = write!(out, "${}", name.0),
            Expr::Ref(name) => _ = write!(out, "&${}", name.0),
            Expr::Num(n) => _ = write!(out, "{n}"),
        }
    }

    /// **roundtrip** for 20000 random expressions, `parse` reads each one back from its text
    #[test]
    fn roundtrip() {
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        for _ in 0..20000 {
            let expr = draw(&mut seed, 0);
            let mut text = String::new();
            show(&expr, &mut text);
            assert_eq!(parse::<Expr>(&text), Ok(expr), "{text}");
        }
    }

    /// **group** for 20000 random expressions `a`, `parse` reads `-a` only if `a` is a `Neg` or a `Num`
    #[test]
    fn group() {
        let mut seed = 0x1405_7B7E_F767_814F_u64;
        for _ in 0..20000 {
            let expr = draw(&mut seed, 0);
            let mut text = String::from("-");
            show(&expr, &mut text);
            let fits = matches!(expr, Expr::Neg(_) | Expr::Num(_));
            assert_eq!(parse::<Expr>(&text).is_ok(), fits, "{text}");
        }
    }

    /// **mutation** for 20000 texts one edit away from a random expression's, `parse` accepts only what it writes back
    #[test]
    fn mutation() {
        let mut seed = 0x2545_F491_4F6C_DD1D_u64;
        let (mut kept, signs) = (0, b"()<>,+-&$09az");
        for _ in 0..20000 {
            let mut text = String::new();
            show(&draw(&mut seed, 0), &mut text);
            let place = roll(&mut seed, text.len() as u64 + 1) as usize;
            let sign = char::from(signs[roll(&mut seed, signs.len() as u64) as usize]);
            match roll(&mut seed, 3) {
                0 if place < text.len() => _ = text.remove(place),
                1 if place < text.len() => text.replace_range(place..place + 1, sign.encode_utf8(&mut [0; 4])),
                _ => text.insert(place, sign),
            }
            match parse::<Expr>(&text) {
                Ok(expr) => {
                    let mut back = String::new();
                    show(&expr, &mut back);
                    assert_eq!(back, text);
                    kept += 1;
                }
                Err(rest) => assert!(text.ends_with(rest), "{text}"),
            }
        }
        assert!(kept > 1000, "only {kept} edited texts parsed");
    }
}
