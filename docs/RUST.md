# Rust Grammar

`peggen-examples/src/rust.rs` (peggen) and `peggen-examples/src/rust.pest` (pest) recognize Rust source files, after the grammar summary of the Rust Reference: the lexer and the syntax, with attribute inputs and macro bodies as token trees. Each production keeps its Reference name. A type's comment in `rust.rs`, and a `rewrite:` comment in `rust.pest`, says where it departs from the Reference.

`peggen-examples/ident.py` prints the regex of `NonKeywordIdentifier`.

## Checks

Over the 6436 `.rs` files of a cargo registry, 106 MB:

- syn reads 6435 files, and both grammars read 6430 of them. The other 5 use unstable features: `default fn` (specialization) in ahash and smallvec, and `type` in an `extern` block (extern types) in getrandom.
- 12870 mutants of each kind, each a file with one edit. Both grammars agree on every mutant except 32, each with `:::`.
- Both grammars also read the one file syn rejects, fxhash 0.2.1 `lib.rs`: its trait method `fn hash_word(&mut self, Self);` has a parameter with no pattern, as the 2015 edition allows.

| edit | syn rejects | pest accepts | peggen accepts | syn accepts | pest rejects | peggen rejects |
|---|---|---|---|---|---|---|
| drop a punctuation | 8392 | 16 | 16 | 4478 | 13 | 13 |
| drop a word | 4940 | 116 | 116 | 7930 | 28 | 28 |
| double a punctuation | 8079 | 251 | 283 | 4791 | 24 | 24 |

Throughput over the 6431 files both grammars read, on one thread pinned to one core (`taskset -c 2`), best of 3 runs:

| parser | MB/s |
|---|---|
| peggen | 8.9 |
| pest | 3.9 |

`cargo test -p peggen-examples rust::` runs both checks on a sample. `rust::profile::benchmark` checks every file and prints throughput.

## Changes from the Reference

### Both grammars

- The character productions (`CHAR`, `ASCII`, `XID_Start`, the digits, the string contents and the like) are parts of regexes in peggen, and built-in rules in pest.
- Attribute inputs and `asm!` operands are token trees, so the built-in attribute grammars (`MetaItem`, `CfgAttribute`, `InlineAttribute` and the like) and the `asm!` grammar (`AsmArgs` and the like) have no rule.
- `RESERVED_TOKEN` and its parts have no rule.
- Doc comments are comments, so a doc comment where no attribute may stand is read, as in `x /// doc` before `}`.
- `OperatorExpression` and the range and postfix expressions:
  - in peggen, variants of `Expression`, each with a left operand that is a group of the variants that bind tighter;
  - in pest, precedence levels: `Expression`, `ExpressionRange`, `ExpressionBinary`, `ExpressionUnary`.
- The binary operators share one precedence level, as accepting a text needs no order among them. So `a == b == c` and `x as T < y` are read.
- A block-like expression ends its statement or match arm unless `.` or `?` follows, as rustc reads it and the Reference says in prose.
- `GenericArg` tries the binding and the bounds before `Type`.
- `gen` and `try` are identifiers, as in editions before 2024 and 2018.

### Read by both grammars, as the Reference allows, and rejected by syn

- `Vec::()`: `GenericArgs` has a parenthesized form.
- `fn f(count:: usize)` and `fn f(&&mut self)`: a `FunctionParam` may be a `Type`.
- `use a::{::b, c::{}}`.
- `x..y = z`: `..` binds tighter than `=`.

### Read by syn and rejected by both grammars

- A `macro_rules!` arm with `>` or `=` for `=>`, and `;;` between arms: syn keeps `macro_rules!` bodies as token trees.
- `#[unsafe()]`: `Attr` needs a path inside `unsafe(…)`.
- `5e--324`: an exponent needs a digit, and a suffix may not start with `e`.
- `default fn` and `type` in an `extern` block, as above.

### peggen only

- A raw string takes at most 6 `#`, as a regex cannot count them back.
- Block comments nest at most 2 deep.
- A keyword ends at an ASCII word boundary, so `x asé` reads as `x as é`.
- `LIFETIME_OR_LABEL` has no check that no `'` follows, so in `break 'a'` the label takes `'a`, and the `'` after it fails.
- `#!` alone on its line is no shebang, as `SHEBANG` looks for the `[` of an inner attribute past spaces and tabs only.
- `T:::U` in generic arguments reads as the bound `T: ::U`, as peggen has no token for a lone `:`.
- `GenericArgsBounds` needs a bound, so `I<Item: >` fails, and `S::Ok` stays a type.
- `1.` takes no range or postfix after it, so `1. ..2` and `1. .foo()` fail; this keeps `1...2` failing.

### pest only

- Outer attributes stand only before the prefix operators, so `-#[a] x` fails.
