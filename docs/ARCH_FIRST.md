# FIRST Set

A variant's FIRST set holds the bytes its match can start with (Aho, Lam, Sethi, Ullman, *Compilers*, 2006, §4.4.2).
At any other byte the variant misses, so it need not run.

```
def choose(A, group, input, pos):
    if input[pos] not in FIRST(group): return Miss
    ...
    loop:
        for var in group:
            if input[pos] not in FIRST(var): continue
            if var reads the seed:
                if not entry.seed: continue
                if no head call A@h of var has entry.var in h and input[past the seed] in AFTER(A@h): continue
            res = var(input, pos)
            ...
```

- FIRST(group) includes the call's head skip and, if the skip can eat nothing, the first bytes of the selected
  variants. A miss here precedes the head skip, the seed lookup and any RPN changes.
- FIRST(var) holds the bytes of its leading terminals and the space among them, and FIRST of each variant its
  leading calls reach, with the space each call's type skips first ([REACH](./ARCH_REACH.md)).
- A variant reads the seed if every way it eats input starts with a call of `A`: in round 1 that call misses
  ([VFILTER](./ARCH_VFILTER.md)); later it goes on where the seed ends.
- AFTER(A@h) holds the bytes that can come right after the call. It includes every byte and EOF if the variant
  can end there or a `%` commits the rest of the sequence. Read it where the seed ends, past its tail skip,
  and past the skip after the call where that skip can eat nothing and no `_` stands.
- A nullable root variant that can finish without consuming input includes every byte and EOF in FIRST.
- FIRST and AFTER reserve bit `0xFF` for EOF because that byte cannot occur in UTF-8.
- Reading the seed applies only where `A`'s head skip eats nothing at `pos`, so each head call finds the entry.
