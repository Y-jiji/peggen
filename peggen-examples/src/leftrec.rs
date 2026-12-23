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

/// Where the branch-first meaning and one seed per position part: on `aq`, round 2's `X` reads the seed `a` and
/// misses, and `V`'s call `Lend@{B}` grows its own seed while the outer call still holds `X`'s.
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

#[cfg(test)]
mod correct {
    use super::*;
    use rand::rngs::StdRng;
    use rand::{Rng, SeedableRng};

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
            assert_eq!(ping, (!(root && twice)).then(|| tree.clone()), "{text:?}");
            if fits {
                text.push_str(" y");
                let pong = peggen::parse::<Pong, ()>(&text, &mut ()).ok();
                assert_eq!(pong, Some(Pong::Yes(Box::new(tree))), "{text:?}");
            }
        }
    }

    /// 2000 pseudo-random `Access` trees, printed, parse back equal: `a.b*a` reads only if `Access` grows through
    /// `Access@{Field, Name}`.
    #[test]
    fn access() {
        let mut rng = StdRng::seed_from_u64(0xACCE_55ED);
        for _ in 0..2000 {
            let (tree, text) = build(&mut rng, true, 4);
            let found = peggen::parse::<Access, ()>(&text, &mut ()).ok();
            assert_eq!(found, Some(tree), "{text:?}");
        }
    }

    /// For paths of 1 to 12 letters, `parse` reads each nested to the left, through `Step`.
    #[test]
    fn indirect() {
        let letters = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"];
        let mut tree = Path::Leaf(letters[0]);
        for size in 1..=letters.len() {
            let text = letters[..size].join(".");
            assert_eq!(peggen::parse::<Path, ()>(&text, &mut ()).ok(), Some(tree.clone()), "{text:?}");
            if size < letters.len() {
                tree = Path::Dot(Box::new(Step(Box::new(tree))), letters[size]);
            }
        }
    }

    /// `parse` reads `aq` as `V(B(None))` and `aqa` as `X(X(None))`, and rejects `aqq`, as the branch-first meaning
    /// says: on `aq` an inner call grows its own seed while the outer one holds another.
    #[test]
    fn lend() {
        assert_eq!(peggen::parse::<Lend, ()>("aq", &mut ()).ok(), Some(Lend::V(Box::new(Lend::B(None)))));
        assert_eq!(peggen::parse::<Lend, ()>("aqa", &mut ()).ok(), Some(Lend::X(Some(Box::new(Lend::X(None))))));
        assert!(peggen::parse::<Lend, ()>("aqq", &mut ()).is_err());
    }

    /// A pseudo-random `Access` at most `depth` deep and its text; `Times` only if `times`, as the groups allow.
    fn build(rng: &mut StdRng, times: bool, depth: u32) -> (Access, String) {
        match (depth, rng.random_range(0..if times { 3 } else { 2 })) {
            (0, _) | (_, 0) => (Access::Name, String::from("a")),
            (_, 1) => {
                let (inner, text) = build(rng, false, depth - 1);
                (Access::Field(Box::new(inner)), format!("{text}.b"))
            }
            _ => {
                let (left, ltext) = build(rng, true, depth - 1);
                let (right, rtext) = build(rng, false, depth - 1);
                (Access::Times(Box::new(left), Box::new(right)), format!("{ltext}*{rtext}"))
            }
        }
    }
}
