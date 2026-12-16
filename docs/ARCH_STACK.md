# Call Stack (STK)

Performance requirements:
- Constant space per entry
- Constant time per operation, except `trypush` / `reach`, which may visit the entries at its position

Functionality: enter and leave
`CallStack::trypush(&mut self, nont: TIx, mask: u128, pos: usize, err: usize, rpn: Checkpoint)`
`    -> Result<Option<usize>, ()>`
`CallStack::pop(&mut self, memo: bool) -> (usize, usize, Checkpoint, bool)`

Functionality: change the top
`CallStack::seed(&mut self, var: VIx, end: usize, err: usize, rpn: Checkpoint)`
`CallStack::count(&mut self, varcnt: usize)`

Functionality: queries
`CallStack::top(&self) -> Option<(usize, usize, usize, Checkpoint, usize, usize)>`
`CallStack::reach::<Type: Match>(&self, mask: u128) -> bool`

Semantics (over the operation stream):
- An entry made by `trypush(nont, mask, pos, err, rpn)` keeps its `nont`, `mask` and `pos`. Its
  `(var, end, err, rpn)` is that of the last `seed` taken with it on top, else `(none, pos, err, rpn)`.
  Its `varcnt` is 0 when made.
- `trypush(nont, mask, pos, err, rpn)`: requires `pos ≥ T.pos` for the top `T`, if any. Let `E` be the latest
  entry on the stack with this `nont` and `pos`. The first rule that holds:
  1. `mask ⊄ E.mask`: returns `Err(())`.
  2. `E.var ∈ mask`: returns `Ok(Some(E.end))`; the caller reads `E`'s seed in place.
  3. `mask = E.mask`: returns `Err(())`.
  4. No such `E`, or otherwise: makes an entry and returns `Ok(None)`.
- `seed(var, end, err, rpn)`: requires `var ∈ T.mask` and `end > T.end` for the top `T`.
- `count(varcnt)`: adds `varcnt` to the top's `varcnt`; does nothing if the stack is empty.
- `pop(memo)`: removes the top `T` and adds to the new top's `varcnt`, if any, `1` if `memo`, else `T.varcnt`;
  returns `(T.end, T.err, T.rpn)`, and whether a `trypush` taken since `T`'s making had an `E` made before `T`.
- `top()`: returns `(T.pos, T.end, T.err, T.rpn, hitcnt, T.varcnt)` for the top `T`, where `hitcnt` is how many
  `trypush`es had `E = T`; none if the stack is empty.
- `reach::<Type>(mask)`: whether `Type` with `mask` can expand, before consuming input, to the `nont` of an entry
  at the top's `pos`. `Type` with `mask` expands through its variants in `mask` and the `#[error]` variants right
  after each; each call they make before consuming input expands with its own group, directly or through other
  calls, as static analysis computes. Entries of `Type` whose `mask` is larger than `mask` do not count. False if
  the stack is empty.

Testing: fuzz op stream => check `trypush`, `pop`, `top` and `reach` against a naive rebuild on op stream
