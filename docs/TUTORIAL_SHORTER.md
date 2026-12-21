# Shorter Needed

A call gives one result at its position.
If the rest of the sequence needs that call to end earlier, PEG never asks it for a shorter result, and the sequence fails.

## Ford's PEG

Ford's own example (2004, §2.1): `"a"* "a"` never matches.
`"a"*` takes every `"a"`, and the last `"a"` finds nothing.

The same happens through a non-terminal:

```
A ← B / "a" B "+"
B ← "c" R
R ← "+" R / ε
```

| input  | `R ← "+" R / ε` | `R ← ε / "+" R` |
|--------|-----------------|-----------------|
| `c`    | accept          | accept          |
| `c+`   | accept          | reject          |
| `ac+`  | reject          | accept          |
| `ac++` | reject          | reject          |

- `"+" R` first: `R` eats the `"+"` that `"a" B "+"` needs.
- `ε` first: `R` always gives `ε`, so `B` stops at `"c"`.
- No order accepts all four.

## Left Recursion

peggen's left recursion, not built yet, grows a seed and has the same property.

```
A ← B / "a" B "+"
B ← B "+" / "c"
```

The order of `B`'s variants picks one of the two columns above:
- `B ← B "+" / "c"` grows `B` until `"+"` runs out: the left column.
- `B ← "c" / B "+"`: `"c"` succeeds first and does not improve the seed, so `B` stays `"c"`: the right column.

## Why LR(1) Parses It

As a CFG (`A → B | a B +`, `B → B + | c`), the grammar is LR(1).
After `a B +`, an LR(1) parser holds two items:
`A → a B + ·` with lookahead `$`, and `B → B + ·` with lookahead `+`.
The token after the `"+"` decides who owns it.
PEG decides where `B` ends when `B` is called, before it sees what follows `B`.

Mascarenhas, Medeiros and Ierusalimschy (2014) show that an LL(1) grammar read as PEG keeps its language.
This grammar is not LL(1): `"+"` is in both `FIRST("+" R)` and `FOLLOW(R)`.

## Fix: Hand the Token to the Callee

The language is a PEG language; only this grammar form fails.
Fold the token the caller needs into the callee, so the caller needs nothing after it:

```
A ← B / "a" P
B ← B "+" / "c"
P ← P "+" / "c" "+"
```

Or with repetition:

```
A ← "c" "+"* / "a" "c" "+"+
```

Both accept `c`, `c+`, `ac+`, `ac++`.
