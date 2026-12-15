# Variant Filter

To represent precedence, we try filtered variants. 

- Inclusion is checked before the seed, so a call reads only the seed of a group that includes its own; the groups of `A`'s entries at `pos`, and of calls answered from them, only shrink.
- A strictly smaller group whose seed does not belong starts its own growth: that seed came from a variant the smaller group excludes.

```
def choose(A, group, input, pos):
    if an entry of A at pos is on stack:
        entry = the innermost entry of A at pos
        if not (group ⊆ entry.group): return Mismatch
        if entry.len > 0 and entry.var in group: return entry.seed
        if group == entry.group: return Mismatch
    entry = push A at pos with group, seed = None, len = 0, var = None
    'outer: loop:
        for var in group:
            res = var(input, pos)
            if not res.ok: continue
            if len(res.ast.str) > entry.len:
                entry.seed, entry.len, entry.var = res.ast, len(res.ast.str), var
                continue 'outer
        break 'outer
    pop entry
    return entry.seed
```
