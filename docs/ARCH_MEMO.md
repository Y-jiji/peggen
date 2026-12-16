# Memorization

Memorize `choose`:
- `count`: the cost of running this call again, in variants: 1 per variant traversed plus the counts nested calls return; a stored or hit call costs one lookup, so it returns 0.
- Only calls whose count passes `THRESHOLD` are stored: a cheaper call costs less to run again than to keep its entry.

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

Memorize `repeat`:
- A repetition from `pos` scans to its end, so starts that reach the same position `q` after a body would scan the same tail again; PEG repetition is greedy and never backtracks, so the tail after `q` is the same for every start, as in Ford's desugaring of `e*` into a memoized non-terminal.
- Iterations add to `count`, so a long repetition does not look cheap to its caller.
- `max` cuts a run, so only uncut runs store tails; with fewer iterations left, a greedy tail is a prefix of the stored one.
- `steps[i:]` shares the list; a copy would bring back the quadratic cost.

```
def repeat(R, input, pos, memo):              # R: body, sep, min, max
    steps, count, since, marks, q, complete = [], 0, 0, [], pos, True
    while True:
        if len(steps) == R.max: complete = False; break
        if steps and (R, q) in memo:
            tail = memo[(R, q)]
            complete = len(tail) <= R.max - len(steps)
            steps += tail[:R.max - len(steps)]
            break
        res, n = (R.sep R.body if steps else R.body)(input, q, memo)
        count += n + 1
        since += n + 1
        if not res.ok: break
        steps.append(res)
        q = res.end
        if since > THRESHOLD:
            marks.append(len(steps))
            since = 0
    if complete:
        for i in marks: memo[(R, steps[i - 1].end)] = steps[i:]
    if len(steps) < R.min: return Mismatch, count
    return steps, count
```

## With Other Features

Left Recursion: 
- A left-recursive call growing at `pos` changes its seed every round; a call to `A` at `pos` that reaches it returns a result built on that seed, so `A`'s entry from an earlier round, or from before the growth, is invalid.
- `free` detects this case: `reach(A)` is the non-terminals `A` calls before consuming input, directly or through other calls; static analysis computes it.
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

Periodic Checkpointing Left Recursion: 
- A growth's result starts at `pos`, so no other start reuses it; growths of `A` at many starts cost quadratic rounds, as a repetition does.
- `direct`: every marked variant of `A` (see [LEFTREC](./ARCH_LEFTREC.md) Optimization) starts with `A` and comes before every unmarked one. A round then tries the marked variants on the seed ending at `e`, and otherwise reaches round 1's first match, which ends growth: the same at every start; hence the key `(A, e)`.

```
    ...                                    # grow loop: the seed just took a new end e
    if free and direct:
        if (A, e) in ckpt: seed = apply(ckpt[(A, e)], seed); break
        if since > THRESHOLD:              # since: count since the last checkpoint
            marks.append(e)
            since = 0
    ...                                    # after the grow loop
    for e in marks: ckpt[(A, e)] = steps of this growth after e
```

Error Recovery: 
- The key stays `(A, pos)`: a call runs the same inside a `#[error]` variant as anywhere else.
- One entry serves `#[parse]` callers, which escalate a `recover`, and `#[error]` callers, which take it as a failure; stored as `Mismatch`, it would send a `#[parse]` caller to its next variant instead.
- With left recursion, `reach(A)` also counts calls that `A`'s `#[error]` variants make before consuming input: in a grow round they run at `pos` and can read a running seed.
`choose` with the error step of [ERROR](./ARCH_ERROR.md):

```
    for var in A.variants:
        res, n = var(input, pos, memo)
        count += n
        if res.ok: break
        if not res.recover: continue
        for err in var.errors:
            res, n = err(input, pos, memo)
            count += n
            if res.ok: break
        if not res.ok: res = {recover: true, ok: false}
        break
    ...
```

Variant Filter:
- Every key also holds the call's group: `(A, group, pos)` and `(A, group, e)`. Calls of one type at one position with different groups give different results.
