# Call Stack (STK)

Performance requirements:
- Constant space per entry
- Constant time per operation, except `trypush`, which may visit the entries at its position

Functionality: enter and leave
`CallStack::trypush(&mut self, nont: TIx, mask: u128, pos: usize, err: usize, ppn: Checkpoint)`
`    -> Result<Option<(usize, usize, Checkpoint)>, ()>`
`CallStack::pop(&mut self) -> (usize, usize, Checkpoint, bool)`

Functionality: seed and read
`CallStack::seed(&mut self, var: VIx, end: usize, err: usize, ppn: Checkpoint)`
`CallStack::top(&self) -> Option<(usize, usize, usize, Checkpoint, usize)>`

Semantics (over the operation stream):
- An entry made by `trypush(nont, mask, pos, err, ppn)` keeps its `nont`, `mask` and `pos`. Its
  `(var, end, err, ppn)` is that of the last `seed` taken with it on top, else `(none, pos, err, ppn)`.
- `trypush(nont, mask, pos, err, ppn)`: requires `pos ≥ T.pos` for the top `T`, if any. Let `E` be the latest
  entry on the stack with this `nont` and `pos`. The first rule that holds:
  1. `mask ⊄ E.mask`: returns `Err(())`.
  2. `E.var ∈ mask`: returns `Ok(Some((E.end, E.err, E.ppn)))`.
  3. `mask = E.mask`: returns `Err(())`.
  4. No such `E`, or otherwise: makes an entry and returns `Ok(None)`.
- `seed(var, end, err, ppn)`: requires `var ∈ T.mask` and `end > T.end` for the top `T`.
- `pop()`: removes the top `T`; returns `(T.end, T.err, T.ppn)`, and whether a `trypush` taken since `T`'s making
  had an `E` made before `T`.
- `top()`: returns `(T.pos, T.end, T.err, T.ppn, count)` for the top `T`, where `count` is how many `trypush`es had
  `E = T`; none if the stack is empty.

Testing: fuzz op stream => check `trypush`, `pop` and `top` against a naive rebuild on op stream
