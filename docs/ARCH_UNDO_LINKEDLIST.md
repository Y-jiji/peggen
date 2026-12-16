# Time Travel LinkedList (TTLL)

We designed a retroactive linked list. 

Performance requirements: 
- Constant space checkpoint / No extra O(OPS) log state
- Constant time per operation
- `Checkpoint: Copy + PartialEq`; equal valid checkpoints act alike under every operation
- Singly linked list `pub struct TTLNode<V> { nxt: NodeId, val: TTLVal<V> }`
  with `pub enum TTLVal<V> { Item(V), Copy(NodeId, NodeId) }`

Functionality: new and finalize
`TTLList::<V>::new() -> Self`
`TTLList::<V>::finalize(self) -> TTLReader<V>`, where `TTLReader<V>: Iterator<Item=V>`

Functionality: retroactive copy / push / unlink
`TTLList::<V>::copy(&mut self, seg: Checkpoint, ckpt: &mut Checkpoint) -> NodeId`
`TTLList::<V>::push(&mut self, v: V, ckpt: &mut Checkpoint) -> NodeId`
`TTLList::<V>::unlink(&mut self, ckpt: &mut Checkpoint)`

Functionality: checkpoint and undo
`TTLList::<V>::ckpt(&self) -> Checkpoint`
`TTLList::<V>::undo(&mut self, ckpt: Checkpoint)`

Semantics (over the operation stream):
- A checkpoint's making is the stream length when it was made; duplicates and checkpoints made at equal
  lengths share a making. "Generated after" compares makings.
- `push(v, C)`: `v` goes after values created before `C = ckpt()`, before values created after.
  Invalidates checkpoints generated after `C`.
- `copy(S, C)`: like `push`; the element reads as what `unlink(S)` would have removed right after the last
  operation taking `S`.
- `unlink(C)`: removes values created from `C = ckpt()` through the last operation taking `C`.
  Requires that no operation took a checkpoint sharing `C`'s making since. Invalidates checkpoints generated after `C`.
- `undo(C)`: back to right after the last operation taking `C`, else to `C = ckpt()`.
  Invalidates checkpoints generated after that point, and those that took an operation after it.
- A duplicate of `C` shares `C`'s history up to the duplication.
- `finalize` reads copies as their values.

Testing: fuzz op stream => check against naive rebuild on op stream
