# Hot Cache

A call or a repetition can run many times from the same place, reached from different callers. At places hit often, `Memo` keeps a run's decision, so a later visit skips the run and pushes a `Hole`; `end` fills each hole after the match.

## Cacheable

A **place** is the input left, in bytes. A call, or a repetition item, is **cacheable** where no running call started at its place: there, loop detection cannot reach a running call ([left recursion](LEFTREC.md)), so the run gives the same result from any caller.

## Owners

A decision belongs to one owner at one place:
- a call: the `tgix` of its variant group
- a repetition's rest, from one item on: `TGIx::items(sep, item)`, a hash of the addresses of the functions `sep` and `item` that `m.repeat` takes; `sep` is 0 for a first item, which no separator leads

## Hotness

`Memo` counts a hit at each cacheable visit of a place. `Hotness::new(hits, forks)` sets two thresholds:
- a place is **hot** once its hits pass `hits`; only a hot place gives or keeps decisions
- a run keeps its decision only with more forks than `forks`; each variant tried, each error variant tried and each item started is a fork, and a call's forks include its inner calls'

`Hotness::default()` is `Hotness::new(1, 16)`; `Hotness::new(255, _)` keeps none, as hits stop at 255. `parsewith` and `Matcher::with` take a `Hotness`.

## Decisions

A cacheable run at a hot place keeps one of:
- `Mismatch`, for a call
- how many bytes it took with no message; for a repetition's rest, also how many items it matched

A repetition offers its rests when it ends before its most items: one from each item's place it passed, with no message since. The first decision kept for an owner at a place stays.

## Holes

A later cacheable visit by the same owner at a hot place:
- with `Mismatch`, mismatches at once
- with bytes, eats them and pushes a `Hole` over them; a repetition uses a rest only if its items stay below the most items it has left, and adds them to its count

`end` runs each hole again from its place and links the new tags into the chain in the hole's place, holes among them included, in one walk; `Assembler` then reads the chain through its links, with no copy. `end` asserts that each run takes the same bytes, and for a rest the same item count, with no message.
