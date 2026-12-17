# Static Analysis

All static analysis is done at compile time, by the `analyze*` functions of `peggen-core/src/analysis.rs`, on the
calls each variant makes before consuming input; each per-type result is a `Match` const (`TIX`, `PARSE`, `TABLE`,
`MARKS`, `NESTED`, `FIRST`, `HEADS`, `READS`, `AFTER`, `GLUED`).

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
  with a marked variant ([RPN](./ARCH_RPN_LIST.md)).
- `monotone(Type, g)` (`analyzemonotone`): every call to `Type` that the leading items of `Type`'s variants in `g`,
  and of the `#[error]` variants right after each, make, directly or through calls of other types, has a group
  inside `g`; a call `Type@g` fails to compile otherwise ([VFILTER](./ARCH_VFILTER.md)).
- `FIRST` (`analyzefirstterm`): per byte, the variants whose FIRST set holds it ([FIRST](./ARCH_FIRST.md)), to a fixed
  point over every variant of the types the leading calls reach; at most 128 types.
- `HEADS` (`analyzeheads`): per variant, the group of its first item if that item calls its own type, else none.
- `READS` (`analyzereads`): per variant `w`, the variants whose first item calls their own type with a group holding
  `w`, so they read a seed of `w` in place.
- `lower(Type, g)` (`analyzelower`): the marked variants of `g` whose first item calls `Type` with a group other than
  `g`, if `Type` has no `#[error]` variant and every marked variant of `g` starts with such a call; else none
  ([VFILTER](./ARCH_VFILTER.md)).
- `AFTER` (`analyzeafter`): per byte, the variants whose items after a first call can start with it, past the skips
  right after that call, and every variant without such a call; `GLUED` (`analyzeglued`): the variants with `_`
  right after that call ([FIRST](./ARCH_FIRST.md)).
