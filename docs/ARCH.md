# Architecture

peggen parses in two stages:
- **Match** reads the text into an RPN list (reverse Polish notation) of tags
- **Assemble** reads the tags from the last and builds the value

## Match

`Matcher` matches a root type marked `#[peggen(root)]`. The macro generates
`PatternInfo::variant(m, numb)` to match one variant at the matcher's current position.

The matcher keeps six pieces of state.

- `inp` holds the input.
- `pos` is the current byte offset in `inp`.
- `rpn` holds the tags of what matched ([RPN](../peggen-core/src/rpn.rs)).
- `stk` holds active calls that grow a seed ([LEFTREC](./ARCH_LEFTREC.md)).
- `err` holds the messages on the current path ([ERROR](./ARCH_ERROR.md)).
- `neg` remembers up to 64 failed choices.

On `Failable::Pass`, `pos` is at the end of the match. On `Miss`, the enclosing operation restores its
starting position and discards the attempt's records. After `%`, a miss becomes `Esca`. If no handler
matches, `pos` stays at the original failure.

- **Terminal** `m.literal(text)` matches a literal without recording it. `m.regex(&regex)` records `Text`.
- **Space** `m.space(&regex)` matches space between elements unless joined by `_`. It records nothing
  and can miss, for example when `r" +"` requires a space.
- **Choice** `m.choose::<Type, G>()` matches `Type` with `G = ()` or `Type@{V1, V2}` with a generated
  `GroupSelector`. Both `choose` and `round` resolve the [group](./ARCH_REACH.md) at compile time.
  A fresh call tries its variants in order, records `Case`, and grows a seed
  when the group reaches its own type ([LEFTREC](./ARCH_LEFTREC.md)). A miss restores `pos` before the head skip.
- **Option** `m.maybe(|m| …)` matches `(…)?` and records `Many` of 0 or 1.
- **Repetition** `m.repeat(least, |m| m.skip(|m| …), |m| …)` matches
  `(…) sep *` or `(…) sep +` and records `Many` of the count. `skip` discards the separator's records.
  If the next item misses, the repetition ends before its separator.

### Data Structures

- **RPN List** [RPN](../peggen-core/src/rpn.rs)

### Semantics

- **Original PEG** [PEG](./ARCH_PEG.md)
- **Left Recursion** [LEFTREC](./ARCH_LEFTREC.md)
- **Variant Filter** [VFILTER](./ARCH_VFILTER.md)
- **Reach** [REACH](./ARCH_REACH.md)
- **Error recovery** [ERROR](./ARCH_ERROR.md)

### Optimizations

- **FIRST Set** [FIRST](./ARCH_FIRST.md)

For a group with multiple variants, `choose` remembers a `Miss` by group and position after the head skip.
It bypasses the cache if a growth frame starts there, since a later round can supply a different seed.
A hit restores the position before the skip. Only misses are stored, so no tags or messages need replay.

## Assemble

`Assemble::assemble` reads a `Case` through the `Assembler` trait, then reads that variant's elements in reverse order.
Parsing uses [`RPNReader<Tag>`](../peggen-core/src/rpn.rs), which already holds borrowed text.
With the `fuzz` feature, [`Generator`](../peggen-core/src/fuzz.rs) uses `Vec<Record>` and stores byte offsets
while the input grows. Assembly resolves them to slices once the string is complete.
- **Terminal** a regex gives its text; a literal gives its own text at a rule's top, and nothing inside a group
- **Choice** a call assembles its type
- **Group** `(… ; f)` calls `f` with the group's values
- **Option** `(… ; f)?` reads `Many`, then calls `f` with `None` or `Some` of the item's values
- **Repetition** `(… ; init ; fold) sep *` reads `Many` of `n`, then folds the `n` items, first to last, into
  `init`; `sep` left no record

With `extra = T`, each closure gets the extra value after its values. Assembly runs once after a
complete match, a successful recovery or a complete generation.
