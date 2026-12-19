# Elaboration

`#[peggen]` splits each variant into pieces before any analysis, so a leading `?` or `*` no longer leaves open
which item a variant starts with.

At each leading ([STATIC](./ARCH_STATIC_ANALYSIS.md)) `?` or `*` before `%` whose items cannot match nothing, a rule
splits in two:
- `(S ; f)? R` -> `(S ; f) R` / `(S)! R`: the first piece gives `f(Some(values))`, the second `f(None)`.
- `(S ; init ; fold) sep * R` -> `(S ; init ; fold) sep + R` / `(S)! R`: the second gives `init`.
- The first piece of a `?` splits again at the leading items of `S`, the second at those of `R`:
  `(A)? (B)? C` -> `A (B)? C` / `(A)! B C` / `(A)! (B)! C`.
- Not split: `+`; a `?` or `*` whose items can match nothing; items after `%`, where a mismatch is a failure.

The pieces accept what the rule accepts, as PEG reads `(S)? R` as `S R / !S R` ([PEG](./ARCH_PEG.md)). `S` keeps its
brackets, so a `%` inside it covers only the items after it there, and its failure escalates through `(S)!` as
through `(S)?` ([ERROR](./ARCH_ERROR.md)).

- `VIx` numbers pieces; a variant's pieces stand together, in order, each named after it.
- `Type@{Name}` holds every piece of `Name`.
- The `Case` tag holds the piece, whose own `Assemble` arm builds the variant ([RPN](./ARCH_RPN_LIST.md)).
- A lacked group's value comes from the reader of its `?` or `*` with a count of 0, and a taken `?`'s with a count
  of 1, so the closures keep the types the reader gives them.
- A variant's `#[error]` variants stand after its last piece, and a failure in any piece tries them
  ([ERROR](./ARCH_ERROR.md)); `TypeAnalysis::piece` holds each piece but the first of each variant.
- A type takes at most 128 pieces.
- A piece that takes `S` starts with `S`'s first item, so it may start with a call; one that lacks `S` starts with
  `(S)!`, so it starts with none ([STATIC](./ARCH_STATIC_ANALYSIS.md)).
