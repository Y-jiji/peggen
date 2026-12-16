# Architecture

We implement parsing in two stages: 
- **Match** Parse text into PPN (Polish prefix notation)
- **Assemble** Parse PPN into AST

## Match

`Matcher` tracks the current progress of match stage. 
It implements the semantics of the **operators** a **variant** can use. 
Each variant is a sequence of combinations of terminal / repetition / choice / commit. 

Matcher contains private fields: 
- `inp`: input str
- `pos`: next to read from input str
- `err`: error messages
- `ppn`: PPN stored using TTLL
- `stk`: call stack representing `(pos, err, ppn)` snapshots
- `mem`: memorization

Matcher `m` public methods (for **operators**): 
- **Terminal** `TERM` -> Regex `m.regex(&regex)?` / Literal `m.literal(&str)?` / Space `m.skip(&regex)?`
- **Repetition** `REP SEP "+"` -> `m.repeat(min, max, |m| m.regex(SEP), |m| { TRANSLATE(REP) })?`
- **Choice** `Type@{V1, V2}` -> `m.choose::<Type, V1 | V2>()?`
- **Commit** `BEFORE "%" AFTER` -> `TRANSLATE(BEFORE) if ISERR(TRANSLATE(AFTER)) { for R in RECOVER { if MATCH(R) { m.err(...); break } } } else { OK }`

Matcher `m` private methods:
- **Snapshot** `m.snapshot()` (get `(pos, err, ppn)` checkpoints) 
- **Rollback** `m.rollback(pos, err, ppn)` (take checkpoints of pos, err, ppn, go back to that state)

### Data Structures

- **Time Travel Linked List** [TTLL](./ARCH_UNDO_LINKEDLIST.md)
- **Call Stack** [STK](./ARCH_STACK.md)

### Semantics

- **Original PEG** [PEG](./ARCH_PEG.md)
- **Left Recursion** [LEFTREC](./ARCH_LEFTREC.md)
- **Variant Filter** [VFILTER](./ARCH_VFILTER.md)
- **Error Recovery** [ERROR](./ARCH_ERROR.md)

### Optimizations

- **Memorization** [MEMO](./ARCH_MEMO.md)

## Assemble

`Assembler` takes a PPN iterator from `Matcher`. 

- **Terminal** `TERM := "(" REGEX / LITERAL ";" CLOSURE ")" / REGEX / LITERAL` call `CLOSURE` to process the matched string or directly take the str with input lifetime. 
- **Repetition** `REP := "(" PAT ";" INIT ";" FOLD ")"` call `INIT` and then `FOLD` assembled `PAT` repeatedly. 
- **Choice** Assemble `Type` using its sequence recursively. 
- **Commit** This is a no-op in assemble stage. It only provides a sense of "what is an error".
