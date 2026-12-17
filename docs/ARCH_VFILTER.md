# Variant Filter

To represent precedence, we try filtered variants. 

- Groups only shrink: a call that reaches its own type before eating input does so with a group inside its own,
  or the grammar does not compile (`monotone`, [STATIC](./ARCH_STATIC_ANALYSIS.md)). So a call reads only the seed
  of a group that includes its own.
- A strictly smaller group whose seed does not belong starts its own growth: that seed came from a variant the smaller group excludes.

```
def choose(A, group, input, pos):
    if an entry of A at pos is on stack:
        entry = the innermost entry of A at pos
        if entry.len > 0 and entry.var in group: return entry.seed
        if group == entry.group: return Mismatch
    entry = push A at pos with group, seed = None, len = 0, var = None
    loop:
        for var in group:
            res = var(input, pos)
            if res.ok: break
        if not res.ok or len(res.ast.str) <= entry.len: break
        entry.seed, entry.len, entry.var = res.ast, len(res.ast.str), var
    pop entry
    return entry.seed if entry.len > 0 else Mismatch
```
