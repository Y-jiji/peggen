# Peggen

Peggen is an ergonomic parser generator for Rust:
- [Throughput](docs/BENCH.md) of 23.2 MB/s on Rust and 16.4 MB/s on SQL
- Intuitive: inline into rust, no extra grammar file
- Predictable: works like DFS. throughput derivable from mental math
- Functional: left recursion, error handling, regex support, no_std

## Comparison

Rust parser generators and combinator libraries on crates.io (2026-12-12). 

On the [Rust registry workload](docs/BENCH_RUST-REGISTRY.md), peggen ran at 5.95× pest’s throughput on the files both accepted.

| crate | kind | pro | con |
|---|---|---|---|
| **peggen** | PEG from annotated Rust types | Typed output; left recursion; `#[error]` recovery; `no_std` | Slower than ad-hoc parsers |
| **pest** | PEG, `.pest` file | Readable grammar; good errors | AST hand-built from `Pairs`; heavy `ParserState` runtime; no left recursion |
| **peg** | PEG proc macro | Typed actions; memo, left recursion | Furthest-failure errors; no recovery |
| **faster-pest** | pest subset | Faster pest | Prototype; idle since 2024-05 |
| **winnow** | combinators | Fast, zero-copy; good docs, tracing | Grammar is code; no left recursion or memo |
| **nom** | combinators | Mature, fast; binary, streaming | Verbose errors; no left recursion; idle since 2025-01 |
| **combine** | combinators | Any stream, partial input | Slow compiles; explicit `attempt` |
| **chumsky** | combinators | Best error recovery; Pratt parsing | API churn; slow compiles |
| **pom** | PEG combinators | Tiny operator syntax | Slow; idle since 2024-03 |
| **santiago** | Earley | Any CFG, ambiguity | O(n³) worst case; idle since 2022-05 |
| **tree-sitter** | LR/GLR, C runtime | Incremental; error-tolerant CST | JS grammar, C toolchain; untyped CST |
| **lalrpop** | LR(1), `build.rs` | Typed actions; left recursion; conflict reports | Slow builds; basic recovery |
| **lrpar** | Yacc LR | Reuses `.y`; automatic repair | Separate files; small community |
| **pomelo** | LALR(1) proc macro | Lemon-style, in Rust | External lexer; few users |
| **plex** | lexer, LALR macros | All in macros | Few users; idle since 2024-06 |
| **rust-sitter** | tree-sitter from Rust types | Typed output; GLR recovery | C toolchain; idle since 2025-05 |
| **parol** | LL(k)/LALR(1) | Generated typed AST; tooling | `build.rs` setup; LL(k) has no left recursion |
| **antlr-rust** | ANTLR4 | Reuses grammars-v4 | Java tool; idle since 2022-07 |
| **lelwel** | LL(1) | Resilient CST for IDEs | LL(1) only; untyped CST |
| **logos** | lexer derive | Very fast lexers | Lexing only |

## Documentation

[Architecture](docs/ARCH.md) · [Error recovery](docs/ARCH_ERROR.md)

## Parsing and recovery

`peggen::parse` returns `Ok((tree, messages))` when the whole input matches.
An empty message list means the match was clean. If matching stops early, `Err(messages)`
ends with a diagnostic over the input left at the stopping point. Assembly runs only
on a complete match.

Use `%` to commit to the rest of a sequence. A miss after it tries the following
`#[error]` variants from the original rule's starting position. The first matching
handler supplies the tree node and a message.

```rust
use peggen::{parse, peggen};

#[peggen(root)]
#[derive(Debug, PartialEq)]
enum Item {
    #[parse("[" % r"[0-9]+" "]")]
    Number,
    #[error("expected digits" : r"\[[^\]]*\]")]
    Invalid,
}

let input = "[x]";
let (tree, errors) = parse::<Item, ()>(input, &mut ()).unwrap();
assert_eq!(tree, Item::Invalid);
assert_eq!(errors[0].text, "expected digits");
assert_eq!(errors[0].span, "[x]");
assert_eq!(errors[0].locate(input), (1, 1));
```

## Generating inputs and trees

Enable the `fuzz` feature on `peggen` and supply a `rand` 0.9 RNG. Mark each entry
with `#[peggen(fuzz)]`. Its children can use plain `#[peggen]`.

```rust
use peggen::{Generator, parse, peggen};

#[peggen(root, fuzz)]
#[derive(Debug, PartialEq)]
enum Token {
    #[parse("=")]
    Equal,
    #[parse("==")]
    Twice,
}

let mut rng = rand::rng();
let mut g = Generator::new(&mut rng, 10);
let (text, token) = g.generate::<Token, _>(&["Twice"], &mut ());
assert_eq!((text, token), ("==", Token::Twice));
assert_eq!(parse::<Token, _>(text, &mut ()).unwrap_err()[0].span, "=");
```

Generation assembles the chosen variant directly. Here parsing stops after the first
`=`, exposing a prefix conflict. Pass `&[]` to allow all ordinary variants.
The second argument to `new` caps each `*` or `+` repetition, inclusive.
The input and any borrowed fields share the generator's storage.

## Examples

The JSON and calculator examples call `peggen::parse` and treat any diagnostics as
validation errors. Call `peggen::parse` directly to keep the recovered tree.
The [no-std examples](peggen-examples-nostd/src) build the same trees in a bump arena.
The [nesting](peggen-examples/src/nest.rs), [left recursion](peggen-examples/src/leftrec.rs),
[spacing](peggen-examples/src/space.rs) and [trimming](peggen-examples/src/trim.rs) examples
cover recursive calls and whitespace handling.

The [JSON example](peggen-examples/src/json.rs) uses `unescape` to decode string escapes.

```rust
/// A JSON text (RFC 8259): one value, with whitespace skipped around it and between its parts.
#[peggen(root, space = r"[ \t\n\r]*")]
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    #[parse("null")]
    Null,
    #[parse(_0 = (r"true|false" ; |x: &str| x == "true"))]
    Bool(bool),
    #[parse(_0 = (r"-?(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?" ; |x: &str| x.parse::<f64>().unwrap()))]
    Number(f64),
    #[parse(_0 = (Text ; |Text(text)| text))]
    String(String),
    #[parse("[" % _0 = (Json ; Vec::new() ; |list, value| list.push(value)) "," * "]")]
    Array(Vec<Json>),
    #[error("bad array, skipped to its `]`" : r"\[[^\]]*\]")]
    BadArray,
    #[parse("{" % _0 = (
        Text ":" Json
        ; Vec::new()
        ; |members, Text(name), value| members.push((name, value))
    ) "," * "}")]
    Object(Vec<(String, Json)>),
    #[error("bad object, skipped to its `}`" : r"\{[^}]*\}")]
    BadObject,
}

/// A JSON string with its escapes decoded (RFC 8259, section 7).
#[peggen]
#[parse("\"" % _0 = (r#"(?:[^"\\\x00-\x1F]|\\["\\/bfnrt]|\\u[0-9a-fA-F]{4})+"# ; |body| match body { Some(body) => unescape(body), None => String::new() })? "\"")]
struct Text(String);
```

The [calculator](peggen-examples/src/calc.rs) uses precedence and left recursion and recovers from an unclosed parenthesis.

```rust
/// The README calculator: `+` and `-` bind looser than `*` and `/`; all four associate to the left.
#[peggen(root, space = r"\s*")]
#[derive(Debug, Clone, PartialEq)]
pub enum CalcEx {
    #[parse(
        _0 = (CalcEx@{Add, Sub, Mul, Div, Paren, Num} ; Box::new) "+" %
        _1 = (CalcEx@{Mul, Div, Paren, Num} ; Box::new)
    )]
    Add(Box<CalcEx>, Box<CalcEx>),
    #[parse(
        _0 = (CalcEx@{Add, Sub, Mul, Div, Paren, Num} ; Box::new) "-" %
        _1 = (CalcEx@{Mul, Div, Paren, Num} ; Box::new)
    )]
    Sub(Box<CalcEx>, Box<CalcEx>),
    #[parse(
        _0 = (CalcEx@{Mul, Div, Paren, Num} ; Box::new) "*" %
        _1 = (CalcEx@{Paren, Num} ; Box::new)
    )]
    Mul(Box<CalcEx>, Box<CalcEx>),
    #[parse(
        _0 = (CalcEx@{Mul, Div, Paren, Num} ; Box::new) "/" %
        _1 = (CalcEx@{Paren, Num} ; Box::new)
    )]
    Div(Box<CalcEx>, Box<CalcEx>),
    #[parse("(" % _0 = (CalcEx ; Box::new) ")")]
    Paren(Box<CalcEx>),
    #[error("unclosed parenthesis" : r"\([^)]*")]
    Unclosed,
    #[parse(_0 = (r"[0-9]+" ; |x: &str| x.parse::<usize>().unwrap()))]
    Num(usize),
}
```
