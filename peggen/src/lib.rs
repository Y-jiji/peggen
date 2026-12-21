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
    /// - `List` `[a, b, …]`: a `*` with a `","` separator
    /// - `Bag` `{a; b; …}`: a `+` with no separator, each item ending in `;`
    /// - `Opt` `?a!` or `?!`: a `?`
    #[peggen(space = r"[ \n]*")]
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
        #[parse("[" _0 = (Expr ; Vec::new() ; |list, item| list.push(item)) "," * "]")]
        List(Vec<Expr<'a>>),
        #[parse("{" _0 = (Expr ";" ; Vec::new() ; |bag, item| bag.push(item)) + "}")]
        Bag(Vec<Expr<'a>>),
        #[parse("?" _0 = (Expr ; |found| found.map(Box::new))? "!")]
        Opt(Option<Box<Expr<'a>>>),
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

    /// **Seq** `$x, $y, …`: names, each with its place in the extra table, which holds each name once
    /// - `'a` the input's lifetime
    /// - `More` a name, its place, then the rest, read by a group closure; built by an end-of-rule closure
    /// - `Last` the last name and its place, built by an end-of-rule closure
    #[peggen(space = r" *", extra = Vec<&'a str>)]
    enum Seq<'a> {
        #[parse(
            Name "," (Seq ; |rest, _| Box::new(rest))
            |name: Name<'a>, _, rest, table| (name.0, intern(name.0, table), rest)
        )]
        More(&'a str, usize, Box<Seq<'a>>),
        #[parse(Name |name: Name<'a>, table| (name.0, intern(name.0, table)))]
        Last(&'a str, usize),
    }

    /// **Tab** `$x, $y, …`: names folded first to last, each with its place in the extra table, which holds each once
    /// - `'a` the input's lifetime
    /// - `0` each name and its place
    #[peggen(space = r" *", extra = Vec<&'a str>)]
    #[parse(_0 = (
        Name ; |_| Vec::new() ; |list, name: Name<'a>, table| list.push((name.0, intern(name.0, table)))
    ) "," +)]
    struct Tab<'a>(Vec<(&'a str, usize)>);

    /// **Word** a word, which predicates tell apart; their insides use `?`, `*` and `+` with no closure
    /// - `'a` the input's lifetime
    /// - `Key` `let`, which no letter may follow: a `!` over a `+`
    /// - `Fun` a name, then `(`, which an `&` checks, through a `?`, a `*` and a regex, and leaves for `"("` to take
    /// - `Var` a name, which no `(` may follow: a `!` over a `+` with a `","` separator
    #[peggen]
    #[derive(Debug, PartialEq)]
    enum Word<'a> {
        #[parse("let" ((r"[a-z]") +)!)]
        Key,
        #[parse(_0 = (r"[a-z]+") (("e")? ("t") * r"[(]")& "(")]
        Fun(&'a str),
        #[parse(_0 = (r"[a-z]+") ((r"[(]") "," +)!)]
        Var(&'a str),
    }

    /// **Lead** rules that start with `?`, `*` or `+`, which the macro splits into 6 elaborated variants
    /// - `'a` the input's lifetime
    /// - `Set` `$x = 1` or `= 1`: a leading `?`
    /// - `Seq` `$x, $y #` or `#`: a leading `*` with a separator
    /// - `Run` `$x @ @ ;`: a leading `+` whose item starts with a `?`
    #[peggen(space = r" *")]
    #[derive(Debug, PartialEq)]
    enum Lead<'a> {
        #[parse(_0 = (Name ; |found| found)? "=" _1 = (r"[0-9]" ; |digit: &str| digit.parse::<u8>().unwrap()))]
        Set(Option<Name<'a>>, u8),
        #[parse(_0 = (Name ; Vec::new() ; |list, name| list.push(name)) "," * "#")]
        Seq(Vec<Name<'a>>),
        #[parse(_0 = ((Name ; |found| found)? "@" ; Vec::new() ; |list, found| list.push(found)) + ";")]
        Run(Vec<Option<Name<'a>>>),
    }

    /// **intern** the place of `name` in `table`, which gets it if missing
    /// - `name` the name
    /// - `table` the names so far, each once
    /// - `@return` its place
    fn intern<'a>(name: &'a str, table: &mut Vec<&'a str>) -> usize {
        match table.iter().position(|seen| *seen == name) {
            Some(place) => place,
            None => {
                table.push(name);
                table.len() - 1
            }
        }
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
        match roll(seed, if depth > 4 { 3 } else { 10 }) {
            0 => Expr::Num(roll(seed, 1000) as u32),
            1 => Expr::Var { name: Name(word(seed)) },
            2 => Expr::Ref(Name(word(seed))),
            3 => Expr::Pair(Box::new(draw(seed, depth + 1)), Box::new(draw(seed, depth + 1))),
            4 => Expr::Add(Box::new(draw(seed, depth + 1)), Box::new(draw(seed, depth + 1))),
            5 => (0..=roll(seed, 3)).fold(Expr::Num(roll(seed, 1000) as u32), |inner, _| Expr::Neg(Box::new(inner))),
            6 => Expr::Wrap(Box::new(draw(seed, depth + 1))),
            7 => Expr::List((0..roll(seed, 4)).map(|_| draw(seed, depth + 1)).collect()),
            8 => Expr::Bag((0..=roll(seed, 2)).map(|_| draw(seed, depth + 1)).collect()),
            _ => Expr::Opt((roll(seed, 2) == 0).then(|| Box::new(draw(seed, depth + 1)))),
        }
    }

    /// **show** writes an expression as `Expr` reads it
    /// - `expr` the expression
    /// - `out` gets the text
    /// - `gap` writes space where `Expr` allows it: around each token, but not inside `&$x`
    fn show(expr: &Expr, out: &mut String, gap: &mut dyn FnMut(&mut String)) {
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
            Expr::List(items) => series(items, false, out, gap),
            Expr::Bag(items) => series(items, true, out, gap),
            Expr::Opt(a) => {
                token("?", out, gap);
                if let Some(a) = a {
                    show(a, out, gap);
                }
                token("!", out, gap);
            }
        }
    }

    /// **token** writes `text`, with space around it as `gap` gives
    /// - `text` the token
    /// - `out` gets the text
    /// - `gap` writes space
    fn token(text: &str, out: &mut String, gap: &mut dyn FnMut(&mut String)) {
        gap(out);
        out.push_str(text);
        gap(out);
    }

    /// **series** writes a list's or a bag's items between their brackets, as `Expr` reads them
    /// - `items` the items
    /// - `bag` whether they are a bag's, `{a; b;}`, else a list's, `[a, b]`
    /// - `out` gets the text
    /// - `gap` writes space where `Expr` allows it
    fn series(items: &[Expr], bag: bool, out: &mut String, gap: &mut dyn FnMut(&mut String)) {
        token(if bag { "{" } else { "[" }, out, gap);
        for (place, item) in items.iter().enumerate() {
            if place > 0 && !bag {
                token(",", out, gap);
            }
            show(item, out, gap);
            if bag {
                token(";", out, gap);
            }
        }
        token(if bag { "}" } else { "]" }, out, gap);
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
            assert_eq!(parse::<Expr, ()>(&text, &mut ()), Ok(expr), "{text:?}");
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
            assert!(parse::<Expr, ()>(&text, &mut ()).is_err(), "{text}");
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
            let read = parse::<Edge, ()>(&text, &mut ()).map(|edge| (edge.head.0, edge.tail.0));
            assert_eq!(read.ok(), fits.then_some(("a", "b")), "{text:?}");
        }
    }

    /// **extra** for 2000 random lists of names, `parse` gives each name its place in one shared table
    #[test]
    fn extra() {
        let mut seed = 0x3C6E_F372_FE94_F82B_u64;
        for _ in 0..2000 {
            let count = roll(&mut seed, 6) + 1;
            let drawn: Vec<&str> = (0..count).map(|_| ["a", "zz", "abc", "q"][roll(&mut seed, 4) as usize]).collect();
            let text = drawn.iter().map(|name| format!("${name}")).collect::<Vec<String>>().join(" , ");
            let mut table = Vec::new();
            let mut node = parse::<Seq, Vec<&str>>(&text, &mut table).unwrap();
            let mut read = Vec::new();
            loop {
                let (name, place, rest) = match node {
                    Seq::More(name, place, rest) => (name, place, Some(rest)),
                    Seq::Last(name, place) => (name, place, None),
                };
                assert_eq!(table[place], name, "{text}");
                read.push(name);
                let Some(rest) = rest else { break };
                node = *rest;
            }
            assert_eq!(read, drawn, "{text}");
            let mut unique = table.clone();
            unique.sort();
            unique.dedup();
            assert_eq!(unique.len(), table.len(), "{text}");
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
            assert_eq!(parse::<Expr, ()>(&text, &mut ()).is_ok(), fits, "{text}");
        }
    }

    /// **mutation** for 20000 texts one edit away from a random expression's, `parse` accepts only what it writes back
    #[test]
    fn mutation() {
        let mut seed = 0x2545_F491_4F6C_DD1D_u64;
        let (mut kept, signs) = (0, b"()<>[]{},;+-?!&$09az");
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
            match parse::<Expr, ()>(&text, &mut ()) {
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

    /// **fold** for 2000 random lists of names, `Tab` folds them first to last; `parse` rejects `{}`, a bag of none
    #[test]
    fn fold() {
        assert!(parse::<Expr, ()>("{}", &mut ()).is_err());
        let mut seed = 0xA54F_F53A_5F1D_36F1_u64;
        for _ in 0..2000 {
            let count = roll(&mut seed, 6) + 1;
            let drawn: Vec<&str> = (0..count).map(|_| ["a", "zz", "abc", "q"][roll(&mut seed, 4) as usize]).collect();
            let text = drawn.iter().map(|name| format!("${name}")).collect::<Vec<String>>().join(" , ");
            let mut table = Vec::new();
            let Tab(list) = parse::<Tab, Vec<&str>>(&text, &mut table).unwrap();
            let mut first = Vec::new();
            let want: Vec<(&str, usize)> = drawn.iter().map(|name| (*name, intern(name, &mut first))).collect();
            assert_eq!((list, table), (want, first), "{text}");
        }
    }

    /// **look** for 20000 random texts of `l`, `e`, `t` and `(`, `parse` reads the `Word` the predicates pick, or none
    #[test]
    fn look() {
        let mut seed = 0x510E_527F_ADE6_82D1_u64;
        for _ in 0..20000 {
            let signs = ['l', 'e', 't', '('];
            let text: String = (0..roll(&mut seed, 6)).map(|_| signs[roll(&mut seed, 4) as usize]).collect();
            let size = text.bytes().take_while(u8::is_ascii_lowercase).count();
            let (name, rest) = text.split_at(size);
            let want = match (name, rest) {
                ("let", _) => rest.is_empty().then_some(Word::Key),
                ("", _) => None,
                (_, "(") => Some(Word::Fun(name)),
                (_, "") => Some(Word::Var(name)),
                _ => None,
            };
            assert_eq!(parse::<Word, ()>(&text, &mut ()).ok(), want, "{text:?}");
        }
    }

    /// **spell** writes a `Lead` as it reads
    /// - `lead` the value
    /// - `out` gets the text
    /// - `gap` writes space around each token
    fn spell(lead: &Lead, out: &mut String, gap: &mut dyn FnMut(&mut String)) {
        let name = |name: &Name| format!("${}", name.0);
        match lead {
            Lead::Set(found, digit) => {
                found.iter().for_each(|found| token(&name(found), out, gap));
                token("=", out, gap);
                token(&format!("{digit}"), out, gap);
            }
            Lead::Seq(list) => {
                for (place, found) in list.iter().enumerate() {
                    if place > 0 {
                        token(",", out, gap);
                    }
                    token(&name(found), out, gap);
                }
                token("#", out, gap);
            }
            Lead::Run(list) => {
                for found in list {
                    found.iter().for_each(|found| token(&name(found), out, gap));
                    token("@", out, gap);
                }
                token(";", out, gap);
            }
        }
    }

    /// **elaborate** for 20000 random `Lead`s, written with random space, `parse` reads each one back
    #[test]
    fn elaborate() {
        let mut seed = 0x9B05_688C_2B3E_6C1F_u64;
        let word = |seed: &mut u64| ["a", "zz", "abc", "q"][roll(seed, 4) as usize];
        let pick = |seed: &mut u64| (roll(seed, 2) == 0).then(|| Name(word(seed)));
        for _ in 0..20000 {
            let lead = match roll(&mut seed, 3) {
                0 => Lead::Set(pick(&mut seed), roll(&mut seed, 10) as u8),
                1 => Lead::Seq((0..roll(&mut seed, 4)).map(|_| Name(word(&mut seed))).collect()),
                _ => Lead::Run((0..=roll(&mut seed, 3)).map(|_| pick(&mut seed)).collect()),
            };
            let mut text = String::new();
            spell(&lead, &mut text, &mut |out: &mut String| out.push_str(&" "[..roll(&mut seed, 2) as usize]));
            assert_eq!(parse::<Lead, ()>(&text, &mut ()), Ok(lead), "{text:?}");
        }
    }
}
