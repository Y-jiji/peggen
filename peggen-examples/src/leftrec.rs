use peggen::peggen;

/// `Back` starts with `Pong`, whose variants start with `Ping`, so `Ping` grows through `Pong`; `Twice` grows it
/// directly.
#[peggen(root, space = r"\s*")]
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
#[peggen(root, space = r"\s*")]
#[derive(Debug, Clone, PartialEq)]
pub enum Pong {
    #[parse(_0 = (Ping ; Box::new) "y")]
    Yes(Box<Ping>),
    #[parse(_0 = (Ping ; Box::new) "w")]
    Wait(Box<Ping>),
    #[parse("b")]
    Leaf,
}

/// `Field` starts with `Access@{Field, Name}`, a group other than the bare `Access`, as the rust grammar's left
/// operands do; `Times` starts with the bare `Access`.
#[peggen(root)]
#[derive(Debug, Clone, PartialEq)]
pub enum Access {
    #[parse(_0 = (Access@{Field, Name} ; Box::new) ".b")]
    Field(Box<Access>),
    #[parse(_0 = (Access ; Box::new) "*" _1 = (Access@{Field, Name} ; Box::new))]
    Times(Box<Access>, Box<Access>),
    #[parse("a")]
    Name,
}

/// `a.b.c`, left-recursive through `Step`: a `Dot` starts with a `Step`, which is a `Path`.
#[peggen(root)]
#[derive(Debug, Clone, PartialEq)]
pub enum Path<'a> {
    #[parse(_0 = (Step ; Box::new) "." _1 = (r"[a-z]"))]
    Dot(Box<Step<'a>>, &'a str),
    #[parse(_0 = (r"[a-z]"))]
    Leaf(&'a str),
}

/// A `Path`, so that `Path` reaches itself through another type.
#[peggen]
#[derive(Debug, Clone, PartialEq)]
#[parse(_0 = (Path ; Box::new))]
pub struct Step<'a>(pub Box<Path<'a>>);

/// An inner call only takes the outer seed: on `aq`, round 2's `X` reads the seed `a` and misses, and `V`'s call
/// `Lend@{B}` misses, as the seed's variant `X` is outside `{B}`.
#[peggen(root)]
#[derive(Debug, Clone, PartialEq)]
pub enum Lend {
    #[parse(_0 = (Lend "q" ; |found| found.map(Box::new))? "a")]
    X(Option<Box<Lend>>),
    #[parse(_0 = (Lend@{B} ; Box::new) "q")]
    V(Box<Lend>),
    #[parse(_0 = (Lend@{B} "q" ; |found| found.map(Box::new))? "a")]
    B(Option<Box<Lend>>),
}

/// A call that misses lets a later variant take the seed: on `aqz`, round 2's `X` and `V` miss, and `W` takes `a`.
#[peggen(root)]
#[derive(Debug, Clone, PartialEq)]
pub enum Take {
    #[parse(_0 = (Take "q" ; |found| found.map(Box::new))? "a")]
    X(Option<Box<Take>>),
    #[parse(_0 = (Take@{B} ; Box::new) "q")]
    V(Box<Take>),
    #[parse(_0 = (Take ; Box::new) "q" "z")]
    W(Box<Take>),
    #[parse("a")]
    B,
}

/// The outer group's order decides each inner seed: on `by!`, round 2's first match is `W`, so `V`'s call
/// `Shadow@{Y, B}` never sees `Y(B)`.
#[peggen(root)]
#[derive(Debug, Clone, PartialEq)]
pub enum Shadow {
    #[parse(_0 = (Shadow@{Y, B} ; Box::new) "!")]
    V(Box<Shadow>),
    #[parse(_0 = (Shadow ; Box::new) "y")]
    W(Box<Shadow>),
    #[parse(_0 = (Shadow@{Y, B} ; Box::new) "y")]
    Y(Box<Shadow>),
    #[parse("b")]
    B,
}

/// Any run of `x`, none included: its count. Only `peggen::parse` may take it.
#[peggen(root, nullable)]
#[parse(_0 = (r"x" ; 0 ; |count: &mut usize, _| *count += 1) *)]
pub struct Hollow(pub usize);

#[cfg(test)]
mod correct {
    use super::*;
    use peggen::Generator;
    use rand::rngs::StdRng;
    use rand::{Rng, SeedableRng};

    /// 2000 pseudo-random words over `x` and `y`, the empty one included: `Hollow` reads each run of `x` as its
    /// length, and rejects any word with a `y`.
    #[test]
    fn hollow() {
        let mut rng = StdRng::seed_from_u64(0x0B0D_1E55);
        for _ in 0..2000 {
            let text: String = (0..rng.random_range(0..6)).map(|_| if rng.random_bool(0.8) { 'x' } else { 'y' }).collect();
            let found = peggen::parse::<Hollow, ()>(&text, &mut ()).ok().map(|(found, _)| found.0);
            let want = text.chars().all(|letter| letter == 'x').then_some(text.len());
            assert_eq!(found, want, "{text:?}");
        }
    }

    /// 2000 pseudo-random chains of `Twice`, `Back(Yes(…))` and `Back(Wait(…))` from `a` or `b x`, printed with
    /// random spaces, parse back equal as `Ping` unless a `Twice` grows `b x`: there `Back` matches `b x` first in the
    /// round, no longer than the seed, so growth ends. With a trailing `y` also as `Pong` when no `Twice` follows
    /// `Back` or `b x`: in `Pong`'s rounds, `Ping` takes `Pong`'s seed, never calls itself, so never grows.
    #[test]
    fn pingpong() {
        let mut rng = StdRng::seed_from_u64(0x5EED_B0B0);
        for _ in 0..2000 {
            let (mut tree, mut text, mut back) = match rng.random_bool(0.5) {
                true => (Ping::Leaf, String::from("a"), false),
                false => (Ping::Back(Box::new(Pong::Leaf)), String::from("b x"), true),
            };
            let (root, mut fits, mut twice) = (back, true, false);
            for _ in 0..rng.random_range(0..8) {
                let space = [" ", "", "\t"][rng.random_range(0..3)];
                let (next, word) = match rng.random_range(0..3) {
                    0 => (Ping::Twice(Box::new(tree)), "z"),
                    1 => (Ping::Back(Box::new(Pong::Yes(Box::new(tree)))), "y x"),
                    _ => (Ping::Back(Box::new(Pong::Wait(Box::new(tree)))), "w x"),
                };
                fits &= !(back && word == "z");
                back |= word != "z";
                twice |= word == "z";
                (tree, text) = (next, format!("{text}{space}{word}"));
            }
            let ping = peggen::parse::<Ping, ()>(&text, &mut ()).ok();
            assert_eq!(ping, (!(root && twice)).then(|| (tree.clone(), vec![])), "{text:?}");
            if fits {
                text.push_str(" y");
                let pong = peggen::parse::<Pong, ()>(&text, &mut ()).ok();
                assert_eq!(pong, Some((Pong::Yes(Box::new(tree)), vec![])), "{text:?}");
            }
        }
    }

    /// **access** generated field and product chains grow through the restricted group on either operand
    #[test]
    fn access() {
        let mut rng = StdRng::seed_from_u64(0xACCE_55ED);
        let mut g = Generator::new(&mut rng, 0);
        for _ in 0..2000 {
            let (text, tree) = g.generate::<Access, _>(&[], &mut ());
            assert_eq!(peggen::parse::<Access, _>(text, &mut ()), Ok((tree, vec![])), "{text:?}");
        }
    }

    /// For paths of 1 to 12 letters, `parse` reads each nested to the left, through `Step`.
    #[test]
    fn indirect() {
        let letters = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"];
        let mut tree = Path::Leaf(letters[0]);
        for size in 1..=letters.len() {
            let text = letters[..size].join(".");
            assert_eq!(peggen::parse::<Path, ()>(&text, &mut ()), Ok((tree.clone(), vec![])), "{text:?}");
            if size < letters.len() {
                tree = Path::Dot(Box::new(Step(Box::new(tree))), letters[size]);
            }
        }
    }

    /// `parse` reads `aqa` as `X(X(None))` and `a` as `X(None)`, and rejects `aq` and `aqq`
    #[test]
    fn lend() {
        assert_eq!(peggen::parse::<Lend, ()>("aqa", &mut ()), Ok((Lend::X(Some(Box::new(Lend::X(None)))), vec![])));
        assert_eq!(peggen::parse::<Lend, ()>("a", &mut ()), Ok((Lend::X(None), vec![])));
        assert!(peggen::parse::<Lend, ()>("aq", &mut ()).is_err());
        assert!(peggen::parse::<Lend, ()>("aqq", &mut ()).is_err());
    }

    /// `parse` reads `aqz` as `W(X(None))`
    #[test]
    fn take() {
        assert_eq!(peggen::parse::<Take, ()>("aqz", &mut ()), Ok((Take::W(Box::new(Take::X(None))), vec![])));
    }

    /// `parse` reads `b!` as `V(B)` and `byy` as `W(W(B))`, and rejects `by!`
    #[test]
    fn shadow() {
        let twice = Shadow::W(Box::new(Shadow::W(Box::new(Shadow::B))));
        assert_eq!(peggen::parse::<Shadow, ()>("b!", &mut ()), Ok((Shadow::V(Box::new(Shadow::B)), vec![])));
        assert_eq!(peggen::parse::<Shadow, ()>("byy", &mut ()), Ok((twice, vec![])));
        assert!(peggen::parse::<Shadow, ()>("by!", &mut ()).is_err());
    }
}
