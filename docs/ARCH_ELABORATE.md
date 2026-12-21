# Elaboration

`#[peggen]` splits each variant into elaborated variants before it emits any code. It splits until each elaborated
variant starts, past its predicates and `_`, with a call or a terminal, so a leading `?`, `*` or `+` no longer leaves
open which item a variant starts with.

An item is leading if every item before it in its variant can match nothing. At each leading `?`, `*` or `+`, a rule
splits by `S1 … Sk`, the elaborations of its item `S`. The item of a `?`, `*` or `+` must eat input, else the macro
rejects the rule, so each `Si` eats input too:
- `(S ; f)? R` -> `(Si ; f) R` per `i` / `(S)! R`: the first `k` give `f(Some(values))`, the last `f(None)`.
- `(S ; init ; fold) sep * R` -> `(S ; init ; fold) sep +[Si] R` per `i` / `(S)! R`: the last gives `init`.
- `(S ; init ; fold) sep + R` -> the same without `(S)! R`.
- `+[Si]` matches `Si` as its first item and `S` as each later one.
- `S` splits inside `?`, `*`, `+` and brackets; an elaborated variant that lacks `S` splits again at `R`:
  `((B)? C)+ D` -> `+[(B) C] D` / `+[(B)! C] D`; `((B)? C ; f) D` -> `((B) C ; f) D` / `((B)! C ; f) D`.
- Not split: an item that is not leading, such as `R` after `(Si ; f)`.

The elaborated variants accept what the variant accepts, as PEG reads `(S)? R` as `S R / !S R` and `S* R` as
`S S* R / !S R` ([PEG](./ARCH_PEG.md)). The `(…)!` guards let at most one of `S1 … Sk` match, so
`S1 R / … / Sk R` reads as `S R`.

How the code builds them:
- `VariantInfo::numb` is the elaborated variant's place in its type's `vars`; a variant's elaborated variants stand
  together, in order, each with the variant's `name`.
- `Type@{Name}` takes every elaborated variant of `Name` (`TypeInfo::select`).
- The `Case` tag holds `numb`, and each elaborated variant has its own `Assemble` arm, which builds the variant's
  value ([RPN](../peggen-core/src/rpn.rs)).
- A taken `?` matches as a plain group; a lacked `?` or `*` matches as `(S)!` by `Matcher::look`; neither records a
  `Many` tag.
- `+[Si]` goes to `Matcher::repeat`, whose item closure matches `Si` on its first call and `S` after it; the
  assembler reads the first item with `Si`'s reader and later ones with `S`'s, and both give the same values.
- A lacked group's value comes from the reader of its `?` or `*` with a count of 0, and a taken `?`'s with a count
  of 1, so the closures keep the types the reader gives them.
- A type takes at most 128 elaborated variants.
