use peggen::peggen;

/// `Plus` starts with `Fenced@{Plus, Wrap}`, which reaches the `%` inside `Wrap`.
#[peggen]
#[derive(Debug, Clone, PartialEq)]
pub enum Fenced {
    #[parse(_0 = (Fenced@{Plus, Wrap} ; Box::new) "+" _1 = (Fenced@{Wrap} ; Box::new))]
    Plus(Box<Fenced>, Box<Fenced>),
    #[parse("(" % _0 = (Fenced@{Name} ; Box::new) ")")]
    Wrap(Box<Fenced>),
    #[parse(_0 = (r"[a-z]+" ; |x: &str| x.to_string()))]
    Name(String),
}

/// `Tree` calls `Fenced@{Plus, Name}`; `Bare` matches `(a` if `Tree` mismatches.
#[peggen]
#[derive(Debug, Clone, PartialEq)]
pub enum Outer {
    #[parse(_0 = (Fenced@{Plus, Name}))]
    Tree(Fenced),
    #[parse(_0 = ("(" r"[a-z]+" ; |x: &str| x.to_string()))]
    Bare(String),
}

/// `Pair` starts with `Hollow@{Pair, Void}`, which matches empty input through `Void`, and calls it again.
#[peggen]
#[derive(Debug, Clone, PartialEq)]
pub enum Hollow {
    #[parse(_0 = (Hollow@{Pair, Void} ; Box::new) _1 = (Hollow@{Pair, Void} ; Box::new) "x")]
    Pair(Box<Hollow>, Box<Hollow>),
    #[parse("")]
    Void,
    #[parse("y")]
    Word,
}

#[cfg(test)]
mod correct {
    use super::*;

    /// `(a` as `Outer` fails: `Tree` reaches `Wrap` through `Plus`, and `Wrap` fails after `%`, so `Bare` never runs.
    #[test]
    fn fatal() {
        assert!(peggen::parse::<Outer, ()>("(a", &mut ()).is_err());
    }

    /// `x` as `Hollow` is `Pair(Void, Void)`: the second `Void` comes from a fresh call of the first one's group.
    #[test]
    fn hollow() {
        let found = peggen::parse::<Hollow, ()>("x", &mut ()).ok().map(|(tree, _)| tree);
        assert_eq!(found, Some(Hollow::Pair(Box::new(Hollow::Void), Box::new(Hollow::Void))));
    }
}
