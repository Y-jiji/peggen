# Architecture

peggen parses in two stages:
- **Match** reads the text into an RPN list (reverse Polish notation) of tags
- **Assemble** reads the tags from the last and builds the value

## Match

`Matcher` matches a root type marked `#[peggen(root)]`. The macro generates
`PatternInfo::variant(m, pos, numb)` to match one variant starting at byte `pos`.

The matcher keeps four pieces of state.

- `inp` holds the input.
- `rpn` holds the tags of what matched ([RPN](../peggen-core/src/rpn.rs)).
- `stk` holds active calls that grow a seed ([LEFTREC](./ARCH_LEFTREC.md)).
- `err` holds the messages on the current path ([ERROR](./ARCH_ERROR.md)).

Each operation takes an absolute byte offset `pos`. On success, `Failable::Pass(end)` gives the next byte
to read. A match that consumes nothing returns `Pass(pos)`. On failure, `Failable::Miss(pos)` gives the
operation's starting offset and the operation discards its records. After a commit point `%`, a missed
element gives `Failable::Esca(at)` with the offset where it failed. A nested escalation propagates until
a variant's `#[error]` rule matches or the root returns it.

- **Terminal** `m.literal(pos, text)` matches a literal without recording it. `m.regex(pos, &regex)` records `Text`.
- **Space** `m.space(pos, &regex)` matches space between elements unless joined by `_`. It records nothing
  and can miss, for example when `r" +"` requires a space.
- **Choice** `m.choose::<Type>(pos, slot)` matches `Type` or `Type@{V1, V2}`. The `slot` selects a group
  ([REACH](./ARCH_REACH.md)). A fresh call tries its variants in order, records `Case`, and grows a seed
  when the group reaches its own type ([LEFTREC](./ARCH_LEFTREC.md)). A miss returns the offset before
  the head skip.
- **Option** `m.maybe(pos, |m, pos| …)` matches `(…)?` and records `Many` of 0 or 1.
- **Repetition** `m.repeat(pos, least, |m, pos| m.skip(pos, |m, pos| …), |m, pos| …)` matches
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

Memorization remains unimplemented.

## Assemble

`Assembler` reads the tags from the last ([RPN](../peggen-core/src/rpn.rs)). A type's `Assemble::assemble` reads a
`Case`, then the arm of that variant reads its elements from the last:
- **Terminal** a regex gives its text; a literal gives its own text at a rule's top, and nothing inside a group
- **Choice** a call assembles its type
- **Group** `(… ; f)` calls `f` with the group's values
- **Option** `(… ; f)?` reads `Many`, then calls `f` with `None` or `Some` of the item's values
- **Repetition** `(… ; init ; fold) sep *` reads `Many` of `n`, then folds the `n` items, first to last, into
  `init`; `sep` left no record

With `extra = T`, each closure gets the extra value after its values. Assembly runs only after a
complete match, including any successful recovery.
