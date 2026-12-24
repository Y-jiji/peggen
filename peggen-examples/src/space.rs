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
    use peggen::Generator;
    use rand::{SeedableRng, rngs::StdRng};

    /// **glue** the seed consumes the optional space before each glued suffix
    #[test]
    fn glue() {
        let mut rng = StdRng::seed_from_u64(0x6C75_6500);
        let mut g = Generator::new(&mut rng, 0);
        for _ in 0..500 {
            let (text, tree) = g.generate::<Glue, _>(&[], &mut ());
            assert_eq!(peggen::parse::<Glue, _>(text, &mut ()), Ok((tree, vec![])), "{text:?}");
        }
    }

    /// **must** the seed consumes a mandatory gap before each glued suffix
    #[test]
    fn must() {
        let mut rng = StdRng::seed_from_u64(0x6D75_7374);
        let mut g = Generator::new(&mut rng, 0);
        for _ in 0..500 {
            let (text, tree) = g.generate::<Must, _>(&[], &mut ());
            assert_eq!(peggen::parse::<Must, _>(text, &mut ()), Ok((tree, vec![])), "{text:?}");
        }
    }

    /// `parse` reads `a x!` as `Shut(Leaf)` and `a x x!` as `Shut(Join(Leaf))`
    #[test]
    fn shut() {
        let join = Must::Join(Box::new(Must::Leaf));
        assert_eq!(peggen::parse::<Shut, ()>("a x!", &mut ()), Ok((Shut(Box::new(Must::Leaf)), vec![])));
        assert_eq!(peggen::parse::<Shut, ()>("a x x!", &mut ()), Ok((Shut(Box::new(join)), vec![])));
    }

    /// **lean** a leading skip leaves each suffix to consume its own space
    #[test]
    fn lean() {
        let mut rng = StdRng::seed_from_u64(0x6C65_616E);
        let mut g = Generator::new(&mut rng, 0);
        for _ in 0..500 {
            let (text, tree) = g.generate::<Lean, _>(&[], &mut ());
            assert_eq!(peggen::parse::<Lean, _>(text, &mut ()), Ok((tree, vec![])), "{text:?}");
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
