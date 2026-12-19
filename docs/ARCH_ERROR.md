# Error Recovery

In vanilla PEG semantics, the grammar works by finding the first AST that accepts the string top-down using mismatch on backtrack. 
However, there are patterns where after passing a **commit point** (represented by `%`), a mismatch amounts to an syntax error. 

```
def choice(A, input, pos):
    for var in A.variants: 
        res = var(input, pos)
        if res.ok: return res
        if not res.recover: continue
        for err in var.errors:
            res = err(input, pos)
            if res.ok: return res
        return {recover: true, ok: false}
```

- `A.variants`: the `#[parse]` variants; `var.errors`: the `#[error]` variants declared right after `var`, up to the
  next `#[parse]`. Split into pieces ([ELABORATE](./ARCH_ELABORATE.md)), they stand after `var`'s last piece, and a
  failure in any piece of `var` tries them.
- A variant returns `recover` when an element after a `%` fails, or when a nested call returns `recover`, before or
  after `%`. A `%` inside `( … )` covers only the items after it inside those brackets, and `recover` passes on
  through `?`, `*`, `+`, `&` and `!`.

## With Other Features

`choose` in [LEFTREC](./ARCH_LEFTREC.md) takes `choice`'s error step:

```
        for var in A.variants:
            res = var(input, pos)
            if res.recover:
                for err in var.errors:
                    res = err(input, pos)
                    if res.ok: break
                if not res.ok: pop entry; return {recover: true, ok: false}
            if res.ok: break
```

- In a grow round, the seed is one terminal standing for `input[pos : pos + len(seed.str)]`; `var.errors` see it too.

## Messages

- Every `#[error]` variant that matches pushes its message; backtracking past it drops the message.
- A failure that no `#[error]` variant recovers pushes no message: it escalates as `recover` up to the start rule.
- When the start rule does not match the whole input, `parse` returns `Err` with the messages kept, plus one `Fatal` message over the input left.
