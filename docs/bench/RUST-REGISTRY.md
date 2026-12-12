# rust registry

`peggen-bench/src/bin/rustpeggen/grammar.rs` (peggen) and `peggen-bench/src/bin/rustpest/rust.pest` (pest) recognize Rust source files, after the grammar summary of the Rust Reference: the lexer and the syntax, with attribute inputs and macro bodies as token trees. Each production keeps its Reference name. A type's comment in `grammar.rs`, and a `rewrite:` comment in `rust.pest`, says where it departs from the Reference. `peggen-bench/ident.py` prints the regex of `NonKeywordIdentifier`.

The workload is every UTF-8 `.rs` file of a cargo registry: 6787 files. Each implementation reads each file 3 times; the fastest run counts, over the files it accepts.

## Results

    taskset -c 2 target/release/peggen-bench rust peggen:pest registry
    taskset -c 2 target/release/peggen-bench rust peggen:syn registry

Machine: Intel Core i7-14700HX, Linux 7.2.6-arch2-1, rustc 1.102.0-nightly (5f4effd57 2026-11-13), 2026-12-12.

| comparison | impl | files | accepted | MB | MB/s |
|---|---|---|---|---|---|
| peggen:pest | peggen | 6787 | 6780 | 109.8 | 8.5 |
| peggen:pest | pest | 6787 | 6780 | 109.8 | 4.0 |
| peggen:syn | peggen | 6787 | 6780 | 109.8 | 8.6 |
| peggen:syn | syn | 6787 | 6786 | 109.8 | 25.3 |

- peggen reads 2.14x as fast as pest on the 6780 files both accept; they accept the same files.
- peggen reads 0.34x as fast as syn on the 6779 files both accept; they disagree on 8 files. `<registry>` is `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f`.
  - 7 use unstable features, which syn reads and the Reference has no production for: `default fn` (specialization) in `ahash-0.8.12`, `0.8.15`, `0.8.16`, `0.8.17` `src/specialize.rs` and `smallvec-1.16.1`, `1.16.6` `src/specialization.rs`, and `type` in an `extern` block (extern types) in `getrandom-0.2.17/src/js.rs`. peggen rejects them.
  - `fxhash-0.2.1/lib.rs`: its trait method `fn hash_word(&mut self, Self);` has a parameter with no pattern, as the 2015 edition allows. peggen accepts it; syn rejects it.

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
