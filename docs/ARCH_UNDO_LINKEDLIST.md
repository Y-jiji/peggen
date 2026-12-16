# Time Travel LinkedList (TTLL)

We designed a retroactive linked list. 

Performance requirements: 
- Constant space checkpoint / No extra O(OPS) log state
- Constant time per operation
- `Checkpoint: Copy`
- Singly linked list `pub struct TTLNode<V> { nxt: NodeId, val: TTLVal<V> }`
  with `pub enum TTLVal<V> { Item(V), Copy(NodeId, NodeId) }`

Functionality: new and finalize
`TTLList::<V>::new() -> Self`
`TTLList::<V>::finalize(self) -> impl Iterator<Item=V>`

Functionality: retroactive copy / push / unlink
`TTLList::<V>::copy(&mut self, seg: Checkpoint, ckpt: &mut Checkpoint) -> NodeId`
`TTLList::<V>::push(&mut self, v: V, ckpt: &mut Checkpoint) -> NodeId`
`TTLList::<V>::unlink(&mut self, ckpt: &mut Checkpoint)`

Functionality: checkpoint and undo
`TTLList::<V>::ckpt(&self) -> Checkpoint`
`TTLList::<V>::undo(&mut self, ckpt: Checkpoint)`

Semantics (over the operation stream):
- `push(v, C)`: `v` goes after values created before `C = ckpt()`, before values created after.
  Invalidates checkpoints generated after `C`.
- `copy(S, C)`: like `push`; the element reads as what `unlink(S)` would remove at that time.
- `unlink(C)`: removes values created from `C = ckpt()` through the last operation taking `C`.
  Invalidates checkpoints generated after `C`.
- `undo(C)`: back to right after the last operation taking `C`, else to `C = ckpt()`.
  Invalidates checkpoints generated after that point.
- A duplicate of `C` shares `C`'s history up to the duplication.
- `finalize` reads copies as their values.

Testing: fuzz op stream => check against naive rebuild on op stream
