use peggen::peggen;

/// `"a" "b"`, spaces skipped before and after a call.
#[peggen(space = r" *", trim = true)]
#[derive(Debug, PartialEq)]
pub enum Both {
    #[parse("a" "b")]
    Pair,
}

/// `"a" "b"`, no spaces skipped around a call.
#[peggen(space = r" *", trim = false)]
#[derive(Debug, PartialEq)]
pub enum Bare {
    #[parse("a" "b")]
    Pair,
}

/// `"a" "b"`, spaces skipped only before a call.
#[peggen(space = r" *", trim = start)]
#[derive(Debug, PartialEq)]
pub enum Head {
    #[parse("a" "b")]
    Pair,
}

/// `"a" "b"`, spaces skipped only after a call.
#[peggen(space = r" *", trim = end)]
#[derive(Debug, PartialEq)]
pub enum Tail {
    #[parse("a" "b")]
    Pair,
}

#[cfg(test)]
mod correct {
    use super::*;

    /// Random runs of 0–2 spaces before `a`, between `a` and `b`, and after `b`: each type accepts exactly when its
    /// `trim` allows the spaces at the edges; spaces between are always allowed.
    #[test]
    fn random() {
        let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
        for _ in 0..200 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let [front, between, after] = [seed % 3, seed / 3 % 3, seed / 9 % 3].map(|count| count as usize);
            let text = format!("{}a{}b{}", " ".repeat(front), " ".repeat(between), " ".repeat(after));
            let input = text.as_str();
            assert_eq!(peggen::parse::<Both, ()>(input, &mut ()).ok().map(|(both, _)| both), Some(Both::Pair));
            assert_eq!(peggen::parse::<Bare, ()>(input, &mut ()).is_ok(), front == 0 && after == 0, "{input:?}");
            assert_eq!(peggen::parse::<Head, ()>(input, &mut ()).is_ok(), after == 0, "{input:?}");
            assert_eq!(peggen::parse::<Tail, ()>(input, &mut ()).is_ok(), front == 0, "{input:?}");
        }
    }
}
