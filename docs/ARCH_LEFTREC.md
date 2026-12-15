# Left Recursion

Vanilla PEG does not support left recursion at all. 
We therefore develop a semantics to iterate until fixed point.  

```
def choose(A, input, pos, seed):
    if A at pos is on stack:
        if seed is A: return seed
        else: return Mismatch
    seed = None # len(None.str) = 0
    'outer: loop:
        for var in A.variants:
            res = var(input, pos, seed)
            if not res.ok: continue
            if len(res.ast.str) > len(seed.str): 
                seed = res.ast
                continue 'outer
        break 'outer
    return seed
```

## Optimization

A variant that cannot reach `A` at `pos` gives the same result in every round of one `choose(A, input, pos)`:
it never reads `A`'s seed, and other running calls keep their seeds until `choose` returns.

Implementation:
1. In static analysis, mark variants that reach `A` at the same position; calls after prefixes that can match empty count.
2. Run an unmarked variant at most once per `choose(A, input, pos)`, and reuse its result in later rounds.
3. Run marked variants in every round.
