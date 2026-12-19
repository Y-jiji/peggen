# Architecture

We implement parsing in two stages: 
- **Match** Parse text into RPN (reverse Polish notation)
- **Assemble** Parse RPN into AST

## Match

`Matcher` tracks the current progress of match stage. 
It implements the semantics of the **operators** a **variant** can use. 
Each variant is a sequence of combinations of terminal / repetition / predicate / choice / commit. 

Matcher contains private fields: 
- `inp`: input str
- `pos`: next to read from input str
- `err`: error messages
- `rpn`: RPN stored using the RPN list
- `ckp`: where the next tag goes in `rpn`
- `stk`: call stack representing `(pos, err, rpn)` snapshots
- `mem`: memorization
- `hit`: whether a memo hit left a tag for `Matcher::end` to replay
- `spc`: the last `skip`, its regex, start and end: a `skip` of that regex from that start ends there again
- `org`: the start of the innermost running call with no stack entry ([STK](./ARCH_STACK.md))
- `rpl`: what each `Tail` and `Grow` tag replays; the tag holds its place here ([RPN](./ARCH_RPN_LIST.md))

Matcher `m` public methods (for **operators**): 
- **Terminal** `TERM` -> Regex `m.regex(&regex)?` / Literal `m.literal(&str)?` / Space `m.skip(&regex)?`
- **Repetition** `REP SEP "+"` -> `m.repeat(min, max, |m| m.regex(SEP), |m| { TRANSLATE(REP) }, layout)?` /
  Option `(REP)?` -> `m.maybe(|m| { TRANSLATE(REP) }, lead)?`; a leading one's count -> `m.many(count)` at its unit's end
- **Choice** `Type@{V1, V2}` -> `m.choose::<Type, V1 | V2>()?`
- **Predicate** `(REP)&` / `(REP)!` -> `m.look(|m| { TRANSLATE(REP) }, true / false)?`
- **Commit** `BEFORE "%" AFTER` -> `TRANSLATE(BEFORE)`, then `TRANSLATE(AFTER)` with `Mismatch` as `Failure`; a `%`
  inside `( … )` splits only the items inside those brackets

Matcher `m` private methods:
- **Snapshot** `m.snapshot()` (get `(pos, err, rpn)` checkpoints) 
- **Rollback** `m.rollback(pos, err, rpn)` (take checkpoints of pos, err, rpn, go back to that state)
- **Grow** `m.grow::<Type, Group>(start, seed, rounds)` (replay a stored growth)

### Data Structures

- **RPN List** [RPN](./ARCH_RPN_LIST.md)
- **Call Stack** [STK](./ARCH_STACK.md)

### Semantics

- **Original PEG** [PEG](./ARCH_PEG.md)
- **Elaboration** [ELABORATE](./ARCH_ELABORATE.md)
- **Static Analysis** [STATIC](./ARCH_STATIC_ANALYSIS.md)
- **Left Recursion** [LEFTREC](./ARCH_LEFTREC.md)
- **Variant Filter** [VFILTER](./ARCH_VFILTER.md)
- **Error Recovery** [ERROR](./ARCH_ERROR.md)

### Optimizations

- **Memorization** [MEMO](./ARCH_MEMO.md)
- **FIRST Set** [FIRST](./ARCH_FIRST.md)

## Assemble

`Assembler` reads the RPN from its last tag ([RPN](./ARCH_RPN_LIST.md)).

- **Terminal** `TERM := "(" REGEX / LITERAL ";" CLOSURE ")" / REGEX / LITERAL` call `CLOSURE` to process the matched string or directly take the str with input lifetime. 
- **Repetition** `REP := "(" PAT ";" INIT ";" FOLD ")"` call `INIT` and then `FOLD` assembled `PAT` repeatedly. 
- **Choice** Assemble `Type` using its sequence recursively. 
- **Commit** This is a no-op in assemble stage. It only provides a sense of "what is an error".
- **Predicate** A no-op in assemble stage: it leaves no tag.
