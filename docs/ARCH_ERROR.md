# Error Recovery

In [vanilla PEG](./ARCH_PEG.md), `A <- "a" "b" / "a" "c"` accepts `ac`.
When `"b"` misses, the parser goes back to the start and tries the second alternative.

In `A <- "a" % "b" / "a" "c"`, `%` commits the first alternative after `"a"`.
On `ac`, the miss at `c` becomes `Esca` with `pos` at byte 1. A handler such as
`#[error("expected b" : "a" "c")]` can recover from byte 0.

```
def choice(A, input, pos):
    for var in A.variants:
        res = var(input, pos)
        if res is Pass: return res
        if res is Miss: continue
        for err in var.errors:
            fixed = err(input, pos)
            if fixed is Pass: return fixed
        return res
    return Miss(pos)
```

`A.variants` lists the `#[parse]` variants. Each one's `var.errors` lists the
`#[error]` variants immediately following it, up to the next `#[parse]`.

## With Other Features

A `%` inside parentheses commits only the rest of that group. An escalation
passes through calls, `?`, `*` and `+`, even before an outer `%`.

Each [growth round](./ARCH_LEFTREC.md) runs `choice`. Handlers see the current
seed too. An unhandled escalation ends growth and propagates to the caller.

## Messages

A matching handler adds its message. Backtracking past it drops the message.
A complete match returns `Ok((tree, messages))`. Otherwise `parse` appends
`"parsing stops here"` over the unmatched suffix and returns `Err(messages)`.
