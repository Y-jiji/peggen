# Reach

What a call can reach before it eats input, found at compile time.

A call leads in a rule if everything before it in the rule can match nothing: only `?`, `*`, groups of them, and a
skip whose space can match the empty string can. A call skips its type's space first if the type trims its head;
if that space cannot match the empty string, the head skip must eat, and the call reaches nothing.

```
def reach(A, group):
    if the head skip of A must eat: return {}
    found, todo = {}, [(A, v) for v in group]
    while todo:
        (B, v) = todo.pop()
        for each leading call C@h in v:
            if the head skip of C must eat: continue
            for w in h:
                if (C, w) not in found:
                    found.add((C, w))
                    todo.push((C, w))
    return found
```

- **Grow** `A@g` grows a seed only if `reach(A, g)` holds a variant of `A` ([LEFTREC](./ARCH_LEFTREC.md)).
- **Monotone** `A@g` does not compile if `reach(A, g)` holds a variant of `A` outside `g`
  ([VFILTER](./ARCH_VFILTER.md)).
- **Roots** a root lists every group that a call names anywhere in its rules, through calls of any type, and finds
  `reach` once per group; each call finds its group's place in that list at compile time.
- **Limits** a root lists at most 1024 groups, a group at most 128 variants, and `reach` at most 1024 pairs.
