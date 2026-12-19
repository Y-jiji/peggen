# Left Recursion

Vanilla PEG does not support left recursion at all. 
We therefore develop a semantics to iterate until fixed point.  

```
def choose(A, input, pos):
    if A at pos is on stack:
        entry = the stack entry of A at pos
        if entry.len > 0: return entry.seed
        else: return Mismatch
    entry = push A at pos with seed = None, len = 0
    loop:
        for var in A.variants:
            res = var(input, pos)
            if res.ok: break
        if not res.ok or len(res.ast.str) <= entry.len: break
        entry.seed, entry.len = res.ast, len(res.ast.str)
    pop entry
    return entry.seed if entry.len > 0 else Mismatch
```

- `len = 0` means no seed: no called non-terminal accepts the empty string, as only `peggen::parse` takes a `nullable` one. A nested call reads the entry of its own type at `pos`, so calls of other types in between cannot hide it.
- Each round is an ordered choice: its first match replaces the seed only if it is longer; otherwise growth ends.
- A call reads its seed in place, as the last tags in the list ([RPN](./ARCH_RPN_LIST.md)); a kept match reads the
  seed of its own growth, as one that does not is that growth's round 1 match, which is not longer.

## Optimization

A call stops after its first round if no `trypush` in that round found its entry (its `hitcnt` in
[STK](./ARCH_STACK.md) is 0): a second round would reach the same first match, no longer than the seed.

A call whose group has no marked variant runs one round and takes no seed: no `trypush` can find its entry. Below a
running call it makes no entry at all, and only `seek`s a running seed of its type at its start ([STK](./ARCH_STACK.md)).

A variant that cannot reach `A` at `pos` gives the same result in every round of one `choose(A, input, pos)`:
it never reads `A`'s seed, and other running calls keep their seeds until `choose` returns.

Implementation:
1. In static analysis, mark variants that reach `A` at the same position ([STATIC](./ARCH_STATIC_ANALYSIS.md)).
2. Run an unmarked variant at most once per `choose(A, input, pos)`, and reuse its result in later rounds.
3. Run marked variants in every round.
