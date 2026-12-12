# Peggen

Peggen is an ergonomic parser generator for Rust:
- Speedy: ~10MiB/s throughput for practical languages
- Intuitive: inline into rust, no extra grammar file
- Predictable: works like DFS. throughput derivable from mental math
- Functional: left recursion, error handling, regex support, no_std

## Alternatives

peggen first, then Rust parser generators and combinator libraries by 90-day downloads on crates.io (2026-12-12). Speeds are from [Benchmarks](docs/BENCH.md).

| crate | kind | pro | con |
|---|---|---|---|
| **peggen** | PEG from annotated Rust types | Typed output; left recursion; `#[error]` recovery; `no_std`; 2× pest | Slower than ad-hoc parsers |
| **winnow** | combinators | Fast, zero-copy; good docs, tracing | Grammar is code; no left recursion or memo |
| **nom** | combinators | Mature, fast; binary, streaming | Verbose errors; no left recursion; idle since 2025-01 |
| **combine** | combinators | Any stream, partial input | Slow compiles; explicit `attempt` |
| **pest** | PEG, `.pest` file | Readable grammar; good errors | AST hand-built from `Pairs`; heavy `ParserState` runtime; no left recursion; 2–3× slower than peggen |
| **logos** | lexer derive | Very fast lexers | Lexing only |
| **tree-sitter** | LR/GLR, C runtime | Incremental; error-tolerant CST | JS grammar, C toolchain; untyped CST |
| **lalrpop** | LR(1), `build.rs` | Typed actions; left recursion; conflict reports | Slow builds; basic recovery |
| **peg** | PEG proc macro | Typed actions; memo, left recursion | Furthest-failure errors; no recovery |
| **chumsky** | combinators | Best error recovery; Pratt parsing | API churn; slow compiles |
| **pom** | PEG combinators | Tiny operator syntax | Slow; idle since 2024-03 |
| **lrpar** | Yacc LR | Reuses `.y`; automatic repair | Separate files; small community |
| **pomelo** | LALR(1) proc macro | Lemon-style, in Rust | External lexer; few users |
| **parol** | LL(k)/LALR(1) | Generated typed AST; tooling | `build.rs` setup; LL(k) has no left recursion |
| **antlr-rust** | ANTLR4 | Reuses grammars-v4 | Java tool; idle since 2022-07 |
| **plex** | lexer, LALR macros | All in macros | Few users; idle since 2024-06 |
| **rust-sitter** | tree-sitter from Rust types | Typed output; GLR recovery | C toolchain; idle since 2025-05 |
| **santiago** | Earley | Any CFG, ambiguity | O(n³) worst case; idle since 2022-05 |
| **lelwel** | LL(1) | Resilient CST for IDEs | LL(1) only; untyped CST |
| **faster-pest** | pest subset | Faster pest | Prototype; idle since 2024-05 |

## Documentation

[Architecture](docs/ARCHITECTURE.md)
- [Error Handling](docs/ERROR.md)
- [Left Recursion](docs/LEFTREC.md)
- [Prefix Reuse](docs/PREFIXREUSE.md)
- [Hot Cache](docs/HOTCACHE.md)
- [Benchmarks](docs/BENCH.md)

## Examples

JSON (RFC 8259), from `peggen-examples/src/json.rs` (`unescape` decodes the escapes; see that file):

```rust
/// A JSON text (RFC 8259): one value, with whitespace skipped around it and between its parts.
#[peggen(space = r"[ \t\n\r]*", trim = true)]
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
    #[error("bad array, skipped to its `]`" : "[" r"[^\]]*" "]")]
    BadArray,
    #[parse("{" % _0 = (
        Text ":" Json
        ; Vec::new()
        ; |members, Text(name), value| members.push((name, value))
    ) "," * "}")]
    Object(Vec<(String, Json)>),
    #[error("bad object, skipped to its `}`" : "{" r"[^}]*" "}")]
    BadObject,
}

/// A JSON string with its escapes decoded (RFC 8259, section 7).
#[peggen]
#[parse("\"" % _0 = (r#"(?:[^"\\\x00-\x1F]|\\["\\/bfnrt]|\\u[0-9a-fA-F]{4})*"# ; unescape) "\"")]
struct Text(String);
```

A calculator with precedence, left recursion and recovery from an unclosed parenthesis, from `peggen-examples/src/calc.rs`:

```rust
/// The README calculator: `+` and `-` bind looser than `*` and `/`; all four associate to the left.
#[peggen(space = r"\s*", trim = true)]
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
    #[error("unclosed parenthesis" : "(" r"[^)]*")]
    Unclosed,
    #[parse(_0 = (r"[0-9]+" ; |x: &str| x.parse::<usize>().unwrap()))]
    Num(usize),
}
```
