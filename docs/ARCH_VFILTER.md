# Variant Filter

To represent precedence, we try filtered variants. 

```
def choose(A, group, input, pos, seeds):
    if A@group2 exists and is the innermost A at pos on stack: 
        if seeds[A@group2 at pos] belongs to A@group: return seeds[A@group2 at pos]
        if not (group2 strictly includes group): return Mismatch
    ...
```
