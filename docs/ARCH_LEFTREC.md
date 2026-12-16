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
    'outer: loop:
        for var in A.variants:
            res = var(input, pos)
            if not res.ok: continue
            if len(res.ast.str) > entry.len: 
                entry.seed, entry.len = res.ast, len(res.ast.str)
                continue 'outer
        break 'outer
    pop entry
    return entry.seed
```

- `len = 0` means no seed: no called non-terminal accepts the empty string, as only `peggen::parse` takes a `nullable` one. A nested call reads the entry of its own type at `pos`, so calls of other types in between cannot hide it.

## Optimization

A variant that cannot reach `A` at `pos` gives the same result in every round of one `choose(A, input, pos)`:
it never reads `A`'s seed, and other running calls keep their seeds until `choose` returns.

Implementation:
1. In static analysis, mark variants that reach `A` at the same position; calls after prefixes that can match empty count.
2. Run an unmarked variant at most once per `choose(A, input, pos)`, and reuse its result in later rounds.
3. Run marked variants in every round.
