# Prefix Reuse

The variants of one group often start alike, as in `A "+" B | A "-" B`. When the first misses at `"+"`, the second matches `A` again from the same place. Prefix reuse keeps the tags the first matched, so the second skips them.

## Old Tags

A rewind keeps the tags it goes back over as **old tags**, past the chain's current point.
- Any push drops them, and so does the end of every call: only attempts inside one running call share them.

## Reuse

Only the first old tag can be kept, and only when it was matched from the current place:
- a call keeps an old `Variant` of its variant group whose call recorded no message, or an old `Hole` of that group ([hot cache](HOTCACHE.md))
- a regex that matches keeps an old `Text` with the same text, so the old tags after it stay for the next element

Keeping an old tag moves the current point past it and its inner tags, and eats its text: the call does not run again.
