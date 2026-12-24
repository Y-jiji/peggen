# Vanilla PEG (Bryan Ford, 2004)

Ford's PEG takes following as expression:
- **Terminal** `"a"`
- **Non-Terminal** `A`
- **Sequence** `e1 e2` (parse `e1`, then parse `e2`)
- **Choice** `e1 / e2` (try parse `e1` or `e2`)
- **Repetition** `e*` (parse `e` until you cannot take more)
- **Predicate** `&e` and `!e`, the and-predicate and the not-predicate; peggen has none

In paper, it does not support left recursion. WLOG, every non-terminal is a multi-choice of sequence. 

If we ignore repetition, then each non-terminal takes its earliest choice that matches, and its caller never asks it for another one. And repetition takes `e` again and again until `e` fails, and never gives one back. 

Every rule must consume input unless its type is marked `#[peggen(root, nullable)]`.
Only `parse` can call such a type. A literal, a regex terminal and each item of a repetition must still consume input.
