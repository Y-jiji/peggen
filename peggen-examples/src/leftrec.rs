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

/// `Back` starts with `Pong`, whose variants start with `Ping`, so `Ping` grows through `Pong`; `Twice` grows it
/// directly.
#[peggen(space = r"\s*", trim = true)]
#[derive(Debug, Clone, PartialEq)]
pub enum Ping {
    #[parse(_0 = (Pong ; Box::new) "x")]
    Back(Box<Pong>),
    #[parse(_0 = (Ping ; Box::new) "z")]
    Twice(Box<Ping>),
    #[parse("a")]
    Leaf,
}

/// `Ping`'s partner: `Yes` and `Wait` start with `Ping`.
#[peggen(space = r"\s*", trim = true)]
#[derive(Debug, Clone, PartialEq)]
pub enum Pong {
    #[parse(_0 = (Ping ; Box::new) "y")]
    Yes(Box<Ping>),
    #[parse(_0 = (Ping ; Box::new) "w")]
    Wait(Box<Ping>),
    #[parse("b")]
    Leaf,
}

#[cfg(test)]
mod correct {
    use super::*;
    use rand::rngs::StdRng;
    use rand::{Rng, SeedableRng};

    /// `x` as `Hollow` is `Pair(Void, Void)`: the second `Void` comes from a fresh call of the first one's group.
    #[test]
    fn hollow() {
        let found = peggen::parse::<Hollow, ()>("x", &mut ()).ok().map(|(tree, _)| tree);
        assert_eq!(found, Some(Hollow::Pair(Box::new(Hollow::Void), Box::new(Hollow::Void))));
    }

    /// 2000 pseudo-random chains of `Twice`, `Back(Yes(…))` and `Back(Wait(…))` from `a` or `b x`, printed with
    /// random spaces, parse back equal as `Ping`; with a trailing `y` also as `Pong` when no `Twice` follows `Back`
    /// or `b x`: in `Pong`'s rounds, `Ping` takes `Pong`'s seed, never calls itself, so never grows.
    #[test]
    fn pingpong() {
        let mut rng = StdRng::seed_from_u64(0x5EED_B0B0);
        for _ in 0..2000 {
            let (mut tree, mut text, mut back) = match rng.random_bool(0.5) {
                true => (Ping::Leaf, String::from("a"), false),
                false => (Ping::Back(Box::new(Pong::Leaf)), String::from("b x"), true),
            };
            let mut fits = true;
            for _ in 0..rng.random_range(0..8) {
                let space = [" ", "", "\t"][rng.random_range(0..3)];
                let (next, word) = match rng.random_range(0..3) {
                    0 => (Ping::Twice(Box::new(tree)), "z"),
                    1 => (Ping::Back(Box::new(Pong::Yes(Box::new(tree)))), "y x"),
                    _ => (Ping::Back(Box::new(Pong::Wait(Box::new(tree)))), "w x"),
                };
                fits &= !(back && word == "z");
                back |= word != "z";
                (tree, text) = (next, format!("{text}{space}{word}"));
            }
            let ping = peggen::parse::<Ping, ()>(&text, &mut ()).ok().map(|(found, _)| found);
            assert_eq!(ping, Some(tree.clone()), "{text:?}");
            if fits {
                text.push_str(" y");
                let pong = peggen::parse::<Pong, ()>(&text, &mut ()).ok().map(|(found, _)| found);
                assert_eq!(pong, Some(Pong::Yes(Box::new(tree))), "{text:?}");
            }
        }
    }
}
