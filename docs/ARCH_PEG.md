# Vanilla PEG (Bryan Ford, 2004)

Ford's PEG takes following as expression:
- **Terminal** `"a"`
- **Non-Terminal** `A`
- **Sequence** `e1 e2` (parse `e1`, then parse `e2`)
- **Choice** `e1 / e2` (try parse `e1` or `e2`)
- **Repetition** `e*` (parse `e` until you cannot take more)
- **Predicate** `&e` and `!e`, the and-predicate and the not-predicate (peggen writes `(e)&` and `(e)!`; neither takes input or records anything)

In paper, it does not support left recursion. WLOG, every non-terminal is a multi-choice of sequence. 

If we ignore repetition, then it simply parses the input string's prefix as the earliest match in the search tree. And repetition just try to match the longest possible prefix at its position. 

Additionally, we do not accept empty string in any non-terminal, except a type marked `#[peggen(nullable, …)]`.
A `nullable` type may accept the empty string, and no type may call it, itself included: only `peggen::parse` takes it.
So every non-terminal that a rule calls still eats input.
According to the paper, removing predicate operator makes PEG weaker only if original PEG accepts empty string. 
Also, terminal like regex / token should not admit empty. 
