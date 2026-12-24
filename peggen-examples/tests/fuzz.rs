#[cfg(test)]
mod correct {
    use peggen::{Generator, parse, peggen};
    use rand::{SeedableRng, rngs::StdRng};

    /// **Token** two later variants shadowed by the first, with a handler between their indices
    #[peggen(root)]
    #[derive(Debug, PartialEq)]
    enum Token {
        #[parse("=")]
        Equal,
        #[error("invalid" : "!")]
        Error,
        #[parse("==")]
        Twice,
        #[parse("=")]
        Alias,
    }

    /// **shadow** a generated derivation survives both a prefix match and a full match by a prior variant
    #[test]
    fn shadow() {
        let mut rng = StdRng::seed_from_u64(32);
        let mut g = Generator::new(&mut rng, 10);
        let (text, value) = g.generate::<Token, _>(&["Twice"], &mut ());
        assert_eq!((text, value), ("==", Token::Twice));
        assert_eq!(parse::<Token, _>(text, &mut ()).unwrap_err()[0].span, "=");
        let (text, value) = g.generate::<Token, _>(&["Alias"], &mut ());
        assert_eq!((text, value), ("=", Token::Alias));
        assert_eq!(parse::<Token, _>(text, &mut ()), Ok((Token::Equal, vec![])));
    }

    /// **handler** an error handler cannot be requested even alongside an ordinary variant
    #[test]
    #[should_panic(expected = "unknown variant")]
    fn handler() {
        let mut rng = StdRng::seed_from_u64(7);
        Generator::new(&mut rng, 2).generate::<Token, _>(&["Equal", "Error"], &mut ());
    }

    /// **Retry** a cycle with no exit and a regex requiring a following word character
    #[peggen(root)]
    #[derive(Debug, PartialEq)]
    enum Retry<'a> {
        #[parse("[" _0 = (r"z") Retry@{Cycle} "]")]
        Cycle(&'a str),
        #[parse(_0 = (r"(?-u:(?:a|b{40})\B)") "c")]
        Valid(&'a str),
    }

    /// **retry** discard all records and text of a failed path and reach either length of the other path
    #[test]
    fn retry() {
        let mut rng = StdRng::seed_from_u64(41);
        let mut g = Generator::new(&mut rng, 2);
        let mut lengths = std::collections::BTreeSet::new();
        for _ in 0..32 {
            let (text, value) = g.generate::<Retry, _>(&[], &mut ());
            let word = text.strip_suffix('c').unwrap();
            lengths.insert(word.len());
            assert_eq!(value, Retry::Valid(word));
            assert_eq!(parse::<Retry, _>(text, &mut ()), Ok((value, vec![])));
        }
        assert_eq!(lengths, [1, 40].into());
    }

    /// **Table** nested repetitions with regex separators, borrowed text and a commit
    #[peggen(root, space = r"[ \t]*")]
    #[derive(Debug, PartialEq)]
    #[parse("[" % _0 = (Row ; Vec::new() ; |rows, row| rows.push(row)) r";" + "]")]
    struct Table<'a>(Vec<Row<'a>>);

    /// **Row** a child containing multibyte captures
    #[peggen]
    #[derive(Debug, PartialEq)]
    #[parse(_0 = (r"[α-ω一二三🙂]{1,4}" ; Vec::new() ; |cells, word| cells.push(word)) r"," +)]
    struct Row<'a>(Vec<&'a str>);

    /// **borrow** compare every generated cell with its exact slice in the input, in source order
    #[test]
    fn borrow() {
        let mut rng = StdRng::seed_from_u64(17);
        let mut g = Generator::new(&mut rng, 5);
        for _ in 0..128 {
            let (text, table) = g.generate::<Table, _>(&[], &mut ());
            let body = text.trim().strip_prefix('[').unwrap().strip_suffix(']').unwrap();
            assert_eq!(body.split(';').count(), table.0.len());
            for (line, row) in body.split(';').zip(&table.0) {
                assert_eq!(line.split(',').count(), row.0.len());
                assert!((1..=5).contains(&row.0.len()));
                for (word, &cell) in line.trim().split(',').zip(&row.0) {
                    assert!(std::ptr::eq(word, cell));
                }
            }
            assert_eq!(parse::<Table, _>(text, &mut ()), Ok((table, vec![])));
        }
    }

    /// **limit** each cell fits two bytes, even in tables larger than the limit
    #[test]
    fn limit() {
        let mut rng = StdRng::seed_from_u64(12);
        let mut g = Generator::new(&mut rng, 3).maxregex(2);
        for _ in 0..32 {
            let (text, table) = g.generate::<Table, _>(&[], &mut ());
            assert!(table.0.iter().flat_map(|row| &row.0).all(|cell| cell.len() == 2));
            assert_eq!(parse::<Table, _>(text, &mut ()), Ok((table, vec![])));
        }
    }

    /// **Expr** grows on the left and admits only a leaf on the right, with a mandatory gap after the operator
    #[peggen(root, space = r" +", trim = neither, extra = usize)]
    #[derive(Debug, PartialEq)]
    enum Expr {
        #[parse(Expr _ "+" Expr@{Leaf} |left, _, right, _| (Box::new(left), Box::new(right)))]
        Pair(Box<Expr>, Box<Expr>),
        #[parse("x" |_, count: &mut usize| { *count += 1; *count })]
        Leaf(usize),
    }

    /// **recursive** the supplied context counts leaves once, and a filtered call cannot expand into a pair
    #[test]
    fn recursive() {
        let mut rng = StdRng::seed_from_u64(31);
        let mut g = Generator::new(&mut rng, 2);
        for _ in 0..128 {
            let mut count = 0;
            let (text, value) = g.generate::<Expr, _>(&["Pair"], &mut count);
            assert_eq!(count, text.matches('x').count());
            assert!(count >= 2 && text.starts_with("x+ ") && !text.contains(" +"));
            assert_eq!(parse::<Expr, _>(text, &mut 0), Ok((value, vec![])));
        }
    }

    /// **Tree** a recursive rule with three unfiltered child calls
    #[peggen(root)]
    #[derive(Debug, PartialEq)]
    enum Tree {
        #[parse("(" Tree Tree Tree ")" |_, a, b, c, _| Box::new([a, b, c]))]
        Fork(Box<[Tree; 3]>),
        #[parse("x")]
        Leaf,
    }

    /// **branch** branching recursion reaches leaves even when each fork can start three more forks
    #[test]
    fn branch() {
        let mut rng = StdRng::seed_from_u64(18);
        let mut g = Generator::new(&mut rng, 0);
        for _ in 0..64 {
            let (text, value) = g.generate::<Tree, _>(&["Fork"], &mut ());
            assert_eq!(text.matches('x').count(), 2 * text.matches('(').count() + 1);
            assert_eq!(parse::<Tree, _>(text, &mut ()), Ok((value, vec![])));
        }
    }

    /// **Run** a type that can be generated without a root parser
    #[peggen]
    #[parse(_0 = (r"x" ; 0 ; |n: &mut usize, _| *n += 1) * _1 = (r"[!?]" ; |s| s)? ".")]
    struct Run<'a>(usize, Option<&'a str>);

    /// **bounds** both ends of the runtime range occur, and the option remains independent of the limit
    #[test]
    fn bounds() {
        let mut rng = StdRng::seed_from_u64(21);
        for limit in 0..=5 {
            let mut g = Generator::new(&mut rng, limit);
            let mut seen = [[false; 2]; 6];
            for _ in 0..256 {
                let (text, Run(count, suffix)) = g.generate::<Run, _>(&[], &mut ());
                assert!(count <= limit);
                seen[count][suffix.is_some() as usize] = true;
                assert_eq!(text, format!("{}{}.", "x".repeat(count), suffix.unwrap_or("")));
            }
            assert!(seen[..=limit].iter().all(|pair| *pair == [true, true]));
        }
    }
}
