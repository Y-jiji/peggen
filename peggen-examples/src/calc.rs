use peggen::{ErrorMsg, peggen};

/// The README calculator: `+` and `-` bind looser than `*` and `/`; all four associate to the left.
#[peggen(root, space = r"\s*")]
#[derive(Debug, Clone, PartialEq)]
pub enum CalcEx {
    #[parse(
        _0 = (CalcEx@{Add, Sub, Mul, Div, Paren, Num} ; Box::new) "+" %
        _1 = (CalcEx@{Mul, Div, Paren, Num} ; Box::new)
    )]
    Add(Box<CalcEx>, Box<CalcEx>),
    #[parse(
        _0 = (CalcEx@{Add, Sub, Mul, Div, Paren, Num} ; Box::new) "-" %
        _1 = (CalcEx@{Mul, Div, Paren, Num} ; Box::new)
    )]
    Sub(Box<CalcEx>, Box<CalcEx>),
    #[parse(
        _0 = (CalcEx@{Mul, Div, Paren, Num} ; Box::new) "*" %
        _1 = (CalcEx@{Paren, Num} ; Box::new)
    )]
    Mul(Box<CalcEx>, Box<CalcEx>),
    #[parse(
        _0 = (CalcEx@{Mul, Div, Paren, Num} ; Box::new) "/" %
        _1 = (CalcEx@{Paren, Num} ; Box::new)
    )]
    Div(Box<CalcEx>, Box<CalcEx>),
    #[parse("(" % _0 = (CalcEx ; Box::new) ")")]
    Paren(Box<CalcEx>),
    #[error("unclosed parenthesis" : r"\([^)]*")]
    Unclosed,
    #[parse(_0 = (r"[0-9]+" ; |x: &str| x.parse::<usize>().unwrap()))]
    Num(usize),
}

/// **parse** accepts a complete match with no diagnostics
/// - `input` the text
/// - `@return` the value on a clean match, or all diagnostics
pub fn parse(input: &str) -> Result<CalcEx, Vec<ErrorMsg<'_>>> {
    match peggen::parse::<CalcEx, ()>(input, &mut ()) {
        Ok((tree, messages)) if messages.is_empty() => Ok(tree),
        Ok((_, messages)) | Err(messages) => Err(messages),
    }
}

#[cfg(test)]
mod correct {
    use super::*;
    use peggen::Generator;
    use rand::{SeedableRng, rngs::StdRng};

    /// `1+2*3`, `1*2+3`, `1-2-3`, `1+2-3`, `(1+2)*3` and ` 1 * ( 2 + 3 ) / 4 ` give the precedence and left-associative
    /// trees; `1+`, `*1`, `1 2`, `(1` and `` fail.
    #[test]
    fn precedence() {
        use CalcEx::*;
        let num = |value| Box::new(Num(value));
        let cases = [
            ("1+2*3", Add(num(1), Box::new(Mul(num(2), num(3))))),
            ("1*2+3", Add(Box::new(Mul(num(1), num(2))), num(3))),
            ("1-2-3", Sub(Box::new(Sub(num(1), num(2))), num(3))),
            ("1+2-3", Sub(Box::new(Add(num(1), num(2))), num(3))),
            ("(1+2)*3", Mul(Box::new(Paren(Box::new(Add(num(1), num(2))))), num(3))),
            (" 1 * ( 2 + 3 ) / 4 ", Div(Box::new(Mul(num(1), Box::new(Paren(Box::new(Add(num(2), num(3))))))), num(4))),
        ];
        for (input, tree) in cases {
            assert_eq!(parse(input).ok(), Some(tree), "{input:?}");
        }
        for input in ["1+", "*1", "1 2", "(1", ""] {
            assert!(parse(input).is_err(), "{input:?}");
        }
    }

    /// **recovery** checks the recovered tree and diagnostic positions for `1*(2`
    #[test]
    fn recovery() {
        let input = "1*(2";
        let (tree, messages) = peggen::parse::<CalcEx, ()>(input, &mut ()).expect("recovers");
        assert_eq!(tree, CalcEx::Mul(Box::new(CalcEx::Num(1)), Box::new(CalcEx::Unclosed)));
        let found: Vec<_> = messages.iter().map(|message| (message.locate(input), message.text)).collect();
        assert_eq!(found, [((1, 3), "unclosed parenthesis")]);
    }

    /// **roundtrip** generated expressions parse back to their chosen trees, with numbers small enough for usize
    #[test]
    fn roundtrip() {
        let mut rng = StdRng::seed_from_u64(0x5EED_CA1C);
        let mut g = Generator::new(&mut rng, 0).maxregex(4);
        for _ in 0..2000 {
            let (text, tree) = g.generate::<CalcEx, _>(&[], &mut ());
            assert_eq!(parse(text), Ok(tree), "{text:?}");
        }
    }
}
