# Variant Filter

To represent precedence, we try filtered variants.

A call `A@{X, Y}` tries only `X` and `Y`, in declaration order; a bare call `A` tries every variant of `A`.

```
def choose(A, group, input, pos):
    if an entry of A at pos is on stack:
        entry = the entry of A at pos
        return entry.seed if entry.seed and entry.var in group else Mismatch
    entry = push A at pos with seed = None, var = None
    loop:
        for var in group:
            res = var(input, pos)
            if res.ok: break
        if not res.ok or (entry.seed and res.end <= entry.seed.end): break
        entry.seed, entry.var = res, var
    pop entry
    return entry.seed if entry.seed else Mismatch
```

- Groups only shrink: a call that reaches its own type before eating input names a group inside its own, or the
  grammar does not compile ([REACH](./ARCH_REACH.md)).
- `A@{X, Y}` reads a seed of `X` or `Y`, and misses on any other seed and in round 1.
- An inner call gets a seed only by the outer growth, so the outer group's order decides each seed it can read.
