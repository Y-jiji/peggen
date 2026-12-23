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

Additionally, we do not accept empty string in any non-terminal: the macro rejects a rule that can match nothing.
According to the paper, removing predicate operator makes PEG weaker only if original PEG accepts empty string. 
Also, the macro rejects a literal or a regex that can match nothing. 
