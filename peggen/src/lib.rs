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
    use alloc::format;
    use alloc::string::String;
    use alloc::vec::Vec;

    /// **Expr** a grammar with each kind of element; space may stand around it and between two elements but `_`
    /// - `'a` the input's lifetime
    /// - `Pair` `(a,b)`, tried before `Add`, which starts the same
    /// - `Add` `(a+b)`
    /// - `Neg` `-a`, where `a` is a `Neg` or a `Num`
    /// - `Wrap` `<a>`, built by an end-of-rule closure
    /// - `Var` `$x`, a field of a struct type
    /// - `Ref` `&$x`, a group of a struct type's variants, glued to its `&` by `_`
    /// - `Num` a number without leading zeros
    #[peggen(space = r"[ \n]*", trim = start, trim = end)]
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
        #[parse("&" _ _0 = (Name@{Name}))]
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

    /// **Head** `<x>`, which a caller may put space before but not after; `_` keeps its own space out
    /// - `'a` the input's lifetime
    /// - `0` the letters
    #[peggen(space = r" *", trim = start)]
    #[parse("<" _ _0 = (r"[a-z]+") _ ">")]
    struct Head<'a>(&'a str);

    /// **Tail** `<x>`, which a caller may put space after but not before; `_` keeps its own space out
    /// - `'a` the input's lifetime
    /// - `0` the letters
    #[peggen(space = r" *", trim = end)]
    #[parse("<" _ _0 = (r"[a-z]+") _ ">")]
    struct Tail<'a>(&'a str);

    /// **Edge** `[<x><y>]`, a `Head` then a `Tail`, with no space of its own
    /// - `'a` the input's lifetime
    /// - `head` the `Head`
    /// - `tail` the `Tail`
    #[peggen]
    #[parse("[" head tail "]")]
    struct Edge<'a> {
        head: Head<'a>,
        tail: Tail<'a>,
    }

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
    /// - `gap` writes space where `Expr` allows it: around each token, but not inside `&$x`
    fn show(expr: &Expr, out: &mut String, gap: &mut dyn FnMut(&mut String)) {
        let token = |text: &str, out: &mut String, gap: &mut dyn FnMut(&mut String)| {
            gap(out);
            out.push_str(text);
            gap(out);
        };
        match expr {
            Expr::Pair(a, b) | Expr::Add(a, b) => {
                token("(", out, gap);
                show(a, out, gap);
                token(if matches!(expr, Expr::Pair(..)) { "," } else { "+" }, out, gap);
                show(b, out, gap);
                token(")", out, gap);
            }
            Expr::Neg(a) => {
                token("-", out, gap);
                show(a, out, gap);
            }
            Expr::Wrap(a) => {
                token("<", out, gap);
                show(a, out, gap);
                token(">", out, gap);
            }
            Expr::Var { name } => token(&format!("${}", name.0), out, gap),
            Expr::Ref(name) => token(&format!("&${}", name.0), out, gap),
            Expr::Num(n) => token(&format!("{n}"), out, gap),
        }
    }

    /// **roundtrip** for 20000 random expressions, written with random space, `parse` reads each one back
    #[test]
    fn roundtrip() {
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        for _ in 0..20000 {
            let expr = draw(&mut seed, 0);
            let mut text = String::new();
            let mut gap = |out: &mut String| {
                for _ in 0..roll(&mut seed, 3) {
                    out.push(if roll(&mut seed, 2) == 0 { ' ' } else { '\n' });
                }
            };
            show(&expr, &mut text, &mut gap);
            assert_eq!(parse::<Expr>(&text), Ok(expr), "{text:?}");
        }
    }

    /// **glue** for random expressions that hold `&$x`, a space after an `&` makes `parse` miss
    #[test]
    fn glue() {
        let (mut seed, mut done) = (0x6A09_E667_F3BC_C908_u64, 0);
        while done < 1000 {
            let mut text = String::new();
            show(&draw(&mut seed, 0), &mut text, &mut |_| {});
            let marks: Vec<usize> = text.match_indices('&').map(|(place, _)| place).collect();
            if marks.is_empty() {
                continue;
            }
            text.insert(marks[roll(&mut seed, marks.len() as u64) as usize] + 1, ' ');
            assert!(parse::<Expr>(&text).is_err(), "{text}");
            done += 1;
        }
    }

    /// **trim** for 512 ways to space the 9 gaps of `[<a><b>]`, `parse` accepts only gaps inside `[` and `]`
    #[test]
    fn trim() {
        for mask in 0..512u32 {
            let mut text = String::new();
            for (place, sign) in "[<a><b>]".chars().enumerate() {
                if (mask >> place) & 1 == 1 {
                    text.push(' ');
                }
                text.push(sign);
            }
            if (mask >> 8) & 1 == 1 {
                text.push(' ');
            }
            let fits = mask & !(1 << 1 | 1 << 7) == 0;
            let read = parse::<Edge>(&text).map(|edge| (edge.head.0, edge.tail.0));
            assert_eq!(read.ok(), fits.then_some(("a", "b")), "{text:?}");
        }
    }

    /// **group** for 20000 random expressions `a`, `parse` reads `-a` only if `a` is a `Neg` or a `Num`
    #[test]
    fn group() {
        let mut seed = 0x1405_7B7E_F767_814F_u64;
        for _ in 0..20000 {
            let expr = draw(&mut seed, 0);
            let mut text = String::from("-");
            show(&expr, &mut text, &mut |_| {});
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
            show(&draw(&mut seed, 0), &mut text, &mut |_| {});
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
                    show(&expr, &mut back, &mut |_| {});
                    assert_eq!(back, text);
                    kept += 1;
                }
                Err(rest) => assert!(text.ends_with(rest), "{text}"),
            }
        }
        assert!(kept > 1000, "only {kept} edited texts parsed");
    }
}
