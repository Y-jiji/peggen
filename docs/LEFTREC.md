# Left Recursion

We call `Type@{V1, V2, V3}` a **variant group**. 
- Its `u16` index local to `Type` is called `gix`. 
- Combined with the `Type`'s id `tix`, it is called `tgix`

Inside `Matcher`, we use a `track` field to track every `tgix` in from function call. Before we push a new `tgix`, we examine whether there exists the same `tgix` on `track` with the same progress. If so, we treat it as a mismatch and try the next branch. 

After its first match, such a call grows: it retries its variants with the match so far as their first element, until none eats more input.

## Optimization

To avoid backtracking work, we analyze and skip some variants in side a group if it is not seeded. 
We say group `G` skips variant `v` if we do not look at `v` when encountering `G`. 

Group `G` skips every variant `v` whose first element is `G` itself, and marks its call to grow in place of trying `v`: trying `v` would only reach loop detection, which mismatches at once and sets that same mark.

Group `G` also skips variant `v` when:
- the first element of `v` calls a group `H` of the same type, and `H` != `G`
- `H` includes `v`
- the rest of `v` after `H` cannot match empty input
- among the variants of `H` that `H` does not skip, the first in `H`'s order starts by calling `H`
- a call of `H` cannot lead to a call of `G` without eating input
