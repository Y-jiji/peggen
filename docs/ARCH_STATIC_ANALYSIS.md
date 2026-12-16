# Static Analysis

All static analysis is done at compile time.

An item of a variant is leading if every item before it can match nothing. Only `?`, `*` and groups of such items
can match nothing: no terminal and no callable type matches the empty string ([PEG](./ARCH_PEG.md)).

It computes:
- `reach::<Type>(mask)` ([STK](./ARCH_STACK.md)): the calls that the leading items of `Type`'s variants in `mask`,
  and of the `#[error]` variants right after each, make before consuming input, each with its own group, directly
  or through other calls.
- The marked variants ([LEFTREC](./ARCH_LEFTREC.md)): those that reach their own type at the same position.
- `direct` ([MEMO](./ARCH_MEMO.md)): every marked variant's first item is a call to its own type, and every marked
  variant comes before every unmarked one.
- Where a leading `*` or `+` puts `Open` ([RPN](./ARCH_RPN_LIST.md)): first if its item cannot reach, before
  consuming input, a type with a marked variant; else right after its first item.
