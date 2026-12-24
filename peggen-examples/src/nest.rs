use peggen::peggen;

/// **Nest** a `z` wrapped in parentheses, each followed by `x` or `y`
/// - `One` the outer suffix is `x`
/// - `Two` the outer suffix is `y`
/// - `Leaf` a bare `z`
#[peggen(root)]
#[derive(Debug, Clone, PartialEq)]
pub enum Nest {
    #[parse("(" _0 = (Inner ; Inner::boxed) ")x")]
    One(Box<Nest>),
    #[parse("(" _0 = (Inner ; Inner::boxed) ")y")]
    Two(Box<Nest>),
    #[parse("z")]
    Leaf,
}

/// **Inner** reads the suffix after the recursive call so each descent tries the child only once
/// - `Node` the child and whether its enclosing parentheses end in `x`
/// - `Leaf` a bare `z`
#[peggen]
enum Inner {
    #[parse("(" _0 = (Inner ; Inner::boxed) ")" _1 = (r"[xy]" ; |end: &str| end == "x"))]
    Node(Box<Nest>, bool),
    #[parse("z")]
    Leaf,
}

impl Inner {
    /// **boxed** builds one layer of the public tree
    /// - `@return` the subtree for the enclosing pair
    fn boxed(self) -> Box<Nest> {
        Box::new(match self {
            Self::Node(child, true) => Nest::One(child),
            Self::Node(child, false) => Nest::Two(child),
            Self::Leaf => Nest::Leaf,
        })
    }
}

/// Letters, then `!`. Each `One` waits for a `?` after the rest; when it fails, `Two` reads the rest as one list,
/// which runs again from every place, as repetitions keep no decisions: quadratic.
#[peggen(root)]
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
}
