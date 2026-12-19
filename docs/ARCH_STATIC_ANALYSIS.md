# Static Analysis

`#[peggen]` declares only what it alone knows: per type, `MatchType` (`TYPEPATH`, `SPACETRIM`, `NULLABLE`, and
`TYPENODE`, a `static` of those and every variant's rule); per variant, `MatchVariant::RULE` (its name, whether it is
`#[error]`, and the calls it makes before consuming input). Core derives the rest at compile time, by the `analyze*`
functions of `peggen-core/src/grammar.rs`, into the consts of `MatchGroup<g>`, which every type implements and none
overrides: per type, `TYPEANALYSIS` (`TypeAnalysis`); per call `Type@g`, `GROUP`, `LEFTREC`, `GROWTH`
(`GroupGrowth`) and `LATEOPEN`.

A unit is a variant or one item of a `*` or `+`; an item is leading if every item before it in its unit can match
nothing, as only `?`, `*`, `&`, `!` and groups of them can ([PEG](./ARCH_PEG.md)). A call inside a leading predicate
runs at the unit's start, so it is a leading call; a variant whose first item is a predicate does not start with a
call.

Every fact is per piece ([ELABORATE](./ARCH_ELABORATE.md)); the `#[error]` variants right after a variant are those
after its last piece.

It computes:
- `reach(Type, mask)` (`analyzefirstnont`, `TypeAnalysis::reach`): the types, each with its group, that the leading
  items of `Type`'s variants in `mask`, and of the `#[error]` variants right after each, call, directly or through other
  calls; at most 128 ([STK](./ARCH_STACK.md)).
- Marked variants (`TypeAnalysis::loops` if any; those of a group `g`, by one walk per variant of `g`, `analyzeleftrec`,
  `GroupGrowth::keep`, and `LEFTREC` if any): `#[parse]` variants that, or whose `#[error]` variants right after them,
  reach their own type ([LEFTREC](./ARCH_LEFTREC.md)).
- `direct(Type, g)` (`analyzedirect`, `GroupGrowth::line`): in group `g`, marked variants come before unmarked ones, and
  they and the `#[error]` variants right after them start with a call to `Type` with group `g` or one not inside `g`
  ([MEMO](./ARCH_MEMO.md)).
- `lateopen` (`analyzelateopen`, `LATEOPEN` per call of the item): a leading `*` or `+` puts `Open` after its first item
  if that item can reach a type with a marked variant ([RPN](./ARCH_RPN_LIST.md)).
- `monotone(Type, g)` (`analyzemonotone`, checked by `GROUP`): every call to `Type` that the leading items of `Type`'s
  variants in `g`, and of the `#[error]` variants right after each, make, directly or through calls of other types, has
  a group inside `g`; a call `Type@g` fails to compile otherwise ([VFILTER](./ARCH_VFILTER.md)).
- `TypeAnalysis::first` (`analyzefirstterm`): per byte, the variants whose FIRST set holds it
  ([FIRST](./ARCH_FIRST.md)), to a fixed point over every variant of the types the leading calls reach; at most 128
  types.
- `TypeAnalysis::heads` (`analyzeselfcall`): per variant, the group of its first item if that item calls its own type,
  else none.
- `TypeAnalysis::reads` (`analyzereaders`): per variant `w`, the variants whose first item calls their own type with a
  group holding `w`, so they read a seed of `w` in place.
- `lower(Type, g)` (`analyzelower`, `GroupGrowth::skip`): the marked variants of `g` whose first item calls `Type` with
  a group other than `g`, if `Type` has no `#[error]` variant and every marked variant of `g` starts with such a call;
  else none ([VFILTER](./ARCH_VFILTER.md)).
- `TypeAnalysis::after` (`analyzerest`): per byte, the variants whose items after a first call can start with it, past
  the skips right after that call, and every variant without such a call; `TypeAnalysis::glued` (`analyzenoskip`): the
  variants with `_` right after that call ([FIRST](./ARCH_FIRST.md)).
