use peggen::peggen;

/// `Grown` grows `Seed` through `Pre`, whose leading optional `z` pushes nothing when absent, so `Pre` reads the
/// seed in place.
#[peggen]
pub enum Seed {
    #[parse(_0 = (Pre ; Box::new) "a")]
    Grown(Box<Pre>),
    #[parse("x")]
    Leaf,
}

/// `Seed`'s partner: an optional `z`, a `Seed`, then `c`.
#[peggen]
#[parse(_0 = (r"z" ; |found: Option<&str>| found.is_some())? _1 "c")]
pub struct Pre(pub bool, pub Seed);

/// `Wrap` grows `Bang`; `Ask` calls `Bang@{Leaf}` inside `Bang`'s rounds, which grows on its own once the seed is not
/// a `Leaf`.
#[peggen]
pub enum Bang {
    #[parse(_0 = (Bang ; Box::new) "!")]
    Wrap(Box<Bang>),
    #[parse(_0 = (Bang@{Leaf} ; Box::new) "?")]
    Ask(Box<Bang>),
    #[parse("a")]
    Leaf,
}

/// `Bang@{Ask, Leaf}` then `.`: `Ask`'s `Bang@{Leaf}` is a smaller group than this call's.
#[peggen]
#[parse(_0 = (Bang@{Ask, Leaf}) ".")]
pub struct Hail(pub Bang);

/// Precedence by groups, with two `#[error]` variants: `Dangle` reads the seed in a round, `Unclosed` calls `Prec`
/// after `(`.
#[peggen]
pub enum Prec {
    #[parse(_0 = (Prec@{Add, Mul, Paren, Num} ; Box::new) "+" % _1 = (Prec@{Mul, Paren, Num} ; Box::new))]
    Add(Box<Prec>, Box<Prec>),
    #[error("dangling plus" : _0 = (Prec@{Add, Mul, Paren, Num} ; Box::new) "+")]
    Dangle(Box<Prec>),
    #[parse(_0 = (Prec@{Mul, Paren, Num} ; Box::new) "*" % _1 = (Prec@{Paren, Num} ; Box::new))]
    Mul(Box<Prec>, Box<Prec>),
    #[parse("(" % _0 = (Prec ; Box::new) ")")]
    Paren(Box<Prec>),
    #[error("unclosed" : "(" _0 = (Prec ; Box::new))]
    Unclosed(Box<Prec>),
    #[parse("n")]
    Num,
}

/// A JSON-like value: `Key` has no `#[error]` variant, so its failure escalates to the object or array around it.
#[peggen]
pub enum Val {
    #[parse("1")]
    One,
    #[parse(_0 = (Obj))]
    Map(Obj),
    #[parse("[" % _0 = (Val ; Vec::new() ; |list: &mut Vec<Val>, item| list.push(item)) "," * "]")]
    Arr(Vec<Val>),
    #[error("bad array" : "[" _0 = (r"[^\]]+" ; |text: &str| text.to_string()) "]")]
    BadArr(String),
}

/// `{` members `}`, or the `#[error]` variant that skips to `}`.
#[peggen]
pub enum Obj {
    #[parse("{" % _0 = (Mem ; Vec::new() ; |list: &mut Vec<Mem>, item| list.push(item)) "," * "}")]
    Obj(Vec<Mem>),
    #[error("bad object" : "{" _0 = (r"[^}]+" ; |text: &str| text.to_string()) "}")]
    BadObj(String),
}

/// A key, `:`, a value.
#[peggen]
#[parse(_0 ":" % _1)]
pub struct Mem(pub Key, pub Val);

/// A quoted run of `s`: its length.
#[peggen]
#[parse("\"" % _0 = (r"s" ; 0 ; |count: &mut usize, _| *count += 1) * "\"")]
pub struct Key(pub usize);

/// `x`, then `Grow` never runs: the first variant matches first in every round.
#[peggen]
pub enum Late {
    #[parse("x")]
    Leaf,
    #[parse(_0 = (Late ; Box::new) "y")]
    Grow(Box<Late>),
}

/// `Loop` reads itself as the first item of a repetition at its own start.
#[peggen]
pub enum Loop {
    #[parse(_0 = (Loop "y" ; Vec::new() ; |list: &mut Vec<Loop>, item| list.push(item)) + "z")]
    Many(Vec<Loop>),
    #[parse("x")]
    Leaf,
}

/// `Cat` grows `Wrap` around a `Loop`, which grows inside `Wrap`'s first round.
#[peggen]
pub enum Wrap {
    #[parse(_0 = (Wrap ; Box::new) "c")]
    Cat(Box<Wrap>),
    #[parse(_0 = (Loop))]
    Base(Loop),
}

/// `Bad` recovers a failed `Plus` by reading the seed in a round; the recovered result grows the seed.
#[peggen]
pub enum Sum {
    #[parse(_0 = (Sum ; Box::new) "+" % "n")]
    Plus(Box<Sum>),
    #[error("bad plus" : _0 = (Sum ; Box::new) "+")]
    Bad(Box<Sum>),
    #[parse("n")]
    Leaf,
}

/// `Ping` grows through `Pong`, whose variants start with `Ping`, and directly through `Twice`.
#[peggen]
pub enum Ping {
    #[parse(_0 = (Pong ; Box::new) "x")]
    Back(Box<Pong>),
    #[parse(_0 = (Ping ; Box::new) "z")]
    Twice(Box<Ping>),
    #[parse("a")]
    Leaf,
}

/// `Ping`'s partner.
#[peggen]
pub enum Pong {
    #[parse(_0 = (Ping ; Box::new) "y")]
    Yes(Box<Ping>),
    #[parse(_0 = (Ping ; Box::new) "w")]
    Wait(Box<Ping>),
    #[parse("b")]
    Leaf,
}

/// `Pick@{Long}` then `!`, else the bare `Pick` then `?`: one start, two groups, so the memo keys need the group.
#[peggen]
pub enum Fork {
    #[parse(_0 = (Pick@{Long}) "!")]
    Loud(Pick),
    #[parse(_0 = (Pick) "?")]
    Ask(Pick),
}

/// `ab` or `a`.
#[peggen]
pub enum Pick {
    #[parse("a" "b")]
    Long,
    #[parse("a")]
    Short,
}

/// A letter, `,`, `Chain`, then `?`; else letters split by `,`, then `!`. Each failed `Link` reads the rest as one
/// list again, from each letter, so repetition tails repeat.
#[peggen]
pub enum Chain {
    #[parse(_0 = (Letter) "," _1 = (Chain ; Box::new) "?")]
    Link(Letter, Box<Chain>),
    #[parse(_0 = (Letter ; Vec::new() ; |list: &mut Vec<Letter>, item| list.push(item)) "," * "!")]
    Last(Vec<Letter>),
}

/// `a`; `b` then `c`; or, with a message, `b`.
#[peggen]
pub enum Letter {
    #[parse("a")]
    Ay,
    #[parse("b" % "c")]
    Bc,
    #[error("bee" : "b")]
    Bee,
}

/// `Tie` repeats `Knot "y"` with a leading optional `q` in each item: the first item reads `Knot`'s seed.
#[peggen]
pub enum Knot {
    #[parse(_0 = ((r"q" ; |found: Option<&str>| found.is_some())? Knot "y" ; Vec::new() ;
        |list: &mut Vec<(bool, Knot)>, mark, item| list.push((mark, item))) +)]
    Tie(Vec<(bool, Knot)>),
    #[parse("x")]
    Leaf,
}

/// `Up` grows `Tally` directly.
#[peggen]
pub enum Tally {
    #[parse(_0 = (Tally ; Box::new) "+" "1")]
    Up(Box<Tally>),
    #[parse("1")]
    One,
}

/// `Step` reads `1 +`, a `Bark`, then `!`; `Loud` grows `Tally` then reads `!`. A `Step` that fails at its `!` leaves
/// `Tally` growth tails that a `Loud` from an earlier start reuses, so stored growth tails replay.
#[peggen]
pub enum Bark {
    #[parse("1" "+" _0 = (Bark ; Box::new) "!")]
    Step(Box<Bark>),
    #[parse(_0 "!")]
    Loud(Tally),
    #[parse("1")]
    One,
}

/// `List` repeats `x` with `,` between, first in its unit, then an optional `;` and `.`: on `x,x.` the `?` rolls
/// back to the point after the first `x`, behind the second, which is stored later.
#[peggen]
pub enum Comma {
    #[parse(_0 = (r"x" ; 0 ; |count: &mut usize, _: &str| *count += 1) "," +
        _1 = (r";" ; |found: Option<&str>| found.is_some())? ".")]
    List(usize, bool),
}

/// `Fall` takes an optional `q`, then `%` and `x`: it fails before eating input where `x` is missing, so its FIRST
/// set holds every byte, and `Rise`, its `#[error]` variant, matches `z` there.
#[peggen]
pub enum Gate {
    #[parse(_0 = (r"q" ; |found: Option<&str>| found.is_some())? % "x")]
    Fall(bool),
    #[error("risen" : "z")]
    Rise,
    #[parse("y")]
    Flat,
}

/// `Bang` grows `Tail` with an optional `.` and then `!`, so a seed may go on with either; `Add` grows it with `+ n`
/// after `%`, so a seed followed by anything but `+` fails there, before `Ask`, which takes `?`, is tried.
#[peggen]
pub enum Tail {
    #[parse(_0 = (Tail ; Box::new) _1 = (r"\." ; |found: Option<&str>| found.is_some())? "!")]
    Bang(Box<Tail>, bool),
    #[parse(_0 = (Tail ; Box::new) % "+" "n")]
    Add(Box<Tail>),
    #[parse(_0 = (Tail ; Box::new) "?")]
    Ask(Box<Tail>),
    #[parse("n")]
    One,
}

/// Predicates: `Gt` grows `Peek` by `>` where `>>` is not ahead; `Eq`'s `&` calls `Peek` at its own start, reading
/// the seed in a round; `Bare` takes `a` where no `Hop` matches, and a `Hop` failing past `%` escalates through `!`
/// to `Odd`.
#[peggen]
pub enum Peek {
    #[parse(_0 = (Peek ; Box::new) (">" ">")! ">")]
    Gt(Box<Peek>),
    #[parse((Peek "=")& _0 = (Peek ; Box::new) "=")]
    Eq(Box<Peek>),
    #[parse((Hop)! "a")]
    Bare,
    #[error("odd" : ("a" "b")& "a" "b")]
    Odd,
    #[parse(_0 = (Hop))]
    Jump(Hop),
}

/// `a`, `b`, `%`, `c`; or `b` and any `x`s: a `Hop` inside `(…)!` pushes tags that are rolled back.
#[peggen]
pub enum Hop {
    #[parse("a" "b" % "c")]
    Abc,
    #[parse("b" _0 = (r"x" ; 0 ; |count: &mut usize, _: &str| *count += 1) *)]
    Bx(usize),
}

/// Leading `?` and `*` split into pieces: `Sign`'s second piece reads a seed past a guard on `-`; `Lead`'s first reads
/// one inside its taken `?`, which its second's guard reads again; `Pair` splits a `?` inside a `?`; `List`'s pieces
/// fail past `%` into `Junk`'s pieces, after `List`'s last; `Sign` calls a group of split variants.
#[peggen]
pub enum Split {
    #[parse(_0 = (r"-" ; |found: Option<&str>| found.is_some())? _1 = (Split@{Sign, Pair, Leaf} ; Box::new) "+" "n")]
    Sign(bool, Box<Split>),
    #[parse(_0 = (Split "," ; |found: Option<Split>| found.map(Box::new))? "m")]
    Lead(Option<Box<Split>>),
    #[parse(_0 = ((r"a" ; |found: Option<&str>| found.is_some())? r"b" ;
        |found: Option<(bool, &str)>| found.map(|(a, _)| a))? "c")]
    Pair(Option<bool>),
    #[parse(_0 = (r"x" ; 0 ; |count: &mut usize, _: &str| *count += 1) "," * % "z")]
    List(usize),
    #[error("bad" : _0 = (r"x" ; |found: Option<&str>| found.is_some())? "q")]
    Junk(bool),
    #[parse("n")]
    Leaf,
}

#[cfg(test)]
mod correct {
    use super::*;
    use super::fixture::{sweep, Ex::*, Node, Node::*, Rule, Tree};

    impl Tree for Seed {
        fn tree(&self) -> Node {
            match self {
                Seed::Grown(pre) => Var(0, 0, vec![pre.tree()]),
                Seed::Leaf => Var(0, 1, vec![]),
            }
        }
    }

    impl Tree for Pre {
        fn tree(&self) -> Node {
            let found = if self.0 { vec![vec![Text("z".into())]] } else { vec![] };
            Var(1, 0, vec![Many(found), self.1.tree()])
        }
    }

    impl Tree for Bang {
        fn tree(&self) -> Node {
            match self {
                Bang::Wrap(inner) => Var(0, 0, vec![inner.tree()]),
                Bang::Ask(inner) => Var(0, 1, vec![inner.tree()]),
                Bang::Leaf => Var(0, 2, vec![]),
            }
        }
    }

    impl Tree for Hail {
        fn tree(&self) -> Node {
            Var(1, 0, vec![self.0.tree()])
        }
    }

    impl Tree for Prec {
        fn tree(&self) -> Node {
            match self {
                Prec::Add(left, right) => Var(0, 0, vec![left.tree(), right.tree()]),
                Prec::Dangle(left) => Var(0, 1, vec![left.tree()]),
                Prec::Mul(left, right) => Var(0, 2, vec![left.tree(), right.tree()]),
                Prec::Paren(inner) => Var(0, 3, vec![inner.tree()]),
                Prec::Unclosed(inner) => Var(0, 4, vec![inner.tree()]),
                Prec::Num => Var(0, 5, vec![]),
            }
        }
    }

    impl Tree for Val {
        fn tree(&self) -> Node {
            match self {
                Val::One => Var(0, 0, vec![]),
                Val::Map(obj) => Var(0, 1, vec![obj.tree()]),
                Val::Arr(items) => Var(0, 2, vec![Many(items.iter().map(|item| vec![item.tree()]).collect())]),
                Val::BadArr(text) => Var(0, 3, vec![Text(text.clone())]),
            }
        }
    }

    impl Tree for Obj {
        fn tree(&self) -> Node {
            match self {
                Obj::Obj(items) => Var(1, 0, vec![Many(items.iter().map(|item| vec![item.tree()]).collect())]),
                Obj::BadObj(text) => Var(1, 1, vec![Text(text.clone())]),
            }
        }
    }

    impl Tree for Mem {
        fn tree(&self) -> Node {
            Var(2, 0, vec![self.0.tree(), self.1.tree()])
        }
    }

    impl Tree for Key {
        fn tree(&self) -> Node {
            Var(3, 0, vec![Many(vec![vec![Text("s".into())]; self.0])])
        }
    }

    impl Tree for Late {
        fn tree(&self) -> Node {
            match self {
                Late::Leaf => Var(0, 0, vec![]),
                Late::Grow(inner) => Var(0, 1, vec![inner.tree()]),
            }
        }
    }

    impl Tree for Loop {
        fn tree(&self) -> Node {
            match self {
                Loop::Many(items) => Var(1, 0, vec![Many(items.iter().map(|item| vec![item.tree()]).collect())]),
                Loop::Leaf => Var(1, 1, vec![]),
            }
        }
    }

    impl Tree for Wrap {
        fn tree(&self) -> Node {
            match self {
                Wrap::Cat(inner) => Var(2, 0, vec![inner.tree()]),
                Wrap::Base(inner) => Var(2, 1, vec![inner.tree()]),
            }
        }
    }

    impl Tree for Sum {
        fn tree(&self) -> Node {
            match self {
                Sum::Plus(inner) => Var(0, 0, vec![inner.tree()]),
                Sum::Bad(inner) => Var(0, 1, vec![inner.tree()]),
                Sum::Leaf => Var(0, 2, vec![]),
            }
        }
    }

    impl Tree for Ping {
        fn tree(&self) -> Node {
            match self {
                Ping::Back(inner) => Var(0, 0, vec![inner.tree()]),
                Ping::Twice(inner) => Var(0, 1, vec![inner.tree()]),
                Ping::Leaf => Var(0, 2, vec![]),
            }
        }
    }

    impl Tree for Pong {
        fn tree(&self) -> Node {
            match self {
                Pong::Yes(inner) => Var(1, 0, vec![inner.tree()]),
                Pong::Wait(inner) => Var(1, 1, vec![inner.tree()]),
                Pong::Leaf => Var(1, 2, vec![]),
            }
        }
    }

    impl Tree for Chain {
        fn tree(&self) -> Node {
            match self {
                Chain::Link(letter, chain) => Var(0, 0, vec![letter.tree(), chain.tree()]),
                Chain::Last(list) => Var(0, 1, vec![Many(list.iter().map(|item| vec![item.tree()]).collect())]),
            }
        }
    }

    impl Tree for Letter {
        fn tree(&self) -> Node {
            match self {
                Letter::Ay => Var(1, 0, vec![]),
                Letter::Bc => Var(1, 1, vec![]),
                Letter::Bee => Var(1, 2, vec![]),
            }
        }
    }

    /// `Chain`, `Letter`.
    fn chains() -> Vec<Vec<Rule>> {
        vec![
            vec![
                Rule::parse(vec![Call(1, 0), Lit(","), Call(0, 0), Lit("?")], None),
                Rule::parse(vec![Rep(vec![Call(1, 0)], Some(","), 0), Lit("!")], None),
            ],
            vec![
                Rule::parse(vec![Lit("a")], None),
                Rule::parse(vec![Lit("b")], Some(vec![Lit("c")])),
                Rule::error("bee", vec![Lit("b")]),
            ],
        ]
    }

    /// `Chain` against the reference on every word over `abc,?!` up to 7 letters and 3000 derived words.
    #[test]
    fn chain() {
        sweep::<Chain>(&chains(), 0, "abc,?!", 7, 3000, 0x5EED_000F);
    }

    impl Tree for Fork {
        fn tree(&self) -> Node {
            match self {
                Fork::Loud(pick) => Var(0, 0, vec![pick.tree()]),
                Fork::Ask(pick) => Var(0, 1, vec![pick.tree()]),
            }
        }
    }

    impl Tree for Pick {
        fn tree(&self) -> Node {
            match self {
                Pick::Long => Var(1, 0, vec![]),
                Pick::Short => Var(1, 1, vec![]),
            }
        }
    }

    /// `Fork`, `Pick`.
    fn forks() -> Vec<Vec<Rule>> {
        vec![
            vec![Rule::parse(vec![Call(1, 0b01), Lit("!")], None), Rule::parse(vec![Call(1, 0), Lit("?")], None)],
            vec![Rule::parse(vec![Lit("a"), Lit("b")], None), Rule::parse(vec![Lit("a")], None)],
        ]
    }

    /// `Fork` against the reference on every word over `ab!?` up to 6 letters and 3000 derived words.
    #[test]
    fn fork() {
        sweep::<Fork>(&forks(), 0, "ab!?", 6, 3000, 0x5EED_000E);
    }

    /// `Ping`, `Pong`.
    fn pings() -> Vec<Vec<Rule>> {
        vec![
            vec![
                Rule::parse(vec![Call(1, 0), Lit("x")], None),
                Rule::parse(vec![Call(0, 0), Lit("z")], None),
                Rule::parse(vec![Lit("a")], None),
            ],
            vec![
                Rule::parse(vec![Call(0, 0), Lit("y")], None),
                Rule::parse(vec![Call(0, 0), Lit("w")], None),
                Rule::parse(vec![Lit("b")], None),
            ],
        ]
    }

    /// `Ping` against the reference on every word over `abxyzw` up to 7 letters and 3000 derived words.
    #[test]
    fn ping() {
        sweep::<Ping>(&pings(), 0, "abxyzw", 7, 3000, 0x5EED_000C);
    }

    /// `Pong` against the reference, as `ping`.
    #[test]
    fn pong() {
        sweep::<Pong>(&pings(), 1, "abxyzw", 7, 3000, 0x5EED_000D);
    }

    /// `Seed`, `Pre`.
    fn seeds() -> Vec<Vec<Rule>> {
        vec![
            vec![Rule::parse(vec![Call(1, 0), Lit("a")], None), Rule::parse(vec![Lit("x")], None)],
            vec![Rule::parse(vec![Opt(vec![Word("z")]), Call(0, 0), Lit("c")], None)],
        ]
    }

    /// `Bang`, `Hail`.
    fn bangs() -> Vec<Vec<Rule>> {
        vec![
            vec![
                Rule::parse(vec![Call(0, 0), Lit("!")], None),
                Rule::parse(vec![Call(0, 0b100), Lit("?")], None),
                Rule::parse(vec![Lit("a")], None),
            ],
            vec![Rule::parse(vec![Call(0, 0b110), Lit(".")], None)],
        ]
    }

    /// `Prec`: `Add` 0, `Dangle` 1, `Mul` 2, `Paren` 3, `Unclosed` 4, `Num` 5.
    fn precs() -> Vec<Vec<Rule>> {
        let (every, tight, atom) = (0b101101, 0b101100, 0b101000);
        vec![vec![
            Rule::parse(vec![Call(0, every), Lit("+")], Some(vec![Call(0, tight)])),
            Rule::error("dangling plus", vec![Call(0, every), Lit("+")]),
            Rule::parse(vec![Call(0, tight), Lit("*")], Some(vec![Call(0, atom)])),
            Rule::parse(vec![Lit("(")], Some(vec![Call(0, 0), Lit(")")])),
            Rule::error("unclosed", vec![Lit("("), Call(0, 0)]),
            Rule::parse(vec![Lit("n")], None),
        ]]
    }

    /// `Val`, `Obj`, `Mem`, `Key`.
    fn vals() -> Vec<Vec<Rule>> {
        vec![
            vec![
                Rule::parse(vec![Lit("1")], None),
                Rule::parse(vec![Call(1, 0)], None),
                Rule::parse(vec![Lit("[")], Some(vec![Rep(vec![Call(0, 0)], Some(","), 0), Lit("]")])),
                Rule::error("bad array", vec![Lit("["), Run("]"), Lit("]")]),
            ],
            vec![
                Rule::parse(vec![Lit("{")], Some(vec![Rep(vec![Call(2, 0)], Some(","), 0), Lit("}")])),
                Rule::error("bad object", vec![Lit("{"), Run("}"), Lit("}")]),
            ],
            vec![Rule::parse(vec![Call(3, 0), Lit(":")], Some(vec![Call(0, 0)]))],
            vec![Rule::parse(vec![Lit("\"")], Some(vec![Rep(vec![Word("s")], None, 0), Lit("\"")]))],
        ]
    }

    /// `Late`, `Loop`, `Wrap`.
    fn loops() -> Vec<Vec<Rule>> {
        vec![
            vec![Rule::parse(vec![Lit("x")], None), Rule::parse(vec![Call(0, 0), Lit("y")], None)],
            vec![
                Rule::parse(vec![Rep(vec![Call(1, 0), Lit("y")], None, 1), Lit("z")], None),
                Rule::parse(vec![Lit("x")], None),
            ],
            vec![Rule::parse(vec![Call(2, 0), Lit("c")], None), Rule::parse(vec![Call(1, 0)], None)],
        ]
    }

    /// `Sum`: `Plus` 0, `Bad` 1, `Leaf` 2.
    fn sums() -> Vec<Vec<Rule>> {
        vec![vec![
            Rule::parse(vec![Call(0, 0), Lit("+")], Some(vec![Lit("n")])),
            Rule::error("bad plus", vec![Call(0, 0), Lit("+")]),
            Rule::parse(vec![Lit("n")], None),
        ]]
    }

    impl Tree for Knot {
        fn tree(&self) -> Node {
            let mark = |found: bool| Many(if found { vec![vec![Text("q".into())]] } else { vec![] });
            match self {
                Knot::Tie(list) => Var(0, 0, vec![Many(list.iter().map(|(q, item)| vec![mark(*q), item.tree()]).collect())]),
                Knot::Leaf => Var(0, 1, vec![]),
            }
        }
    }

    impl Tree for Bark {
        fn tree(&self) -> Node {
            match self {
                Bark::Step(inner) => Var(0, 0, vec![inner.tree()]),
                Bark::Loud(tally) => Var(0, 1, vec![tally.tree()]),
                Bark::One => Var(0, 2, vec![]),
            }
        }
    }

    impl Tree for Tally {
        fn tree(&self) -> Node {
            match self {
                Tally::Up(inner) => Var(1, 0, vec![inner.tree()]),
                Tally::One => Var(1, 1, vec![]),
            }
        }
    }

    /// `Knot`.
    fn knots() -> Vec<Vec<Rule>> {
        vec![vec![
            Rule::parse(vec![Rep(vec![Opt(vec![Word("q")]), Call(0, 0), Lit("y")], None, 1)], None),
            Rule::parse(vec![Lit("x")], None),
        ]]
    }

    impl Tree for Comma {
        fn tree(&self) -> Node {
            let Comma::List(count, found) = self;
            let found = if *found { vec![vec![Text(";".into())]] } else { vec![] };
            Var(0, 0, vec![Many(vec![vec![Text("x".into())]; *count]), Many(found)])
        }
    }

    /// `Comma`.
    fn commas() -> Vec<Vec<Rule>> {
        vec![vec![Rule::parse(vec![Rep(vec![Word("x")], Some(","), 1), Opt(vec![Word(";")]), Lit(".")], None)]]
    }

    impl Tree for Gate {
        fn tree(&self) -> Node {
            match self {
                Gate::Fall(found) => {
                    let found = if *found { vec![vec![Text("q".into())]] } else { vec![] };
                    Var(0, 0, vec![Many(found)])
                }
                Gate::Rise => Var(0, 1, vec![]),
                Gate::Flat => Var(0, 2, vec![]),
            }
        }
    }

    impl Tree for Tail {
        fn tree(&self) -> Node {
            match self {
                Tail::Bang(inner, dot) => {
                    let found = if *dot { vec![vec![Text(".".into())]] } else { vec![] };
                    Var(0, 0, vec![inner.tree(), Many(found)])
                }
                Tail::Add(inner) => Var(0, 1, vec![inner.tree()]),
                Tail::Ask(inner) => Var(0, 2, vec![inner.tree()]),
                Tail::One => Var(0, 3, vec![]),
            }
        }
    }

    /// `Tail`.
    fn tails() -> Vec<Vec<Rule>> {
        vec![vec![
            Rule::parse(vec![Call(0, 0), Opt(vec![Word(".")]), Lit("!")], None),
            Rule::parse(vec![Call(0, 0)], Some(vec![Lit("+"), Lit("n")])),
            Rule::parse(vec![Call(0, 0), Lit("?")], None),
            Rule::parse(vec![Lit("n")], None),
        ]]
    }

    /// `Tail` against the reference on every word over `n+.!?` up to 7 letters and 3000 derived words: a seeded
    /// round skips a variant only where it would miss.
    #[test]
    fn tail() {
        sweep::<Tail>(&tails(), 0, "n+.!?", 7, 3000, 0x5EED_0014);
    }

    impl Tree for Peek {
        fn tree(&self) -> Node {
            match self {
                Peek::Gt(inner) => Var(0, 0, vec![inner.tree()]),
                Peek::Eq(inner) => Var(0, 1, vec![inner.tree()]),
                Peek::Bare => Var(0, 2, vec![]),
                Peek::Odd => Var(0, 3, vec![]),
                Peek::Jump(hop) => Var(0, 4, vec![hop.tree()]),
            }
        }
    }

    impl Tree for Hop {
        fn tree(&self) -> Node {
            match self {
                Hop::Abc => Var(1, 0, vec![]),
                Hop::Bx(count) => Var(1, 1, vec![Many(vec![vec![Text("x".into())]; *count])]),
            }
        }
    }

    impl Tree for Split {
        /// `Split` as the reference reads it: a `?` as a `Many` of zero or one item, `List`'s `x`s as a `Many`.
        fn tree(&self) -> Node {
            let once = |found: bool, items: Vec<Node>| Many(if found { vec![items] } else { vec![] });
            match self {
                Split::Sign(minus, inner) => Var(0, 0, vec![once(*minus, vec![Text("-".into())]), inner.tree()]),
                Split::Lead(inner) => Var(0, 1, vec![Many(inner.iter().map(|inner| vec![inner.tree()]).collect())]),
                Split::Pair(pair) => {
                    let pair = pair.map(|a| vec![once(a, vec![Text("a".into())]), Text("b".into())]);
                    Var(0, 2, vec![Many(pair.into_iter().collect())])
                }
                Split::List(count) => Var(0, 3, vec![Many(vec![vec![Text("x".into())]; *count])]),
                Split::Junk(found) => Var(0, 4, vec![once(*found, vec![Text("x".into())])]),
                Split::Leaf => Var(0, 5, vec![]),
            }
        }
    }

    /// `Peek`, `Hop`.
    fn peeks() -> Vec<Vec<Rule>> {
        vec![
            vec![
                Rule::parse(vec![Call(0, 0), Look(vec![Lit(">"), Lit(">")], false), Lit(">")], None),
                Rule::parse(vec![Look(vec![Call(0, 0), Lit("=")], true), Call(0, 0), Lit("=")], None),
                Rule::parse(vec![Look(vec![Call(1, 0)], false), Lit("a")], None),
                Rule::error("odd", vec![Look(vec![Lit("a"), Lit("b")], true), Lit("a"), Lit("b")]),
                Rule::parse(vec![Call(1, 0)], None),
            ],
            vec![
                Rule::parse(vec![Lit("a"), Lit("b")], Some(vec![Lit("c")])),
                Rule::parse(vec![Lit("b"), Rep(vec![Word("x")], None, 0)], None),
            ],
        ]
    }

    /// `Peek` against the reference on every word over `abcx>=` up to 6 letters and 3000 derived words.
    #[test]
    fn peek() {
        sweep::<Peek>(&peeks(), 0, "abcx>=", 6, 3000, 0x5EED_0015);
    }

    /// `Split`: `Sign` 0, `Lead` 1, `Pair` 2, `List` 3, `Junk` 4, `Leaf` 5.
    fn splits() -> Vec<Vec<Rule>> {
        vec![vec![
            Rule::parse(vec![Opt(vec![Word("-")]), Call(0, 0b100101), Lit("+"), Lit("n")], None),
            Rule::parse(vec![Opt(vec![Call(0, 0), Lit(",")]), Lit("m")], None),
            Rule::parse(vec![Opt(vec![Opt(vec![Word("a")]), Word("b")]), Lit("c")], None),
            Rule::parse(vec![Rep(vec![Word("x")], Some(","), 0)], Some(vec![Lit("z")])),
            Rule::error("bad", vec![Opt(vec![Word("x")]), Lit("q")]),
            Rule::parse(vec![Lit("n")], None),
        ]]
    }

    /// `Split` against the reference on every word over `-+nm,abcxzq` up to 5 letters and 3000 derived words.
    #[test]
    fn split() {
        sweep::<Split>(&splits(), 0, "-+nm,abcxzq", 5, 3000, 0x5EED_0016);
    }

    /// `Gate`.
    fn gates() -> Vec<Vec<Rule>> {
        vec![vec![
            Rule::parse(vec![Opt(vec![Word("q")])], Some(vec![Lit("x")])),
            Rule::error("risen", vec![Lit("z")]),
            Rule::parse(vec![Lit("y")], None),
        ]]
    }

    /// `Bark`, `Tally`.
    fn barks() -> Vec<Vec<Rule>> {
        vec![
            vec![
                Rule::parse(vec![Lit("1"), Lit("+"), Call(0, 0), Lit("!")], None),
                Rule::parse(vec![Call(1, 0), Lit("!")], None),
                Rule::parse(vec![Lit("1")], None),
            ],
            vec![Rule::parse(vec![Call(1, 0), Lit("+"), Lit("1")], None), Rule::parse(vec![Lit("1")], None)],
        ]
    }

    /// `Knot` against the reference on every word over `qxyz` up to 7 letters and 3000 derived words.
    #[test]
    fn knot() {
        sweep::<Knot>(&knots(), 0, "qxyz", 7, 3000, 0x5EED_0010);
    }

    /// `Bark` against the reference on every word over `1+!` up to 11 letters and 3000 derived words.
    #[test]
    fn bark() {
        sweep::<Bark>(&barks(), 0, "1+!", 11, 3000, 0x5EED_0011);
    }

    /// `Comma` against the reference on every word over `x,;.` up to 7 letters and 3000 derived words.
    #[test]
    fn comma() {
        sweep::<Comma>(&commas(), 0, "x,;.", 7, 3000, 0x5EED_0012);
    }

    /// `Gate` against the reference on every word over `qxyz` up to 5 letters and 3000 derived words.
    #[test]
    fn gate() {
        sweep::<Gate>(&gates(), 0, "qxyz", 5, 3000, 0x5EED_0013);
    }

    /// `Seed` against the reference on every word over `xacz` up to 7 letters and 3000 derived words.
    #[test]
    fn seed() {
        sweep::<Seed>(&seeds(), 0, "xacz", 7, 3000, 0x5EED_0001);
    }

    /// `Pre` against the reference, as `seed`.
    #[test]
    fn pre() {
        sweep::<Pre>(&seeds(), 1, "xacz", 7, 3000, 0x5EED_0002);
    }

    /// `Bang` against the reference on every word over `a!?` up to 8 letters and 3000 derived words.
    #[test]
    fn bang() {
        sweep::<Bang>(&bangs(), 0, "a!?", 8, 3000, 0x5EED_0003);
    }

    /// `Hail` against the reference, as `bang`, with `.`.
    #[test]
    fn hail() {
        sweep::<Hail>(&bangs(), 1, "a!?.", 7, 3000, 0x5EED_0005);
    }

    /// `Prec` against the reference on every word over `n+*()` up to 6 letters and 3000 derived words.
    #[test]
    fn prec() {
        sweep::<Prec>(&precs(), 0, "n+*()", 6, 3000, 0x5EED_0006);
    }

    /// `Val` against the reference on every word over `1[],{}":s` up to 5 letters and 3000 derived words.
    #[test]
    fn val() {
        sweep::<Val>(&vals(), 0, "1[],{}\":s", 5, 3000, 0x5EED_0007);
    }

    /// `Late` against the reference on every word over `xyzc` up to 7 letters and 3000 derived words.
    #[test]
    fn late() {
        sweep::<Late>(&loops(), 0, "xyzc", 7, 3000, 0x5EED_0008);
    }

    /// `Loop` against the reference, as `late`.
    #[test]
    fn repeat() {
        sweep::<Loop>(&loops(), 1, "xyzc", 7, 3000, 0x5EED_0009);
    }

    /// `Wrap` against the reference, as `late`.
    #[test]
    fn wrap() {
        sweep::<Wrap>(&loops(), 2, "xyzc", 7, 3000, 0x5EED_000A);
    }

    /// `Sum` against the reference on every word over `n+` up to 10 letters and 3000 derived words.
    #[test]
    fn sum() {
        sweep::<Sum>(&sums(), 0, "n+", 10, 3000, 0x5EED_000B);
    }
}

#[cfg(test)]
mod fixture {
    use peggen::{Assemble, ErrorKind, MatchType};
    use rand::rngs::StdRng;
    use rand::{Rng, SeedableRng};

    /// **Ex** one element of a reference rule.
    /// * `Lit` a literal: eats it; no node.
    /// * `Word` a regex of one fixed text: eats it; a `Text` node.
    /// * `Run` the regex `[^…]+` over these chars: a `Text` node.
    /// * `Call` a call of rule set `.0` with group `.1`; `0` for its every `#[parse]` variant.
    /// * `Opt` `(…)?`.
    /// * `Rep` `(…) sep *` or `+`: items, separator, least count.
    /// * `Look` `(…)&` if `.1`, else `(…)!`: eats nothing; no node.
    pub enum Ex {
        Lit(&'static str),
        Word(&'static str),
        Run(&'static str),
        Call(usize, u128),
        Opt(Vec<Ex>),
        Rep(Vec<Ex>, Option<&'static str>, usize),
        Look(Vec<Ex>, bool),
    }

    /// One variant: the elements before `%`, after it, and its message if `#[error]`.
    pub struct Rule {
        front: Vec<Ex>,
        after: Option<Vec<Ex>>,
        error: Option<&'static str>,
    }

    impl Rule {
        /// A `#[parse]` variant.
        pub fn parse(front: Vec<Ex>, after: Option<Vec<Ex>>) -> Rule {
            Rule { front, after, error: None }
        }

        /// An `#[error]` variant with message `text`.
        pub fn error(text: &'static str, front: Vec<Ex>) -> Rule {
            Rule { front, after: None, error: Some(text) }
        }
    }

    /// **Node** a parse tree, as both sides read it.
    /// * `Var` rule set, variant, children.
    /// * `Many` a repetition's items, each its children.
    /// * `Text` a regex match.
    #[derive(Debug, Clone, PartialEq)]
    pub enum Node {
        Var(usize, usize, Vec<Node>),
        Many(Vec<Vec<Node>>),
        Text(String),
    }

    /// **Tree** a peggen value read back as a `Node`.
    /// * `tree` the value as a `Node`.
    pub trait Tree {
        fn tree(&self) -> Node;
    }

    /// A message: start, end, text, and whether it is `Fatal`.
    type Msg = (usize, usize, &'static str, bool);

    /// What a parse gives: the tree and messages, or the messages.
    type Outcome = Result<(Node, Vec<Msg>), Vec<Msg>>;

    /// **Bad** how a reference element failed.
    /// * `Miss` no match before `%`.
    /// * `Fail` a failure to escalate.
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Bad {
        Miss,
        Fail,
    }

    /// A running call: rule set, start, group, and seed as tree, end, variant, message count.
    struct Frame {
        nt: usize,
        pos: usize,
        group: u128,
        seed: Option<(Node, usize, usize, usize)>,
    }

    /// The reference matcher: docs/ARCH_VFILTER.md's `choose` with docs/ARCH_ERROR.md's error step, every round run.
    /// An escalating failure keeps the position and messages where it failed.
    struct Spec<'s> {
        rules: &'s [Vec<Rule>],
        inp: &'s str,
        pos: usize,
        msgs: Vec<Msg>,
        stack: Vec<Frame>,
    }

    impl<'s> Spec<'s> {
        /// Every `#[parse]` variant of `nt`.
        fn every(&self, nt: usize) -> u128 {
            let rules = &self.rules[nt];
            (0..rules.len()).filter(|&var| rules[var].error.is_none()).fold(0, |set, var| set | 1 << var)
        }

        /// Goes back to `pos` with `mark` messages.
        fn back(&mut self, pos: usize, mark: usize) {
            self.pos = pos;
            self.msgs.truncate(mark);
        }

        /// `choose(nt, group, input, pos)`.
        fn call(&mut self, nt: usize, group: u128) -> Result<Node, Bad> {
            let pos = self.pos;
            if let Some(at) = self.stack.iter().rposition(|frame| frame.nt == nt && frame.pos == pos) {
                let frame = &self.stack[at];
                assert!(group & !frame.group == 0, "a group grew at its own start");
                if let Some((node, end, var, _)) = &frame.seed {
                    if group >> var & 1 == 1 {
                        self.pos = *end;
                        return Ok(node.clone());
                    }
                }
                if group == frame.group {
                    return Err(Bad::Miss);
                }
            }
            let base = self.msgs.len();
            self.stack.push(Frame { nt, pos, group, seed: None });
            loop {
                let seed = self.stack.last().and_then(|frame| frame.seed.as_ref());
                let (end, mark) = seed.map_or((pos, base), |seed| (seed.1, seed.3));
                let mut got = None;
                for var in (0..128).filter(|var| group >> var & 1 == 1) {
                    self.back(pos, mark);
                    match self.rule(nt, var) {
                        Ok(node) => {
                            got = Some((var, node));
                            break;
                        }
                        Err(Bad::Miss) => {}
                        Err(Bad::Fail) => {
                            let rules = self.rules;
                            let fixes: Vec<usize> =
                                (var + 1..rules[nt].len()).take_while(|&fix| rules[nt][fix].error.is_some()).collect();
                            let fail = (self.pos, self.msgs.clone());
                            for &fix in &fixes {
                                self.back(pos, mark);
                                if let Ok(node) = self.rule(nt, fix) {
                                    got = Some((var, node));
                                    break;
                                }
                            }
                            if got.is_none() {
                                (self.pos, self.msgs) = fail;
                                self.stack.pop();
                                return Err(Bad::Fail);
                            }
                            break;
                        }
                    }
                }
                match got {
                    Some((var, node)) if self.pos > end => {
                        let at = (self.pos, self.msgs.len());
                        if let Some(frame) = self.stack.last_mut() {
                            frame.seed = Some((node, at.0, var, at.1));
                        }
                    }
                    _ => break,
                }
            }
            match self.stack.pop().and_then(|frame| frame.seed) {
                Some((node, end, _, mark)) => {
                    self.back(end, mark);
                    Ok(node)
                }
                None => {
                    self.back(pos, base);
                    Err(Bad::Miss)
                }
            }
        }

        /// Variant `var` of `nt`: `Mismatch` after `%` becomes `Fail`; an `#[error]` variant only matches or misses,
        /// and pushes its message from the call's start.
        fn rule(&mut self, nt: usize, var: usize) -> Result<Node, Bad> {
            let rules = self.rules;
            let rule = &rules[nt][var];
            let error = rule.error.is_some();
            let mut kids = Vec::new();
            for ex in &rule.front {
                if let Err(bad) = self.elem(ex, error, &mut kids) {
                    return Err(if error { Bad::Miss } else { bad });
                }
            }
            for ex in rule.after.iter().flatten() {
                if self.elem(ex, error, &mut kids).is_err() {
                    return Err(if error { Bad::Miss } else { Bad::Fail });
                }
            }
            if let Some(text) = rule.error {
                let from = self.stack.last().map_or(0, |frame| frame.pos);
                self.msgs.push((from, self.pos, text, false));
            }
            Ok(Node::Var(nt, var, kids))
        }

        /// One element; pushes its nodes onto `kids`.
        fn elem(&mut self, ex: &Ex, error: bool, kids: &mut Vec<Node>) -> Result<(), Bad> {
            let rest = &self.inp[self.pos..];
            match ex {
                Ex::Lit(text) | Ex::Word(text) if rest.starts_with(text) => {
                    self.pos += text.len();
                    if let Ex::Word(_) = ex {
                        kids.push(Node::Text(text.to_string()));
                    }
                    Ok(())
                }
                Ex::Lit(_) | Ex::Word(_) => Err(Bad::Miss),
                Ex::Run(stop) => {
                    let size = rest.find(|letter| stop.contains(letter)).unwrap_or(rest.len());
                    if size == 0 {
                        return Err(Bad::Miss);
                    }
                    kids.push(Node::Text(rest[..size].to_string()));
                    self.pos += size;
                    Ok(())
                }
                Ex::Call(nt, group) => {
                    let group = if *group == 0 { self.every(*nt) } else { *group };
                    self.call(*nt, group).map(|node| kids.push(node))
                }
                Ex::Opt(items) => self.repeat(items, None, 0, 1, error, kids),
                Ex::Rep(items, sep, least) => self.repeat(items, *sep, *least, usize::MAX, error, kids),
                Ex::Look(items, want) => {
                    let snap = (self.pos, self.msgs.len());
                    let mut step = Ok(());
                    for ex in items {
                        step = step.and_then(|_| self.elem(ex, error, &mut Vec::new()));
                    }
                    if error {
                        step = step.map_err(|_| Bad::Miss);
                    }
                    if step == Err(Bad::Fail) {
                        return step;
                    }
                    self.back(snap.0, snap.1);
                    if step.is_ok() == *want { Ok(()) } else { Err(Bad::Miss) }
                }
            }
        }

        /// `Matcher::repeat`: an item that misses or eats nothing ends the run; `Fail` passes on.
        /// SADDLER: SHAME(MANYARG)
        fn repeat(
            &mut self, items: &[Ex], sep: Option<&'static str>, least: usize, most: usize, error: bool,
            kids: &mut Vec<Node>,
        ) -> Result<(), Bad> {
            let start = (self.pos, self.msgs.len());
            let mut list = Vec::new();
            while list.len() < most {
                let snap = (self.pos, self.msgs.len());
                let mut got = Vec::new();
                let mut step = match (list.is_empty(), sep) {
                    (false, Some(sep)) => self.elem(&Ex::Lit(sep), error, &mut got),
                    _ => Ok(()),
                };
                for ex in items {
                    if step.is_err() {
                        break;
                    }
                    step = self.elem(ex, error, &mut got);
                }
                if error {
                    step = step.map_err(|_| Bad::Miss);
                }
                match step {
                    Ok(()) if self.pos > snap.0 => list.push(got),
                    Ok(()) | Err(Bad::Miss) => {
                        self.back(snap.0, snap.1);
                        break;
                    }
                    Err(Bad::Fail) => return Err(Bad::Fail),
                }
            }
            if list.len() < least {
                self.back(start.0, start.1);
                return Err(Bad::Miss);
            }
            kids.push(Node::Many(list));
            Ok(())
        }
    }

    /// The reference parse of `inp` from rule set `start`, as `peggen::parse` ends.
    fn reference(rules: &[Vec<Rule>], start: usize, inp: &str) -> Outcome {
        let mut spec = Spec { rules, inp, pos: 0, msgs: Vec::new(), stack: Vec::new() };
        let group = spec.every(start);
        match spec.call(start, group) {
            Ok(node) if spec.pos == inp.len() => Ok((node, spec.msgs)),
            _ => {
                spec.msgs.push((spec.pos, inp.len(), "parsing stops here", true));
                Err(spec.msgs)
            }
        }
    }

    /// `peggen::parse::<Ty>` of `inp`, read back as an `Outcome`.
    fn ours<Ty>(inp: &str) -> Outcome
    where
        Ty: MatchType + for<'a> Assemble<'a, ()> + Tree,
    {
        let keep = |list: Vec<peggen::ErrorMsg<'_>>| -> Vec<Msg> {
            list.iter().map(|msg| {
                let from = msg.span.as_ptr() as usize - inp.as_ptr() as usize;
                (from, from + msg.span.len(), msg.text, msg.kind == ErrorKind::Fatal)
            }).collect()
        };
        match peggen::parse::<Ty, ()>(inp, &mut ()) {
            Ok((value, list)) => Ok((value.tree(), keep(list))),
            Err(list) => Err(keep(list)),
        }
    }

    /// Writes a random word of rule set `nt` with variants in `group` (`0`: every `#[parse]` one), the last with the
    /// fewest calls once `depth` runs out; `Run` takes a letter of `letters` outside its stop set.
    fn derive(rules: &[Vec<Rule>], nt: usize, group: u128, depth: u32, letters: &[char], rng: &mut StdRng, out: &mut String) {
        /// How many calls `items` make.
        fn calls(items: &[Ex]) -> usize {
            items.iter().map(|ex| match ex {
                Ex::Call(..) => 1,
                Ex::Opt(inner) | Ex::Rep(inner, ..) => calls(inner),
                _ => 0,
            }).sum()
        }
        let picks: Vec<usize> = (0..rules[nt].len())
            .filter(|&var| rules[nt][var].error.is_none() && (group == 0 || group >> var & 1 == 1))
            .collect();
        let cost = |var: &usize| calls(&rules[nt][*var].front) + calls(rules[nt][*var].after.as_deref().unwrap_or(&[]));
        let var = match depth {
            0 => *picks.iter().rev().min_by_key(|var| cost(var)).expect("a group holds a variant"),
            _ => picks[rng.random_range(0..picks.len())],
        };
        let rule = &rules[nt][var];
        let items: Vec<&Ex> = rule.front.iter().chain(rule.after.iter().flatten()).collect();
        for ex in items {
            emit(rules, ex, depth.saturating_sub(1), letters, rng, out);
        }
    }

    /// Writes a random word for one element, as `derive`.
    fn emit(rules: &[Vec<Rule>], ex: &Ex, depth: u32, letters: &[char], rng: &mut StdRng, out: &mut String) {
        match ex {
            Ex::Lit(text) | Ex::Word(text) => out.push_str(text),
            Ex::Run(stop) => {
                let pool: Vec<char> = letters.iter().copied().filter(|letter| !stop.contains(*letter)).collect();
                for _ in 0..rng.random_range(1..3) {
                    out.push(pool[rng.random_range(0..pool.len())]);
                }
            }
            Ex::Call(nt, group) => derive(rules, *nt, *group, depth, letters, rng, out),
            Ex::Look(..) => {}
            Ex::Opt(items) | Ex::Rep(items, ..) => {
                let (least, most) = match ex {
                    Ex::Rep(_, _, least) => (*least, *least + if depth == 0 { 0 } else { 3 }),
                    _ => (0, 1),
                };
                for count in 0..rng.random_range(least..=most) {
                    if let (true, Ex::Rep(_, Some(sep), _)) = (count > 0, ex) {
                        out.push_str(sep);
                    }
                    for item in items {
                        emit(rules, item, depth, letters, rng, out);
                    }
                }
            }
        }
    }

    /// `peggen::parse::<Ty>` equals the reference from `start` on every word over `letters` up to `upto` letters,
    /// then on `count` words derived from `start`, at most `2 * upto + 4` letters, and edited at random 0 to 2 times.
    pub fn sweep<Ty>(rules: &[Vec<Rule>], start: usize, letters: &str, upto: usize, count: usize, seed: u64)
    where
        Ty: MatchType + for<'a> Assemble<'a, ()> + Tree,
    {
        let letters: Vec<char> = letters.chars().collect();
        let mut word: Vec<usize> = Vec::new();
        loop {
            let text: String = word.iter().map(|&at| letters[at]).collect();
            assert_eq!(ours::<Ty>(&text), reference(rules, start, &text), "{text:?}");
            let carry = word.iter().rposition(|&at| at + 1 < letters.len());
            match carry {
                Some(at) => {
                    word[at] += 1;
                    word[at + 1..].iter_mut().for_each(|at| *at = 0);
                }
                None if word.len() < upto => word = vec![0; word.len() + 1],
                None => break,
            }
        }
        let mut rng = StdRng::seed_from_u64(seed);
        for _ in 0..count {
            let mut text = String::new();
            while text.is_empty() || text.len() > 2 * upto + 4 {
                text.clear();
                derive(rules, start, 0, rng.random_range(1..6), &letters, &mut rng, &mut text);
            }
            let mut chars: Vec<char> = text.chars().collect();
            for _ in 0..rng.random_range(0..3) {
                let at = rng.random_range(0..=chars.len());
                let letter = letters[rng.random_range(0..letters.len())];
                match rng.random_range(0..3) {
                    0 => chars.insert(at, letter),
                    1 if at < chars.len() => {
                        chars.remove(at);
                    }
                    _ if at < chars.len() => chars[at] = letter,
                    _ => {}
                }
            }
            let text: String = chars.into_iter().collect();
            assert_eq!(ours::<Ty>(&text), reference(rules, start, &text), "{text:?}");
        }
    }
}
