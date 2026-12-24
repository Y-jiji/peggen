# Left Recursion

Vanilla PEG does not support left recursion at all.
We therefore develop a semantics to iterate until fixed point.

```
def choose(A, input, pos):
    if an entry of A at pos is on stack:
        entry = the entry of A at pos
        return entry.seed if entry.seed else Mismatch
    entry = push A at pos with seed = None
    loop:
        for var in A.variants:
            res = var(input, pos)
            if res.ok: break
        if not res.ok or (entry.seed and res.end <= entry.seed.end): break
        entry.seed = res
    pop entry
    return entry.seed if entry.seed else Mismatch
```

- `seed = None` holds only in round 1: no rule accepts the empty string ([PEG](./ARCH_PEG.md)), so no seed is empty.
  Round 1 is vanilla PEG where each call of `A` at `pos` misses.
- Each round is an ordered choice: its first match replaces the seed only if it ends past the seed; otherwise
  growth ends with the last seed.
- A call that reads the seed takes the seed's records in its place; when growth ends, only the last seed's records
  stay ([RPN](../peggen-core/src/rpn.rs)).

## Optimization

A call `A@g` whose `reach(A, g)` holds no variant of `A` ([REACH](./ARCH_REACH.md)) runs one round and pushes no
entry: no call inside it reads its seed, and other entries keep their seeds until it returns, so round 2 would give
round 1's match again.

Within one growing choice, only its own seed changes between rounds. A variant's `leadself` is true
if its leading calls can reach the same type before consuming input, directly or through other groups.
A variant with `leadself` false gives the same result in every round of that choice.

The matcher keeps a range of variant indices local to the choice. Before the start of the range it
retries only seed readers. Every other variant there has already missed. A seed-dependent winner
advances the start past itself if it was still in the range. A seed-independent winner sets both
bounds to its index. Only earlier seed readers can now improve the match. If they all miss, the
matcher keeps the existing seed and its records. No later variant can win in that round.
