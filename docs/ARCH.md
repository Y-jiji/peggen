# Architecture

We implement parsing in two stages: 
- **Match** Parse text into RPN (reverse Polish notation)
- **Assemble** Parse RPN into AST

## Match

`Matcher` tracks the current progress of match stage. 
It implements the semantics of the **operators** a **variant** can use. 
Each variant is a sequence of combinations of terminal / repetition / choice / commit. 

Matcher contains private fields: 
- `inp`: input str
- `pos`: next to read from input str
- `err`: error messages
- `rpn`: RPN stored using the RPN list
- `stk`: call stack representing `(pos, err, rpn)` snapshots
- `mem`: memorization

Matcher `m` public methods (for **operators**): 
- **Terminal** `TERM` -> Regex `m.regex(&regex)?` / Literal `m.literal(&str)?` / Space `m.skip(&regex)?`
- **Repetition** `REP SEP "+"` -> `m.repeat(min, max, |m| m.regex(SEP), |m| { TRANSLATE(REP) }, layout)`; `(REP)?`
  -> `m.maybe(|m| { TRANSLATE(REP) }, lead)`; a leading one's count goes to `m.many(count)` at its unit's end
- **Choice** `Type@{V1, V2}` -> `m.choose::<Type, V1 | V2>()?`
- **Commit** `BEFORE "%" AFTER` -> `TRANSLATE(BEFORE)`, then `TRANSLATE(AFTER)` with `Mismatch` turned into
  `Failure`; `choose` recovers a `Failure` with `#[error]` variants ([ERROR](./ARCH_ERROR.md))

Matcher `m` private methods:
- **Snapshot** `m.snapshot()` (get `(pos, err, rpn)` checkpoints) 
- **Rollback** `m.rollback(pos, err, rpn)` (take checkpoints of pos, err, rpn, go back to that state)
- **Grow** `m.grow::<Type, Group>(start, seed, rounds)` (seed `Type` at `start`, run `rounds` grow rounds; the
  `Grow` tag holds it for `Matcher::end`)

### Tags

The RPN list holds tags in reverse Polish notation: a node's tag follows its children's tags.
- `Text(str)`: a regex's match.
- `Case(VIx)`: after the tags of the variant's items.
- `Many(n)`: after a repetition's `n` items, or after a `?`'s 0 or 1 item.
- `Open`: before a `*` or `+`'s items, which it lists last to first ([RPN](./ARCH_RPN_LIST.md)).
- `Hole`, `Tail`, `Grow`: memo hits, which `Matcher::end` replays ([MEMO](./ARCH_MEMO.md)).

A unit is a variant or one item of a `*` or `+`; an item is leading if every item before it in its unit can match
nothing ([STATIC](./ARCH_STATIC_ANALYSIS.md)):
- A leading `?` or `*` that matches nothing pushes nothing; the `Many` tags of the leading `?`, `*` and `+` go at
  the unit's end, in item order: right before the `Case` tag, or at the end of the item.
- A leading `*` or `+` puts `Open` first if its item cannot read a seed, else right after its first item.
So nothing is pushed before a seed read ([LEFTREC](./ARCH_LEFTREC.md)).

### Data Structures

- **RPN List** [RPN](./ARCH_RPN_LIST.md)
- **Call Stack** [STK](./ARCH_STACK.md)

### Semantics

- **Original PEG** [PEG](./ARCH_PEG.md)
- **Static Analysis** [STATIC](./ARCH_STATIC_ANALYSIS.md)
- **Left Recursion** [LEFTREC](./ARCH_LEFTREC.md)
- **Variant Filter** [VFILTER](./ARCH_VFILTER.md)
- **Error Recovery** [ERROR](./ARCH_ERROR.md)

### Optimizations

- **Memorization** [MEMO](./ARCH_MEMO.md)

## Assemble

`Assembler` reads the RPN from its last tag: a node's tag, then its children last to first; a unit's leading `Many`
tags first, after its `Case` tag if a variant; a repetition's `Many(n)`, then its items first to last, then `Open`.

- **Terminal** `TERM := "(" REGEX / LITERAL ";" CLOSURE ")" / REGEX / LITERAL` call `CLOSURE` to process the matched string or directly take the str with input lifetime. 
- **Repetition** `REP := "(" PAT ";" INIT ";" FOLD ")"` call `INIT` and then `FOLD` assembled `PAT` repeatedly.
  A leading one whose `Open` follows its first item gives that item last: the assembler holds the others until it.
- **Choice** Assemble `Type` using its sequence recursively. 
- **Commit** This is a no-op in assemble stage. It only provides a sense of "what is an error".
