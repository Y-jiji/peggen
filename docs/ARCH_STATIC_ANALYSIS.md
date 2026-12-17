# Static Analysis

All static analysis is done at compile time, on the calls each variant makes before consuming input; each per-type
result is a `Match` const (`TIX`, `PARSE`, `TABLE`, `MARKS`, `NESTED`).

A unit is a variant or one item of a `*` or `+`; an item is leading if every item before it in its unit can match
nothing, as only `?`, `*` and groups of them can ([PEG](./ARCH_PEG.md)).

It computes:
- `reach(Type, mask)`: the types, each with its group, that the leading items of `Type`'s variants in `mask`, and of
  the `#[error]` variants right after each, call, directly or through other calls; at most 128 ([STK](./ARCH_STACK.md)).
- Marked variants: `#[parse]` variants that, or whose `#[error]` variants right after them, reach their own type
  ([LEFTREC](./ARCH_LEFTREC.md)).
- `direct(Type, g)`: in group `g`, marked variants come before unmarked ones, and they and the `#[error]` variants
  right after them start with a call to `Type` with group `g` or one not inside `g` ([MEMO](./ARCH_MEMO.md)).
- `lateopen`: a leading `*` or `+` puts `Open` after its first item if that item can reach a type with a marked
  variant ([RPN](./ARCH_RPN_LIST.md)).
