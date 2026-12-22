# Architecture

peggen parses in two stages:
- **Match** reads the text into an RPN list (reverse Polish notation) of tags
- **Assemble** reads the tags from the last and builds the value

## Match

`Matcher` holds the match stage. A type's `Match::INFO` points at its static `TypeInfo`, which holds its variants,
and each `VariantInfo::func` matches one with the methods below.

Matcher contains private fields:
- `inp`: the input
- `pos`: the next byte to read
- `rpn`: the tags of what matched ([RPN](../peggen-core/src/rpn.rs))

Matcher `m` public methods (for **operators**); each gives `Failable::Pass` or `Failable::Miss`, and on `Miss` it
leaves `pos` and `rpn` as they were:
- **Terminal** literal `"…"` -> `m.literal(&str)`, which records nothing / regex `r"…"` -> `m.regex(&regex)`, which
  records `Text`
- **Space** between two elements, unless `_` -> `m.space(&regex)`, which records nothing; it misses where `regex`
  can't match, not even the empty string, as `r" +"` before a byte that is not a space
- **Choice** `Type` / `Type@{V1, V2}` -> `m.choose(&group)`: tries the group's variants in order; records
  `Case`
- **Option** `(…)?` -> `m.maybe(|m| …)`; records `Many` of 0 or 1
- **Repetition** `(…) sep *` / `(…) sep +` -> `m.repeat(least, |m| m.skip(|m| sep), |m| item)`; records `Many` of
  the count; `skip` keeps no record of `sep`

### Data Structures

- **RPN List** [RPN](../peggen-core/src/rpn.rs)

### Semantics

- **Original PEG** [PEG](./ARCH_PEG.md)
- **Reach** [REACH](./ARCH_REACH.md)

Not built yet; each gets its doc when it is: left recursion with variant groups, commit `%` with `#[error]`
recovery, memorization, and FIRST sets.

## Assemble

`Assembler` reads the tags from the last ([RPN](../peggen-core/src/rpn.rs)). A type's `Assemble::assemble` reads a
`Case`, then the arm of that variant reads its elements from the last:
- **Terminal** a regex gives its text; a literal gives nothing
- **Choice** a call assembles its type
- **Group** `(… ; f)` calls `f` with the group's values
- **Option** `(… ; f)?` reads `Many`, then calls `f` with `None` or `Some` of the item's values
- **Repetition** `(… ; init ; fold) sep *` reads `Many` of `n`, then folds the `n` items, first to last, into
  `init`; `sep` left no record

With `extra = T`, each closure gets the extra value after its values.
