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

## Optimization

In a call `A@g`, a lower variant starts with a call `A@h`, `h ≠ g` (`lower`, [STATIC](./ARCH_STATIC_ANALYSIS.md)).
When the running seed's variant is outside `h`, that call starts its own growth of `A@h` at the same position. As
groups only shrink, that growth rebuilds the running call's seeds that lie in `h`, so the variant gives what it gave,
or would give, on the last such seed.

- Round 1 skips every lower variant; a seeded round skips those that do not read the seed (`TypeAnalysis::heads`,
  `TypeAnalysis::reads`).
- A probe runs the skipped variants whose result no earlier round showed; each must return `Mismatch`.
- The call restarts without skips (`Doubt`) if a probe matches, a round fails, a match does not grow, or a seeded
  round matches a lower variant outside its own head group.
- It applies only if `A` has no `#[error]` variant and every marked variant of `g` starts with a call of `A`.
