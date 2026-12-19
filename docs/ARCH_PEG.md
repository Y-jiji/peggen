# Vanilla PEG (Bryan Ford, 2004)

Ford's PEG takes following as expression:
- **Terminal** `"a"`
- **Non-Terminal** `A`
- **Sequence** `e1 e2` (parse `e1`, then parse `e2`)
- **Choice** `e1 / e2` (try parse `e1` or `e2`)
- **Repetition** `e*` (parse `e` until you cannot take more)
- **Predicate** `&e` and `!e` (try `e` here, eat nothing: `&e` succeeds where `e` matches, `!e` where it does not)

In paper, it does not support left recursion. WLOG, every non-terminal is a multi-choice of sequence. 

If we ignore repetition, then it simply parses the input string's prefix as the earliest match in the search tree. And repetition just try to match the longest possible prefix at its position. 

Additionally, we do not accept empty string in any non-terminal, except a type marked `#[peggen(nullable, …)]`.
A `nullable` type may accept the empty string, and no type may call it, itself included: only `peggen::parse` takes it.
So every non-terminal that a rule calls still eats input.
Peggen writes `&e` as `(e)&` and `!e` as `(e)!`, after the brackets like `?`, `*` and `+`; a predicate binds no value.
A `Failure` inside `e` escalates through the predicate ([ERROR](./ARCH_ERROR.md)).
Also, terminal like regex / token should not admit empty. 
