# FIRST Set

A variant's FIRST set holds the bytes its match can start with (Aho, Lam, Sethi, Ullman, *Compilers*, 2006, §4.4.2),
and every byte if it can return `Failure` before eating input ([ERROR](./ARCH_ERROR.md)).
At any other byte the variant returns `Mismatch`, so it need not run.

- `choose` returns `Mismatch` before `trypush` ([STK](./ARCH_STACK.md)) at a byte outside its group's FIRST set;
  `round` tries only the variants whose FIRST set holds the byte.
- At the end of the input, nothing is skipped.

Static analysis ([STATIC](./ARCH_STATIC_ANALYSIS.md)) unions over a variant's leading items:
- a literal: its first byte; a regex: the bytes on which its DFA leaves the start state for a live one
- a call: the bytes its type's `trim` skips before it, and the FIRST sets of every variant of its type
- between two items, unless `_`: the bytes `space` skips
- an item after `%` in a `#[parse]` rule: every byte
- a predicate `(e)&` or `(e)!`: the FIRST set of `e`, where it may return `Failure`; it eats nothing, so the items
  after it count too

## After a Seed

In a seeded growth round, a variant whose first item reads the seed goes on where the seed ends. At a byte outside
the FIRST set of its items after that call (`TypeAnalysis::after`), it returns `Mismatch`, so it need not run.

- The byte is read past the trailing trim of the seed's type and, unless `_` follows the call (`TypeAnalysis::glued`),
  one more skip of `space`; at the end of the input, nothing is skipped.
- The set holds every byte if those items can match nothing, start with a call, or fail before `%` in a `#[parse]`
  rule.
- It applies only where the type's head trim eats nothing at the call's start, so the first item reads the seed.

## With Other Features

- Left Recursion: a seed starts with a byte of its variant's FIRST set, which a call that reads it holds.
- Error Recovery: `#[error]` variants run after a `Failure`, at a byte the failed variant's FIRST set holds.
- `hitcnt` ([LEFTREC](./ARCH_LEFTREC.md)): a variant skipped at the call's byte returns `Mismatch` in every round,
  whatever the seed, so the `trypush`es it skips cannot change a round. A variant skipped after a seed would have
  found the running entry, so `poke` counts that `trypush` ([STK](./ARCH_STACK.md)).
- Memorization: counts fall, results do not change.
