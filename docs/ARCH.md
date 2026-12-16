# Architecture

We implement parsing in two stages: 
- **Match** Parse text into PPN (Polish prefix notation)
- **Assemble** Parse PPN into AST

## Match

`Matcher` tracks the current progress of match stage. 
It implements the semantics of the **operators** a **variant** can use. 
Each variant is a sequence of combinations of terminal / repetition / choice / commit. 

- **Terminal** `TERM` -> Regex `m.regex(&regex)?` / Literal `m.literal(&str)?` / Space `m.skip(&regex)?`
- **Repetition** `REP SEP "+"` -> `m.repeat(min, max, |m| m.regex(SEP), |m| { TRANSLATE(REP) })?`
- **Choice** `Type@{V1, V2}` -> `m.choose::<Type, V1 | V2>()?`
- **Commit** `BEFORE "%" AFTER` -> `TRANSLATE(BEFORE) if ISERR(TRANSLATE(AFTER)) { RECOVER } else { OK }`

## Assemble

`Assembler` stores prefix code from `Matcher`. 

- **Terminal** `TERM := "(" REGEX / LITERAL ";" CLOSURE ")" / REGEX / LITERAL` call `CLOSURE` to process the matched string or directly take the str with input lifetime. 
- **Repetition** `REP := "(" PAT ";" INIT ";" FOLD ")"` call `INIT` and then `FOLD` assembled `PAT` repeatedly. 
- **Choice** Assemble `Type` using its sequence recursively. 
- **Commit** This is a no-op in assemble stage. It only provides a sense of "what is an error".  

## Data Structures

- **Time Travel Linked List** [TTLL](./ARCH_UNDO_LINKEDLIST.md)

## Semantics

- **Original PEG** [PEG](./ARCH_PEG.md)
- **Left Recursion** [LEFTREC](./ARCH_LEFTREC.md)
- **Variant Filter** [VFILTER](./ARCH_VFILTER.md)
- **Error Recovery** [ERROR](./ARCH_ERROR.md)

## Optimizations

- **Memorization** [MEMO](./ARCH_MEMO.md)
