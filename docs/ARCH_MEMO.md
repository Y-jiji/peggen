# Memorization

Requirements: 
- Store and access are both O(1)
- With/without memorization, parse should give the same result
- An entry not stored only costs a rerun, so a rule that stores fewer entries keeps the result

Memorize `choose`:
- `count`: the cost of running this call again: 1 per terminal, `repeat` and `choose` it runs, nested calls' included; a stored or hit call costs one lookup, so it returns 1.
- Only calls whose count passes `THRESHOLD` are stored: a cheaper call costs less to run again than to keep its entry.
- Of those, a call is stored on the second such run of its key, as one run says little about a third. A table of
  1024 key hashes counts the runs; two keys in one slot only lose entries.
- Every stored call sets a bit for its (start, type); a lookup whose bit is clear skips hashing.
- A hit pushes a `Hole` (call, start) for its tags, which `Matcher::end` replays; a call with no caller skips the lookup.

```
def choose(A, input, pos, +memo):
    if (A, pos) in memo: return memo[(A, pos)], 1
    count = 1
    for var in A.variants:
        res, n = var(input, pos, memo)
        count += n
        if res.ok: break
    if count > THRESHOLD:
        memo[(A, pos)] = res
        count = 1
    return res, count
```

Memorize `repeat`:
- A repetition from `pos` scans to its end, so starts that reach the same position `q` after a body would scan the same tail again; PEG repetition is greedy and never backtracks, so the tail after `q` is the same for every start, as in Ford's desugaring of `e*` into a memoized non-terminal.
- Iterations add to `count`, so a long repetition does not look cheap to its caller.
- `max` cuts a run, so only uncut runs store tails; with fewer iterations left, a greedy tail is a prefix of the stored one.
- An entry keeps no tags: the tail's end, size and range in the memo's message list, where a run copies its messages
  once; a hit pushes a `Tail` (sep, body, start, steps), which `Matcher::end` replays as `repeat` pushes.
- A position stores tails only after two lookups came there: 2 bits per position count none, one, two or more, and
  a stored key, and a lookup hashes only at a stored key. Growth tails count their seed ends the same way.

```
def repeat(R, input, pos, memo):              # R: body, sep, min, max
    steps, count, since, marks, q, complete = [], 1, 0, [], pos, True
    while True:
        if len(steps) == R.max: complete = False; break
        if steps and (R, q) in memo:
            tail = memo[(R, q)]
            complete = len(tail) <= R.max - len(steps)
            steps += tail[:R.max - len(steps)]
            break
        res, n = (R.sep R.body if steps else R.body)(input, q, memo)
        count += n
        since += n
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
- `free` detects this case with `reach::<A>(group)` ([STK](./ARCH_STACK.md)), which static analysis computes.
- `free` runs only when a lookup or a store needs it: the entries below a running call do not change while it runs.
  A call with no stack entry asks `above` instead.
`choose` in [LEFTREC](./ARCH_LEFTREC.md):

```
    if A at pos is on stack: ...
    free = not stk.reach::<A>(group)
    if free and (A, pos) in memo: return memo[(A, pos)]
    ...
    if free and count > THRESHOLD:
        memo[(A, pos)] = seed
        count = 1
```

Periodic Checkpointing Left Recursion: 
- A growth's result starts at `pos`, so no other start reuses it; growths of `A` at many starts cost quadratic rounds, as a repetition does.
- With `direct` ([STATIC](./ARCH_STATIC_ANALYSIS.md)), a round tries the marked variants on the seed ending at `e`, and otherwise reaches round 1's first match, which ends growth: the same at every start; hence the key `(A, e)`.
- As in `repeat`, an entry keeps no tags: the final seed, the rounds after `e` and their message range; a hit pushes
  a `Grow` (grow, start, seed, rounds), which `Matcher::end` replays by seeding `A` at `start` and running the rounds.

```
    ...                                    # grow loop: the seed just took a new end e
    if free and direct:
        if (A, e) in ckpt:
            last, size, msgs = ckpt[(A, e)]
            push Grow(grow, pos, seed, size); add msgs
            seed = last; count += 1; break
        if since > THRESHOLD:              # since: count since the last checkpoint
            marks.append(e)
            since = 0
    ...                                    # after the grow loop
    for e in marks: ckpt[(A, e)] = (seed, rounds after e, messages after e)
```

Error Recovery: 
- The key stays `(A, pos)`: a call runs the same inside a `#[error]` variant as anywhere else.
- One entry serves `#[parse]` callers, which escalate a `recover`, and `#[error]` callers, which take it as a failure; stored as `Mismatch`, it would send a `#[parse]` caller to its next variant instead.
- With left recursion, `reach` also counts calls that `A`'s `#[error]` variants make before consuming input: in a grow round they run at `pos` and can read a running seed.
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
