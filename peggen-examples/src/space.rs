use peggen::peggen;

/// `Join` glues `x` right after its call; the space before `x` belongs to the seed, whose tail skip ate it.
#[peggen(root, space = r" *")]
#[derive(Debug, Clone, PartialEq)]
pub enum Glue {
    #[parse(_0 = (Glue ; Box::new) _ "x")]
    Join(Box<Glue>),
    #[parse("a")]
    Leaf,
}

/// A space that must eat, trimmed at the end only: the seed's tail skip eats it, and `_` leaves none to skip after.
#[peggen(root, space = r" +", trim = end)]
#[derive(Debug, Clone, PartialEq)]
pub enum Must {
    #[parse(_0 = (Must ; Box::new) _ "x")]
    Join(Box<Must>),
    #[parse("a")]
    Leaf,
}

/// A `Must`, then `x!`: a round of `Must` whose tail skip misses before `!` ends its growth.
#[peggen(root)]
#[derive(Debug, Clone, PartialEq)]
#[parse(_0 = (Must ; Box::new) "x!")]
pub struct Shut(pub Box<Must>);

/// Trimmed at the start only: no tail skip follows the seed, so the glued `" x"` starts right at the seed's end.
#[peggen(root, space = r" *", trim = start)]
#[derive(Debug, Clone, PartialEq)]
pub enum Lean {
    #[parse(_0 = (Lean ; Box::new) _ " x")]
    Join(Box<Lean>),
    #[parse("a")]
    Leaf,
}

/// A space that eats at most one: past the head skip, the call `Odd@{Leaf}` can skip again and start further on.
#[peggen(root, space = r" ?")]
#[derive(Debug, Clone, PartialEq)]
pub enum Odd {
    #[parse(_0 = (Odd@{Leaf} ; Box::new) "!")]
    Pair(Box<Odd>),
    #[parse("a")]
    Leaf,
}

/// `Mark` can end right after its call; a seed holds its tail skip, so the space after it grows nothing.
#[peggen(root, space = r" *")]
#[derive(Debug, Clone, PartialEq)]
pub enum Tip<'a> {
    #[parse(_0 = (Tip ; Box::new) _1 = (r"!" ; |found| found)?)]
    Mark(Box<Tip<'a>>, Option<&'a str>),
    #[parse("a")]
    Leaf,
}

#[cfg(test)]
mod correct {
    use super::*;
    use rand::rngs::StdRng;
    use rand::{Rng, SeedableRng};

    /// `parse` reads `a`, then `x` `n` times with 0 to 2 random spaces before each and around, as `Join` `n` times
    #[test]
    fn glue() {
        let mut rng = StdRng::seed_from_u64(0x6C75_6500);
        let gap = |rng: &mut StdRng| " ".repeat(rng.random_range(0..3));
        for _ in 0..500 {
            let (mut tree, mut text) = (Glue::Leaf, format!("{}a", gap(&mut rng)));
            for _ in 0..rng.random_range(0..6) {
                (tree, text) = (Glue::Join(Box::new(tree)), format!("{text}{}x", gap(&mut rng)));
            }
            text.push_str(&gap(&mut rng));
            assert_eq!(peggen::parse::<Glue, ()>(&text, &mut ()), Ok((tree, vec![])), "{text:?}");
        }
    }

    /// `parse` reads `a`, then `x` `n` times with 1 to 2 random spaces before each and at the end, as `Join` `n` times
    #[test]
    fn must() {
        let mut rng = StdRng::seed_from_u64(0x6D75_7374);
        let gap = |rng: &mut StdRng| " ".repeat(rng.random_range(1..3));
        for _ in 0..500 {
            let (mut tree, mut text) = (Must::Leaf, String::from("a"));
            for _ in 0..rng.random_range(0..6) {
                (tree, text) = (Must::Join(Box::new(tree)), format!("{text}{}x", gap(&mut rng)));
            }
            text.push_str(&gap(&mut rng));
            assert_eq!(peggen::parse::<Must, ()>(&text, &mut ()), Ok((tree, vec![])), "{text:?}");
        }
    }

    /// `parse` reads `a x!` as `Shut(Leaf)` and `a x x!` as `Shut(Join(Leaf))`
    #[test]
    fn shut() {
        let join = Must::Join(Box::new(Must::Leaf));
        assert_eq!(peggen::parse::<Shut, ()>("a x!", &mut ()), Ok((Shut(Box::new(Must::Leaf)), vec![])));
        assert_eq!(peggen::parse::<Shut, ()>("a x x!", &mut ()), Ok((Shut(Box::new(join)), vec![])));
    }

    /// `parse` reads 0 to 2 random spaces, `a`, then ` x` `n` times, as `Join` `n` times
    #[test]
    fn lean() {
        let mut rng = StdRng::seed_from_u64(0x6C65_616E);
        for _ in 0..500 {
            let (mut tree, mut text) = (Lean::Leaf, format!("{}a", " ".repeat(rng.random_range(0..3))));
            for _ in 0..rng.random_range(0..6) {
                (tree, text) = (Lean::Join(Box::new(tree)), format!("{text} x"));
            }
            assert_eq!(peggen::parse::<Lean, ()>(&text, &mut ()), Ok((tree, vec![])), "{text:?}");
        }
    }

    /// `parse` reads `a!`, ` a!`, `a !` and `  a!` as `Pair(Leaf)`, and rejects `   a!`
    #[test]
    fn odd() {
        for text in ["a!", " a!", "a !", "  a!"] {
            let tree = Odd::Pair(Box::new(Odd::Leaf));
            assert_eq!(peggen::parse::<Odd, ()>(text, &mut ()), Ok((tree, vec![])), "{text:?}");
        }
        assert!(peggen::parse::<Odd, ()>("   a!", &mut ()).is_err());
    }

    /// `parse` reads `a` and `a ` as `Leaf`, `a !` as `Mark(Leaf, Some("!"))`, and `a ! !` as two `Mark`s
    #[test]
    fn tip() {
        let mark = |inner, bang| Tip::Mark(Box::new(inner), bang);
        assert_eq!(peggen::parse::<Tip, ()>("a", &mut ()), Ok((Tip::Leaf, vec![])));
        assert_eq!(peggen::parse::<Tip, ()>("a ", &mut ()), Ok((Tip::Leaf, vec![])));
        assert_eq!(peggen::parse::<Tip, ()>("a !", &mut ()), Ok((mark(Tip::Leaf, Some("!")), vec![])));
        let twice = mark(mark(Tip::Leaf, Some("!")), Some("!"));
        assert_eq!(peggen::parse::<Tip, ()>("a ! !", &mut ()), Ok((twice, vec![])));
    }
}
