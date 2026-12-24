#[cfg(test)]
mod correct {
    use peggen::{Generator, TypeInfo, parse, peggen};
    use rand::{SeedableRng, rngs::StdRng};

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
    #[peggen(root, space = r"[ \n]*")]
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

    /// **Pin** `<x>!`: a call of `Head`, which skips space before it, then `!`; only the analysis reads it
    #[peggen]
    #[parse(Head "!")]
    struct Pin;

    /// **Edge** `[<x><y>]`, a `Head` then a `Tail`, with no space of its own
    /// - `'a` the input's lifetime
    /// - `head` the `Head`
    /// - `tail` the `Tail`
    #[peggen(root)]
    #[parse("[" head tail "]")]
    struct Edge<'a> {
        head: Head<'a>,
        tail: Tail<'a>,
    }

    /// **Seq** `$x, $y, …`: names, each with its place in the extra table, which holds each name once
    /// - `'a` the input's lifetime
    /// - `More` a name, its place, then the rest, read by a group closure; built by an end-of-rule closure
    /// - `Last` the last name and its place, built by an end-of-rule closure
    #[peggen(root, space = r" *", extra = Vec<&'a str>)]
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
    #[peggen(root, space = r" *", extra = Vec<&'a str>)]
    #[parse(_0 = (
        Name ; |_| Vec::new() ; |list, name: Name<'a>, table| list.push((name.0, intern(name.0, table)))
    ) "," +)]
    struct Tab<'a>(Vec<(&'a str, usize)>);

    /// **Lead** rules that start with `?`, `*` or `+`, whose leading calls the macro lists
    /// - `'a` the input's lifetime
    /// - `Set` `$x = 1` or `= 1`: a leading `?`
    /// - `Seq` `$x, $y #` or `#`: a leading `*` with a separator
    /// - `Run` `$x @ @ ;`: a leading `+` whose item starts with a `?`
    #[peggen(root, space = r" *")]
    #[derive(Debug, PartialEq)]
    enum Lead<'a> {
        #[parse(_0 = (Name ; |found| found)? "=" _1 = (r"[0-9]" ; |digit: &str| digit.parse::<u8>().unwrap()))]
        Set(Option<Name<'a>>, u8),
        #[parse(_0 = (Name ; Vec::new() ; |list, name| list.push(name)) "," * "#")]
        Seq(Vec<Name<'a>>),
        #[parse(_0 = ((Name ; |found| found)? "@" ; Vec::new() ; |list, found| list.push(found)) + ";")]
        Run(Vec<Option<Name<'a>>>),
    }

    /// **Sum** `1 + 2 + 3`, left-recursive; only the compile-time analysis reads it
    /// - `Add` `Sum@{Add, Num} "+" r"[0-9]"`, whose call skips the space before it, as `Sum` trims both ends
    /// - `Num` `r"[0-9]"`
    #[peggen(space = r" *")]
    enum Sum {
        #[parse(Sum@{Add, Num} "+" r"[0-9]")]
        Add,
        #[parse(r"[0-9]")]
        Num,
    }

    /// **Row** `$x, $y $z`: names with `,` or nothing between two, as `(",")?`, a `sep` that leaves no record
    /// - `'a` the input's lifetime
    /// - `0` the names
    #[peggen(root, space = r" *")]
    #[derive(Debug, PartialEq)]
    #[parse(_0 = (Name ; Vec::new() ; |list, name| list.push(name)) (",")? +)]
    struct Row<'a>(Vec<Name<'a>>);

    /// **Cut** `$x;$y,$z`: names with `,` or `;` between two, as `r"[,;]"`, a `sep` whose text is dropped
    /// - `'a` the input's lifetime
    /// - `0` the names
    #[peggen(root, space = r" *")]
    #[derive(Debug, PartialEq)]
    #[parse(_0 = (Name ; Vec::new() ; |list, name| list.push(name)) r"[,;]" +)]
    struct Cut<'a>(Vec<Name<'a>>);

    /// **Gap** `a b b_c` or ` b_c`, where `space = r" +"` can't match the empty string, so each skip must eat space
    /// - `0` whether `a` came; a skip comes after the `?` either way
    /// - `1` how many `b`s came, each after a skip
    #[peggen(space = r" +", trim = end)]
    #[derive(Debug, PartialEq)]
    #[parse(
        _0 = (r"a" ; |found: Option<&str>| found.is_some())? _1 = (r"b" ; 0 ; |count: &mut u8, _| *count += 1) + _ "c"
    )]
    struct Gap(bool, u8);

    /// **Held** `<x>`, where `space = r" +"`: a call needs space before it; `_` keeps its own space out
    #[peggen(space = r" +", trim = start)]
    #[parse("<" _ r"[a-z]+" _ ">")]
    struct Held;

    /// **Hard** a `Gap` or a `Held`, then `!`, with no space of its own
    /// - `Lean` `a b_c !`: the `Gap`, whose call needs space after it
    /// - `Firm` ` <x>!`: the `Held`
    #[peggen(root)]
    #[derive(Debug, PartialEq)]
    enum Hard {
        #[parse(_0 = (Gap) "!")]
        Lean(Gap),
        #[parse(Held "!")]
        Firm,
    }

    /// **Late** `Pin` after `?`s, where `space = r" +"`: a skip that must eat comes first, so `Pin` does not lead
    /// - `One` `(a)? Pin`: a skip stands right before the call; only the analysis reads it
    /// - `Two` `(a)? (a)? _ Pin`: a skip stands between the two `?`s; only the analysis reads it
    #[peggen(space = r" +", trim = end)]
    enum Late {
        #[parse((r"a" ; |found| found)? Pin)]
        One,
        #[parse((r"a" ; |found| found)? (r"a" ; |found| found)? _ Pin)]
        Two,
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

    /// **show** the canonical spelling of a parsed expression, without whitespace
    /// - `expr` the result of parsing an edited input
    /// - `@return` its spelling
    fn show(expr: &Expr) -> String {
        match expr {
            Expr::Pair(a, b) => format!("({},{})", show(a), show(b)),
            Expr::Add(a, b) => format!("({}+{})", show(a), show(b)),
            Expr::Neg(a) => format!("-{}", show(a)),
            Expr::Wrap(a) => format!("<{}>", show(a)),
            Expr::Var { name } => format!("${}", name.0),
            Expr::Ref(name) => format!("&${}", name.0),
            Expr::Num(n) => n.to_string(),
            Expr::List(items) => format!("[{}]", items.iter().map(show).collect::<Vec<_>>().join(",")),
            Expr::Bag(items) => format!("{{{};}}", items.iter().map(show).collect::<Vec<_>>().join(";")),
            Expr::Opt(a) => format!("?{}!", a.as_deref().map(show).unwrap_or_default()),
        }
    }

    /// **roundtrip** generated expressions with random spaces parse back to the chosen trees
    #[test]
    fn roundtrip() {
        let mut rng = StdRng::seed_from_u64(0x9E37_79B9_7F4A_7C15);
        let mut g = Generator::new(&mut rng, 3);
        for _ in 0..20000 {
            let (text, expr) = g.generate::<Expr, _>(&[], &mut ());
            assert_eq!(parse::<Expr, _>(text, &mut ()), Ok((expr, vec![])), "{text:?}");
        }
    }

    /// **glue** for random expressions that hold `&$x`, a space after an `&` makes `parse` miss
    #[test]
    fn glue() {
        let mut seed = 0x6A09_E667_F3BC_C908_u64;
        let mut rng = StdRng::seed_from_u64(!seed);
        let mut g = Generator::new(&mut rng, 3);
        let mut done = 0;
        while done < 1000 {
            let (text, _) = g.generate::<Expr, _>(&[], &mut ());
            let marks: Vec<usize> = text.match_indices('&').map(|(place, _)| place).collect();
            if marks.is_empty() {
                continue;
            }
            let mut text = text.to_owned();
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
            let read = parse::<Edge, ()>(&text, &mut ()).map(|(edge, _)| (edge.head.0, edge.tail.0));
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
            let (mut node, errors) = parse::<Seq, Vec<&str>>(&text, &mut table).unwrap();
            assert!(errors.is_empty());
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
        let mut rng = StdRng::seed_from_u64(0x1405_7B7E_F767_814F);
        let mut g = Generator::new(&mut rng, 3);
        for _ in 0..20000 {
            let (text, expr) = g.generate::<Expr, _>(&[], &mut ());
            let text = format!("-{text}");
            let fits = matches!(expr, Expr::Neg(_) | Expr::Num(_));
            assert_eq!(parse::<Expr, ()>(&text, &mut ()).is_ok(), fits, "{text}");
        }
    }

    /// **mutation** for 20000 texts one edit away from a random expression's, `parse` accepts only what it writes back
    #[test]
    fn mutation() {
        let mut seed = 0x2545_F491_4F6C_DD1D_u64;
        let mut rng = StdRng::seed_from_u64(!seed);
        let mut g = Generator::new(&mut rng, 3);
        let (mut kept, signs) = (0, b"()<>[]{},;+-?!&$09az");
        for _ in 0..20000 {
            let (text, _) = g.generate::<Expr, _>(&[], &mut ());
            let mut text: String = text.split_ascii_whitespace().collect();
            let place = roll(&mut seed, text.len() as u64 + 1) as usize;
            let sign = char::from(signs[roll(&mut seed, signs.len() as u64) as usize]);
            match roll(&mut seed, 3) {
                0 if place < text.len() => _ = text.remove(place),
                1 if place < text.len() => text.replace_range(place..place + 1, sign.encode_utf8(&mut [0; 4])),
                _ => text.insert(place, sign),
            }
            match parse::<Expr, ()>(&text, &mut ()) {
                Ok((expr, errors)) => {
                    assert!(errors.is_empty());
                    assert_eq!(show(&expr), text);
                    kept += 1;
                }
                Err(errors) => {
                    assert_eq!(errors.len(), 1);
                    assert!(text.ends_with(errors[0].span), "{text}");
                }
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
            let (Tab(list), errors) = parse::<Tab, Vec<&str>>(&text, &mut table).unwrap();
            assert!(errors.is_empty());
            let mut first = Vec::new();
            let want: Vec<(&str, usize)> = drawn.iter().map(|name| (*name, intern(name, &mut first))).collect();
            assert_eq!((list, table), (want, first), "{text}");
        }
    }

    /// **leading** for 20000 random `Lead`s with random space, `parse` reads each back; `all` foresees each first byte
    #[test]
    fn leading() {
        const FOUND: (usize, [u8; 32]) = {
            let found = TypeInfo::of::<Lead<'static>>().all();
            (found.pairsize, found.leadbyte)
        };
        assert_eq!(FOUND, (1, bits(b" #$=@")));
        let (_, head) = FOUND;
        let mut rng = StdRng::seed_from_u64(0x9B05_688C_2B3E_6C1F);
        let mut g = Generator::new(&mut rng, 3);
        for _ in 0..20000 {
            let (text, lead) = g.generate::<Lead, _>(&[], &mut ());
            let rest = text.trim_start().as_bytes();
            assert_eq!(head[usize::from(rest[0] / 8)] >> (rest[0] % 8) & 1, 1, "{text:?}");
            assert_eq!(parse::<Lead, _>(text, &mut ()), Ok((lead, Vec::new())), "{text:?}");
        }
    }

    /// **reach** at compile time, what `Sum@{Add, Num}` and `Pin` start with
    #[test]
    fn reach() {
        const FOUND: (usize, [&str; 2], [u8; 32]) = {
            let found = TypeInfo::of::<Sum>().select(&["Add", "Num"]);
            let (one, two) = (&found.pairlist[0], &found.pairlist[1]);
            (found.pairsize, [one.pairinfo.name, two.pairinfo.name], found.leadbyte)
        };
        assert_eq!(FOUND, (2, ["Add", "Num"], bits(b" 0123456789")));
        const PIN: [u8; 32] = TypeInfo::of::<Pin>().all().leadbyte;
        assert_eq!(PIN, bits(b" <"));
    }

    /// **first** for 20000 random expressions, written with random space, their first byte is in `leadbyte`
    #[test]
    fn first() {
        const LEAD: [u8; 32] = TypeInfo::of::<Expr<'static>>().all().leadbyte;
        let mut rng = StdRng::seed_from_u64(0x1F83_D9AB_FB41_BD6B);
        let mut g = Generator::new(&mut rng, 3);
        for _ in 0..20000 {
            let (text, _) = g.generate::<Expr, _>(&[], &mut ());
            let byte = text.as_bytes()[0];
            assert_eq!(LEAD[usize::from(byte / 8)] >> (byte % 8) & 1, 1, "{text:?}");
        }
    }

    /// **row** optional commas and regex separators leave only the names for assembly
    #[test]
    fn row() {
        let mut rng = StdRng::seed_from_u64(0x5BE0_CD19_137E_2179);
        let mut g = Generator::new(&mut rng, 6);
        for _ in 0..2000 {
            let (text, row) = g.generate::<Row, _>(&[], &mut ());
            assert_eq!(parse::<Row, _>(text, &mut ()), Ok((row, vec![])), "{text}");
            let (text, cut) = g.generate::<Cut, _>(&[], &mut ());
            assert_eq!(parse::<Cut, _>(text, &mut ()), Ok((cut, vec![])), "{text}");
        }
    }

    /// **strict** for 20000 random `Hard`s, `parse` wants space just at each skip; `all` sees only space past one
    #[test]
    fn strict() {
        const FOUND: (usize, [u8; 32], [u8; 32], usize) = {
            let (hard, held) = (TypeInfo::of::<Hard>().all(), TypeInfo::of::<Held>().all());
            (hard.pairsize, hard.leadbyte, held.leadbyte, TypeInfo::of::<Late>().all().pairsize)
        };
        assert_eq!(FOUND, (1, bits(b" a"), bits(b" "), 0));
        let mut seed = 0x510E_527F_ADE6_82D1_u64;
        for _ in 0..20000 {
            let mut parts: Vec<(bool, &str)> = Vec::new();
            let want = if roll(&mut seed, 2) == 0 {
                parts.extend([(true, "<"), (false, "x"), (false, ">"), (false, "!")]);
                Hard::Firm
            } else {
                let (came, count) = (roll(&mut seed, 2) == 0, roll(&mut seed, 3) as u8 + 1);
                parts.extend(came.then_some((false, "a")));
                parts.extend((0..count).map(|_| (true, "b")));
                parts.extend([(false, "c"), (true, "!")]);
                Hard::Lean(Gap(came, count))
            };
            let (mut text, mut fits) = (String::new(), true);
            for (skip, part) in parts {
                let count = roll(&mut seed, 3) as usize;
                fits &= (count > 0) == skip;
                text.push_str(&"  "[..count]);
                text.push_str(part);
            }
            assert_eq!(parse::<Hard, ()>(&text, &mut ()).ok(), fits.then_some((want, Vec::new())), "{text:?}");
        }
    }

    /// **bits** the byte set of `bytes`, as `VariantInfo::leadbyte`
    /// - `bytes` the bytes
    /// - `@return` the set
    fn bits(bytes: &[u8]) -> [u8; 32] {
        let mut set = [0; 32];
        bytes.iter().for_each(|byte| set[usize::from(byte / 8)] |= 1 << (byte % 8));
        set
    }
}
