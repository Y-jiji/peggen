#[cfg(test)]
mod correct {
    use peggen::{ErrorMsg, parse, peggen};

    /// **commit** a commit is local to its sequence and survives optional and repeated calls
    #[test]
    fn commit() {
        #[peggen(root, space = r" *")]
        #[derive(Debug, PartialEq)]
        enum Rule {
            #[parse("a" % _ "b")]
            Glue,
            #[parse(("x" % "y") "z")]
            Nest,
            #[parse(("p" % "q" ; |_| ())? "px")]
            Opts,
            #[parse(("r" % "s" ; 0 ; |n| *n += 1) * "rx")]
            Star,
            #[parse(("n" ; 0 ; |n| *n += 1) ("," % ":") +)]
            List,
            #[parse(r".+")]
            Rest,
        }
        for (input, suffix) in [("a b", " b"), ("x a", "a"), ("px", "x"), ("rsrx", "x"), ("n,!", "!")] {
            let errors = parse::<Rule, ()>(input, &mut ()).unwrap_err();
            assert_eq!(errors.len(), 1, "{input}");
            assert_eq!(errors[0].span, suffix, "{input}");
        }
        for (input, tree) in [("ab", Rule::Glue), ("x y z", Rule::Nest), ("xy!", Rule::Rest), ("n,:n", Rule::List)] {
            assert_eq!(parse::<Rule, ()>(input, &mut ()), Ok((tree, vec![])));
        }
    }

    /// **handlers** handler order, captured text, diagnostic positions and rollback across alternatives
    #[test]
    fn handlers() {
        #[peggen]
        #[parse("[" % "]")]
        struct Pair;
        #[peggen]
        #[derive(Debug, PartialEq)]
        enum Atom<'a> {
            #[parse(Pair)]
            Good,
            #[error("tilde" : "[~]")]
            Mark,
            #[error("nested" : Pair "!")]
            Next,
            #[error("bad atom" : "[" _0 = (r"[a-z~]+" ; |s| s) "]")]
            Junk(&'a str),
            #[parse("x")]
            Word,
        }

        #[peggen(root)]
        #[derive(Debug, PartialEq)]
        enum Line<'a> {
            #[parse("α\nβ" % _0 = (Atom ; Vec::new() ; |list, atom| list.push(atom)) + ";")]
            Many(Vec<Atom<'a>>),
            #[parse(Atom "z")]
            Head,
            #[parse("[x]")]
            Text,
            #[parse("{" Atom % "}")]
            Wrap,
            #[error("bad line" : r"\{[^}]*\}")]
            Lost,
        }

        let input = "α\nβ[x][~]x;";
        let (tree, errors) = parse::<Line, ()>(input, &mut ()).unwrap();
        assert_eq!(tree, Line::Many(vec![Atom::Junk("x"), Atom::Mark, Atom::Word]));
        let atom = ErrorMsg { span: "[x]", text: "bad atom" };
        assert_eq!(errors, [atom, ErrorMsg { span: "[~]", text: "tilde" }]);
        assert_eq!(errors[0].locate(input), (2, 2));
        assert_eq!(errors[1].locate(input), (2, 5));
        assert_eq!(parse::<Line, ()>("[x]", &mut ()), Ok((Line::Text, vec![])));
        let line = ErrorMsg { span: "{[x]!}", text: "bad line" };
        assert_eq!(parse::<Line, ()>("{[x]!}", &mut ()), Ok((Line::Lost, vec![line])));
        for (input, suffix) in [("α\nβ[x][!", "!"), ("α\nβ[x]", ""), ("α\nβ[x];?", "?")] {
            let errors = parse::<Line, ()>(input, &mut ()).unwrap_err();
            assert_eq!(errors, [atom, ErrorMsg { span: suffix, text: "parsing stops here" }]);
        }
    }

    /// **growth** handlers see the active seed and the next round sees the ordinary variant's identity
    #[test]
    fn growth() {
        #[peggen(root)]
        #[derive(Debug, PartialEq)]
        enum Sum {
            #[parse(_0 = (Sum@{Add, Num} ; Box::new) "+" % r"[0-9]")]
            Add(Box<Sum>),
            #[error("missing digit" : _0 = (Sum@{Add, Num} ; Box::new) "+?")]
            Bad(Box<Sum>),
            #[parse(r"[0-9]")]
            Num,
            #[parse("x")]
            Var,
        }
        let recovered = Sum::Bad(Box::new(Sum::Num));
        let note = ErrorMsg { span: "1+?", text: "missing digit" };
        assert_eq!(parse::<Sum, ()>("1+?+2", &mut ()), Ok((Sum::Add(Box::new(recovered)), vec![note])));
        let errors = parse::<Sum, ()>("1+?+!", &mut ()).unwrap_err();
        assert_eq!(errors, [note, ErrorMsg { span: "!", text: "parsing stops here" }]);

        #[peggen(root)]
        #[derive(Debug)]
        enum Gate {
            #[parse(Gate % "!")]
            More,
            #[parse("n")]
            Seed,
        }
        let input = "n!";
        let errors = parse::<Gate, ()>(input, &mut ()).unwrap_err();
        assert_eq!(errors[0].locate(input), (1, 3));
    }
}
