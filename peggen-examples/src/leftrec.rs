use peggen::peggen;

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

    /// `x` as `Hollow` is `Pair(Void, Void)`: the second `Void` comes from a fresh call of the first one's group.
    #[test]
    fn hollow() {
        let found = peggen::parse::<Hollow, ()>("x", &mut ()).ok().map(|(tree, _)| tree);
        assert_eq!(found, Some(Hollow::Pair(Box::new(Hollow::Void), Box::new(Hollow::Void))));
    }
}
