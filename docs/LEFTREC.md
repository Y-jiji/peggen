# Left Recursion

We call `Type@{V1, V2, V3}` a **variant group**. It lists its variants in the order `Type` declares them, each once.
- Its number `tgix` is one hash of `Type`'s name and its list, computed at compile time: equal lists of one `Type` get one `tgix`, wherever they are written.

Inside `Matcher`, we use a `track` field to track every `tgix` in from function call. Before we push a new `tgix`, we examine whether there exists the same `tgix` on `track` with the same progress. If so, we treat it as a mismatch and try the next branch, until that outer call replays variants; from then on, an inner call takes the outer call's match so far, whose tags stay in place, as long as no tag was pushed since the round started.

After its first match, such a call grows: each round retries its variants until none eats past the match so far. A variant whose first element takes the match so far runs without that element. A variant that can call the group before eating input, through another type for instance, runs whole from the start, and the inner call there takes the match so far.

## Optimization

To avoid backtracking work, we analyze and skip some variants in side a group if it is not seeded. 
We say group `G` skips variant `v` if we do not look at `v` when encountering `G`. 

The **start** of a variant is what it does before it eats input: the group its first element calls, whether the rest after that element can match empty input, and the groups it can call (`VariantStart`). The start of a group is its type, the starts of that type's variants, and its list (`GroupStart`).

Group `G` skips every variant `v` whose first element is `G` itself, and marks its call to grow in place of trying `v`: trying `v` would only reach loop detection, which mismatches at once and sets that same mark.

Group `G` also skips variant `v` when:
- the first element of `v` calls a group `H` of the same type, and `H` != `G`
- `H` includes `v`
- the rest of `v` after `H` cannot match empty input
- in `H`'s order, a variant whose first element is `H` itself comes before every variant that `H` does not skip
- a call of `H` cannot lead to a call of `G` without eating input
- the rest of `v` after `H` cannot lead to a call of `H` without eating input

In these conditions, a call of any group counts as able to match empty input.

Both rules ignore `%`: when a skipped variant would have failed after `%`, the group goes on to its next variant.

In a seeded round, group `G` replays variant `v` whole when the first element of `v` takes no variant of `G` as its seed and `v` can call `G` before eating input, and skips it when it cannot.

Each variant of each group has two **branches**, one before the first match and one for seeded rounds: whether a call of the group tries the variant, skips it, or, before the first match only, marks the call to grow in place of trying it. Const evaluation works out every branch at compile time.
