# Left Recursion

We call `Type@{V1, V2, V3}` a **variant group**. It lists its variants in the order `Type` declares them, each once.
- Its number `tgix` is one hash of `Type`'s name and its variant set, computed at compile time inside `Matcher::group`: equal sets of one `Type` get one `tgix`, wherever they are written.

`Matcher` keeps a stack of the calls still running, each with its `tgix`, the place it started, and a mark. A call whose `tgix` and place match a running call marks that call and mismatches; its caller tries its next variant.

After its first match, a marked call grows: each round replays every variant from the call's start, with the match so far planted as the **seed**. An inner call of the same group at the same place, reached before any tag is pushed, takes the seed instead of matching again. The first variant that eats past the match so far becomes the new match; a round where none does ends the growth.
