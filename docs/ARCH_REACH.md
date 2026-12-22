# Reach

What a call can reach and start with before it eats input, found at compile time.

## Filled in by the macro

- `TypeInfo::path` the module path, the name, and the line and column of `#[peggen]`; it tells types apart
- `TypeInfo::skipbyte` each byte the type's `space` can start with
- `TypeInfo::skipnone` whether a skip can eat nothing: the type has no `space`, or `space` can match the empty string
- `VariantInfo::leadbyte` each byte the variant's leading terminals, or the space among them, start with
- `VariantInfo::leadnont` each call the variant can run before it eats input, as a `CallInfo`
- `CallInfo` the called type and names, and what can come right after the call: the calls (`nextnont`), the bytes of
  the terminals and the space (`nextbyte`), and whether the variant can end there (`nextnone`)

## Built by the core

- `TypeInfo::all` and `TypeInfo::select` build a call's `GroupInfo`
- `GroupInfo::analyze` builds a `GroupAnalysis`: each variant the group reaches through leading calls, of any type,
  as a `VariantAnalysis`, and each byte the group can start with (`leadbyte`), the space its call skips first included

## Pass 1: reach

`pass1reach` lists the variants that leading calls reach, starting from the group's own, and adds their `leadbyte`.
`leadbyte` starts with `skipbyte` if the called type trims its head, as the call skips that space first.
A newly listed variant starts its `tailbyte` (what can come right after it ends) with every byte if it is of the
group's own type, with `skipbyte` if its type trims its tail, else with nothing. With `deep`, what can come right
after each call goes to the `tailbyte` of the variants it calls and to the caller's `nextbyte`.

## Pass 2: tail

`pass2tail` passes a caller's `tailbyte` on to the variants it calls, through each call after which the caller can
end, and adds it to the caller's `nextbyte`. It repeats until nothing grows.

## A skip that must eat

A skip that must eat (`skipnone` false) eats input first: a call whose head skip must eat reaches nothing and adds
only `skipbyte`; a variant whose type's tail skip must eat keeps only `skipbyte` as `tailbyte`; in a variant, only
`skipbyte` can come where such a skip stands, and a call past it does not lead.

## Monotone

`select` runs `pass1reach` without `deep`, and panics if a call `Ty@{…}` reaches a variant of `Ty` outside its own
names. The panic happens in a `const` block, so `cargo build` and `cargo test` stop with error E0080; `cargo check`
does not evaluate it.

## Limits

- A `GroupAnalysis` lists at most `REACHCAP` variants
- The bytes after a call count from where the call returns, past the space its type trims at its tail
