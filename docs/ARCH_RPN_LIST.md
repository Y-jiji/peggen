# RPN List

A list of tags in reverse Polish notation, linked backward only: each node points to the one before it, and reading
starts at the last node.

Performance requirements:
- Constant amortized time per operation; constant space per checkpoint
- `Checkpoint: Copy + PartialEq`
- Backward links only `struct RPNNode<V> { prv: NodeId, val: V }`
- `struct Checkpoint { len: usize, cur: NodeId, nxt: NodeId }`: a point after `cur`, in front of `nxt` (none: the
  front, the end), and the node count

Functionality: new and finalize
`RPNList::<V>::new() -> Self`; `Checkpoint::default()` is the front of the empty list
`RPNList::<V>::finalize(self) -> RPNReader<V>`, where `RPNReader<V>: Iterator<Item=V>`

Functionality: push, checkpoint and undo
`RPNList::<V>::push(&mut self, v: V, at: &mut Checkpoint)`
`RPNList::<V>::ckpt(&self, at: Checkpoint) -> Checkpoint`
`RPNList::<V>::undo(&mut self, at: Checkpoint)`

Semantics:
- `push(v, C)`: puts `v` after `C.cur`, in front of `C.nxt`; `C` then points after `v` and holds the current count.
- `ckpt(C)`: `C`'s point, in front of the first value pushed since `C`, else in front of `C.nxt`; it holds the
  current count. Checkpoints made after `C` can no longer be undone to; they can still be pushed at.
- `undo(C)`: removes the values pushed since `C`. Invalidates checkpoints made after `C`.
- `finalize`: reads the values from last to first.
- The matcher keeps one current checkpoint, pushes through it, and copies it as a snapshot.

Use in `repeat` (`*`, `+`):
- It pushes an `Open` tag first, so its later items land after `Open`, never in front of the first value of an
  enclosing run.
- A leading one whose item can read a seed pushes its first item, then `Open` ([STATIC](./ARCH_STATIC_ANALYSIS.md)).
  A leading one that matches nothing pushes nothing: it undoes its `Open`.
- `F` is the point after `Open`. Each item, or a tail hit's `Tail`, starts at `I = F`; a failed one is `undo(I)`;
  then `F = ckpt(I)`.
- `E` is the point after the first item after `Open` that pushed a value, else `F`. The rest continues at `E`;
  `Many(n)` is pushed there, or, for a leading one, at its unit's end ([ARCH](./ARCH.md) Tags).
- Read from the end: `Many(n)`, the items first to last, then `Open`; with `Open` after the first item, that item
  comes after `Open`.

Testing: fuzz op stream => check against a naive rebuild on op stream
