# Static Analysis

All static analysis is done at compile time.

A unit is a variant or one item of a `*` or `+`. An item is leading if every item before it in its unit can match
nothing. Only `?`, `*` and groups of such items can match nothing: no terminal and no callable type matches the empty string ([PEG](./ARCH_PEG.md)).

It computes:
- `reach::<Type>(mask)` ([STK](./ARCH_STACK.md)): the calls that the leading items of `Type`'s variants in `mask`,
  and of the `#[error]` variants right after each, make before consuming input, each with its own group, directly
  or through other calls.
- The marked variants ([LEFTREC](./ARCH_LEFTREC.md)): the `#[parse]` variants that, or whose `#[error]` variants
  right after them, reach their own type at the same position.
- `direct` for a group `g` ([MEMO](./ARCH_MEMO.md)): every marked variant in `g` comes before every unmarked one in
  `g`; it and each `#[error]` variant right after it have as first item a call to their own type with a group `h`
  that is `g` or not inside `g`, so the call reads the seed or mismatches: a smaller `h` starts its own growth.
- Where a leading `*` or `+` puts `Open` ([RPN](./ARCH_RPN_LIST.md)): first if its item cannot reach, before
  consuming input, a type with a marked variant; else right after its first item.

A type may reach at most 128 types before consuming input, as it may have at most 128 variants.
