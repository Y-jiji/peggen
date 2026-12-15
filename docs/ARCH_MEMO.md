# Memorization

```
def choose(A, input, pos, +memo):
    if (A, pos) in memo: return memo[(A, pos)], 0
    count = 0
    for var in A.variants:
        res, n = var(input, pos, memo)
        count += n
        if res.ok: break
    if count > THRESHOLD:
        memo[(A, pos)] = res
        count = 0
    return res, count
```

- `count`: the cost of running this call again, in variants: 1 per variant traversed plus the counts nested calls return; a stored or hit call costs one lookup, so it returns 0.
- Only calls whose count passes `THRESHOLD` are stored: a cheaper call costs less to run again than to keep its entry.

## With Other Features

### Left Recursion

`choose` in [LEFTREC](./ARCH_LEFTREC.md):

```
    if A at pos is on stack: ...
    free = no running call at pos is in reach(A)
    if free and (A, pos) in memo: return memo[(A, pos)]
    ...
    if free and count > THRESHOLD:
        memo[(A, pos)] = seed
        count = 0
```

- A left-recursive call growing at `pos` changes its seed every round; a call to `A` at `pos` that reaches it returns a result built on that seed, so `A`'s entry from an earlier round, or from before the growth, is invalid.
- `free` detects this case: `reach(A)` is the non-terminals `A` calls before consuming input, directly or through other calls; static analysis computes it.
