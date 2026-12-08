use peggen::peggen;

/// A `z` inside brackets, each closed by `x` (`One`) or `y` (`Two`). Both start with `(` and call different types,
/// so without stored decisions each level parses the next one twice: 2^depth.
#[peggen]
#[derive(Debug, Clone, PartialEq)]
pub enum Nest {
    #[parse(_0 = (Round ; |Round(nest)| nest) "x")]
    One(Box<Nest>),
    #[parse(_0 = (Square ; |Square(nest)| nest) "y")]
    Two(Box<Nest>),
    #[parse("z")]
    Leaf,
}

/// `(` `Nest` `)`, called by `One`.
#[peggen]
#[parse("(" _0 = (Nest ; Box::new) ")")]
struct Round(Box<Nest>);

/// `(` `Nest` `)`, called by `Two`.
#[peggen]
#[parse("(" _0 = (Nest ; Box::new) ")")]
struct Square(Box<Nest>);

/// Letters, then `!`. Each `One` waits for a `?` after the rest; when it fails, `Two` reads the rest as one list,
/// which runs again from every place, as repetitions keep no decisions: quadratic.
#[peggen]
#[derive(Debug, Clone, PartialEq)]
pub enum Words {
    #[parse(_0 = (r"[a-z]" ; |x: &str| x.to_string()) _1 = (Words ; Box::new) "?")]
    One(String, Box<Words>),
    #[parse(_0 = (r"[a-z]" ; Vec::new() ; |list, x: &str| list.push(x.to_string())) * "!")]
    Two(Vec<String>),
}

#[cfg(test)]
mod correct {
    use super::*;
    use peggen::Hotness;

    /// A xorshift step, so the tests need no crate for randomness.
    fn random(seed: &mut u64) -> u64 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        *seed
    }

    /// A random nesting 40 deep, closed by `y` 3 times in 4, and its text.
    fn nested(seed: &mut u64) -> (Nest, String) {
        let (mut tree, mut text) = (Nest::Leaf, String::from("z"));
        for _ in 0..40 {
            (tree, text) = match random(seed) % 4 {
                0 => (Nest::One(Box::new(tree)), format!("({text})x")),
                _ => (Nest::Two(Box::new(tree)), format!("({text})y")),
            };
        }
        (tree, text)
    }

    /// A random run of 30 to 120 letters, and its text with `!` after it.
    fn letters(seed: &mut u64) -> (Vec<String>, String) {
        let size = 30 + (random(seed) % 91) as usize;
        let list: Vec<String> = (0..size).map(|_| char::from(b'a' + (random(seed) % 26) as u8).to_string()).collect();
        let text = list.concat() + "!";
        (list, text)
    }

    /// Random nestings 40 deep, each level closed by `x` or `y`, mostly `y`, which makes the second route run,
    /// parse back to the nesting that printed them.
    #[test]
    fn nest() {
        let mut seed = 0x9E37_79B9_7F4A_7C15;
        for _ in 0..20 {
            let (tree, text) = nested(&mut seed);
            let found = peggen::parse::<Nest, ()>(&text, &mut ()).ok().map(|(tree, _)| tree);
            assert_eq!(found, Some(tree), "{text}");
        }
    }

    /// Random runs of 30 to 120 letters, then `!`, parse as `Two` with every letter.
    #[test]
    fn words() {
        let mut seed = 0x2545_F491_4F6C_DD1D;
        for _ in 0..50 {
            let (list, text) = letters(&mut seed);
            let found = peggen::parse::<Words, ()>(&text, &mut ()).ok().map(|(words, _)| words);
            assert_eq!(found, Some(Words::Two(list)), "{text}");
        }
    }

    /// Under random `Hotness` of 0 to 3 hits and 0 to 40 forks, random nestings and letter runs parse back as
    /// printed; 0 hits and 0 forks keep every decision, so most of the tree comes from holes.
    #[test]
    fn hotness() {
        let mut seed = 0xD1B5_4A32_D192_ED03;
        for _ in 0..40 {
            let hot = Hotness::new((random(&mut seed) % 4) as u8, (random(&mut seed) % 41) as usize);
            let (tree, text) = nested(&mut seed);
            let found = peggen::parsewith::<Nest, ()>(&text, &mut (), hot).ok().map(|(tree, _)| tree);
            assert_eq!(found, Some(tree), "{hot:?} {text}");
            let (list, text) = letters(&mut seed);
            let found = peggen::parsewith::<Words, ()>(&text, &mut (), hot).ok().map(|(words, _)| words);
            assert_eq!(found, Some(Words::Two(list)), "{hot:?} {text}");
        }
    }
}
