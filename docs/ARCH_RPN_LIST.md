# RPN List

We store tags in RPN (reverse Polish notation) on a backward-linked list: a node's tag follows its children's tags.

Performance requirements:
- Constant amortized time per operation; constant space per checkpoint
- `Checkpoint: Copy + PartialEq`
- Backward links only `struct RPNNode<V> { prv: NodeId, val: V }`
  with `struct Checkpoint { len: usize, cur: NodeId, nxt: NodeId }`: after `cur`, in front of `nxt`, at count `len`

Functionality: new and finalize
`RPNList::<V>::new() -> Self`; `Checkpoint::default()` is the front of the empty list
`RPNList::<V>::finalize(self) -> RPNReader<V>`, where `RPNReader<V>: Iterator<Item=V>` reads from the last value

Functionality: push, checkpoint and undo
`RPNList::<V>::push(&mut self, v: V, at: &mut Checkpoint)`
`RPNList::<V>::ckpt(&self, at: Checkpoint) -> Checkpoint`
`RPNList::<V>::undo(&mut self, at: Checkpoint)`
`RPNList::<V>::renew(&self, at: Checkpoint) -> Checkpoint`

Functionality: replay in place
`RPNList::<V>::splicer(self) -> RPNSplicer<V>`
`RPNSplicer::<V>::next(&mut self) -> Option<V>`
`RPNSplicer::<V>::splice(&mut self, other: RPNList<V>)`
`RPNSplicer::<V>::finalize(self) -> RPNReader<V>`

Semantics (over the operation stream):
- `push(v, C)`: puts `v` after `C.cur`, in front of `C.nxt`; `C` then points after `v`.
- `ckpt(C)`: `C`'s point, in front of the first value pushed since `C`, else in front of `C.nxt`.
  Checkpoints made after `C` stay valid for `push` only.
- `undo(C)`: removes the values pushed since `C`. Invalidates checkpoints made after `C`.
- `renew(C)`: `C`'s point at the current count, valid for `undo` again; `*` and `+` hand on their first item's
  end this way.
- `next()` on a splicer: the values from last to first, as `RPNReader` reads them, the values put in included.
- `splice(L)`: puts `L`'s values in place of the value `next` returned last, so they are read next, from last to
  first; requires a `next` since the start or the last `splice`.
- `finalize()`: an `RPNReader` over the list with the values put in.

Tags:
- `Text(str)` a regex's match; `Case(VIx)` after a variant's items, the `VIx` of the piece that matched
  ([ELABORATE](./ARCH_ELABORATE.md)); `Hole`, `Tail`, `Grow` memo hits
  ([MEMO](./ARCH_MEMO.md)), which `Matcher::end` replaces by their replay with `splice`. `Tail` and `Grow` hold only
  their place in `Matcher::rpl`, so a tag takes 24 bytes.
- `?`: its item, then `Many(n)`. `*`, `+`: `Open`, the items, each in front of the one before, then `Many(n)`.
- `&`, `!`: nothing; `look` undoes their item's tags.
- Nothing is pushed before a seed read ([LEFTREC](./ARCH_LEFTREC.md)): a leading ([STATIC](./ARCH_STATIC_ANALYSIS.md))
  `?`, `*` or `+` pushes nothing if it matches nothing, its `Many(n)` goes to its unit's end in item order, and its
  `Open` goes after its first item if that item can read a seed.

Testing: fuzz op stream => check against naive rebuild on op stream
