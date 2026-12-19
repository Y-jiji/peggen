# Call Stack (STK)

Performance requirements:
- Constant space per entry
- Constant time per operation, except `trypush`, `seek`, `reach` and `above`, which may visit the entries at one
  position: that of the latest entry whose type has a marked variant

Functionality: enter and leave
`CallStack::trypush::<Type: MatchType>(&mut self, mask: u128, pos: usize, err: usize, rpn: Checkpoint)`
`    -> Result<Option<usize>, ()>`
`CallStack::seek::<Type: MatchType>(&mut self, mask: u128, pos: usize) -> Result<Option<usize>, ()>`
`CallStack::pop(&mut self, memo: bool) -> (usize, usize, Checkpoint)`

Functionality: seed, count and read
`CallStack::seed(&mut self, var: VIx, end: usize, err: usize, rpn: Checkpoint)`
`CallStack::count(&mut self, varcnt: usize)`
`CallStack::uncount(&mut self, varcnt: usize)`
`CallStack::poke(&mut self)`
`CallStack::top(&self) -> Option<(usize, usize, usize, Checkpoint, usize, usize)>`
`CallStack::reach::<Type: MatchType>(&self, mask: u128) -> bool`
`CallStack::above::<Type: MatchType>(&self, mask: u128, pos: usize) -> bool`

Semantics (over the operation stream):
- An entry made by `trypush::<nont>(mask, pos, err, rpn)` keeps its `nont`, `mask` and `pos`. Its
  `(var, end, err, rpn)` is that of the last `seed` taken with it on top, else `(none, pos, err, rpn)`.
  Its `varcnt` starts at 0.
- `trypush::<nont>(mask, pos, err, rpn)`: let `E` be the latest entry on the stack with this `nont` and `pos`;
  requires `pos ≥ T.pos` for the top `T`, if any, and `mask ⊆ E.mask`, if any ([VFILTER](./ARCH_VFILTER.md)).
  The first rule that holds:
  1. `E.var ∈ mask`: returns `Ok(Some(E.end))`.
  2. `mask = E.mask`: returns `Err(())`.
  3. No such `E`, or otherwise: makes an entry and returns `Ok(None)`.
- `seek::<nont>(mask, pos)`: with the `E` and the requirements of `trypush`, its rules 1 and 2; otherwise returns
  `Ok(None)` and makes no entry.
- `seed(var, end, err, rpn)`: requires `var ∈ T.mask` and `end > T.end` for the top `T`.
- `count(varcnt)`: adds `varcnt` to the top's `varcnt`; does nothing if the stack is empty.
- `uncount(varcnt)`: takes `varcnt` back from the top's `varcnt`; does nothing if the stack is empty.
- `poke()`: counts one more `trypush` with `E = T` for the top `T`; does nothing if the stack is empty.
- `pop(memo)`: removes the top `T` and adds to the new top's `varcnt`, if any, `1` if `memo`, else `T.varcnt`;
  returns `(T.end, T.err, T.rpn)`.
- `top()`: returns `(T.pos, T.end, T.err, T.rpn, hitcnt, T.varcnt)` for the top `T`, where `hitcnt` is how many
  `trypush`es and `seek`s had `E = T`; none if the stack is empty.
- `reach::<Type>(mask)`: whether `reach(Type, mask)` ([STATIC](./ARCH_STATIC_ANALYSIS.md)) holds the `nont` of an
  entry below the top at the top's `pos`, except entries of `Type`; false if the stack is empty.
- `above::<Type>(mask, pos)`: whether `reach(Type, mask)` holds the `nont` of an entry at `pos`, except entries of
  `Type`; for a call at `pos` that has no entry.
- Only entries whose group has a marked variant ([STATIC](./ARCH_STATIC_ANALYSIS.md)) can be `E` or count for
  `reach`: no other call reads their seed. So `Matcher` makes no entry for a call whose group has no marked variant
  (`LEFTREC`) below a running call: it `seek`s, to read a running seed of its type, and `count` and `uncount`
  charge its cost to the top as `pop(memo)` would.

Testing: fuzz op stream => check `trypush`, `seek`, `pop`, `top` and `reach` against a naive rebuild on op stream
