# Static Analysis

All static analysis is done at compile time, by the `analyze*` functions of `peggen-core/src/analysis.rs`, on the
calls each variant makes before consuming input; each per-type result is a `Match` const (`TIX`, `PARSE`, `TABLE`,
`MARKS`, `NESTED`, `FIRST`).

A unit is a variant or one item of a `*` or `+`; an item is leading if every item before it in its unit can match
nothing, as only `?`, `*` and groups of them can ([PEG](./ARCH_PEG.md)).

It computes:
- `reach(Type, mask)` (`analyzefirstnont`): the types, each with its group, that the leading items of `Type`'s
  variants in `mask`, and of the `#[error]` variants right after each, call, directly or through other calls; at most
  128 ([STK](./ARCH_STACK.md)).
- Marked variants: `#[parse]` variants that, or whose `#[error]` variants right after them, reach their own type
  ([LEFTREC](./ARCH_LEFTREC.md)).
- `direct(Type, g)` (`analyzedirect`): in group `g`, marked variants come before unmarked ones, and they and the
  `#[error]` variants right after them start with a call to `Type` with group `g` or one not inside `g`
  ([MEMO](./ARCH_MEMO.md)).
- `lateopen` (`analyzelateopen`): a leading `*` or `+` puts `Open` after its first item if that item can reach a type
  with a marked variant ([RPN](../peggen-core/src/rpn.rs)).
- `monotone(Type, g)` (`analyzemonotone`): every call to `Type` that the leading items of `Type`'s variants in `g`,
  and of the `#[error]` variants right after each, make, directly or through calls of other types, has a group
  inside `g`; a call `Type@g` fails to compile otherwise ([VFILTER](./ARCH_VFILTER.md)).
- `FIRST` (`analyzefirstterm`): per byte, the variants whose FIRST set holds it ([FIRST](./ARCH_FIRST.md)), to a fixed
  point over every variant of the types the leading calls reach; at most 128 types.
