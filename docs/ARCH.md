# Architecture

peggen parses in two stages:
- **Match** reads the text into an RPN list (reverse Polish notation) of tags
- **Assemble** reads the tags from the last and builds the value

## Match

`Matcher` holds the match stage. A type's `Match::INFO` (`TypeInfo`) holds its elaborated variants
([ELABORATE](./ARCH_ELABORATE.md)), and each `VariantInfo::func` matches one with the methods below.

Matcher contains private fields:
- `inp`: the input
- `pos`: the next byte to read
- `rpn`: the tags of what matched ([RPN](../peggen-core/src/rpn.rs))

Matcher `m` public methods (for **operators**); each but `skip` gives `Failable::Pass` or `Failable::Miss`, and on
`Miss` it leaves `pos` and `rpn` as they were:
- **Terminal** literal `"…"` -> `m.literal(&str)`, which records nothing / regex `r"…"` -> `m.regex(&regex)`, which
  records `Text`
- **Space** between two elements, unless `_` -> `m.skip(&regex)`
- **Choice** `Type` / `Type@{V1, V2}` -> `m.choose(&group)`: tries the group's elaborated variants in order; records
  `Case`
- **Option** `(…)?` -> `m.maybe(|m| …)`; records `Many` of 0 or 1
- **Repetition** `(…) sep *` / `(…) sep +` -> `m.repeat(least, |m| sep, |m| item)`; records `Many` of the count
- **Predicate** `(…)&` / `(…)!` -> `m.look(want, |m| …)`; records nothing

### Data Structures

- **RPN List** [RPN](../peggen-core/src/rpn.rs)

### Semantics

- **Original PEG** [PEG](./ARCH_PEG.md)
- **Elaboration** [ELABORATE](./ARCH_ELABORATE.md)

Not built yet; each gets its doc when it is: left recursion with variant groups, commit `%` with `#[error]`
recovery, memorization, and FIRST sets.

## Assemble

`Assembler` reads the tags from the last ([RPN](../peggen-core/src/rpn.rs)). A type's `Assemble::assemble` reads a
`Case`, then the arm of that elaborated variant reads the variant's elements from the last:
- **Terminal** a regex gives its text; a literal gives nothing
- **Choice** a call assembles its type
- **Group** `(… ; f)` calls `f` with the group's values
- **Option** `(… ; f)?` reads `Many`, then calls `f` with `None` or `Some` of the item's values
- **Repetition** `(… ; init ; fold) sep *` reads `Many` of `n`, then folds the `n` items, first to last, into
  `init`; `sep`'s values are dropped
- **Predicate** reads nothing

With `extra = T`, each closure gets the extra value after its values.
