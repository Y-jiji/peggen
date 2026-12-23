# Variant Filter

To represent precedence, we try filtered variants.

A call `A@{X, Y}` tries only `X` and `Y`, in declaration order; a bare call `A` tries every variant of `A`.

```
def choose(A, group, input, pos):
    if an entry of A at pos is on stack:
        entry = the innermost entry of A at pos
        if entry.seed: return entry.seed if entry.var in group else Mismatch
        if group == entry.group: return Mismatch
    entry = push A at pos with group, seed = None, var = None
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
  grammar does not compile ([REACH](./ARCH_REACH.md)). So a group other than the entry's is strictly smaller.
- A call reads only the innermost seed: `A@{X, Y}` reads a seed of `X` or `Y`, and misses on a seed of any other
  variant.
- A strictly smaller group grows its own seed only while the entry has no seed: that seed is the base the entry's
  growth extends.
