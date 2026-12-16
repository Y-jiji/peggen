use crate::Matcher;
use alloc::vec::Vec;
use core::ops::Range;
use hashbrown::HashMap;
use rustc_hash::FxBuildHasher;

/// **Tag** one matched element; a node's tag follows its children's tags (RPN).
/// * `Text` a regex match: the matched slice.
/// * `Case` a variant's match: its `VIx`, after its items' tags; its place in the reading order gives its type.
/// * `Many` how many items a repetition or a `?` matched.
/// * `Open` before a `*` or `+`'s items, which follow it last to first.
/// * `Hole` a memoized call's match, in place of its tags: the call and its start; `Matcher::end` runs it again.
/// * `Tail` a memoized repetition tail, in place of its items' tags: separator, item, start and item count;
///   `Matcher::end` runs them again.
/// * `Grow` a stored growth tail, in place of its rounds' tags: the growth, its start, the seed's variant and end,
///   and the round count; `Matcher::end` runs them again.
#[derive(Debug, Clone, Copy)]
pub enum Tag<'a> {
    Text(&'a str),
    Case(VIx),
    Many(usize),
    Open,
    Hole(fn(&mut Matcher<'a>) -> Failable, usize),
    Tail(fn(&mut Matcher<'a>) -> Failable, fn(&mut Matcher<'a>) -> Failable, usize, usize),
    Grow(fn(&mut Matcher<'a>, usize, VIx, usize, usize) -> Failable, usize, VIx, usize, usize),
}

/// A variant's declaration index within its type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VIx(pub u16);

/// A type's number: one FNV-1a hash of its name, worked out in const evaluation; types differ unless the hash collides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct TIx(pub(crate) u64);

impl TIx {
    /// The type named `title`: FNV-1a over the bytes of `title`.
    pub(crate) const fn of(title: &str) -> TIx {
        const PRIME: u64 = 0x0000_0100_0000_01B3;
        let mut hash: u64 = 0xCBF2_9CE4_8422_2325;
        let bytes = title.as_bytes();
        let mut place = 0;
        while place < bytes.len() {
            hash = (hash ^ bytes[place] as u64).wrapping_mul(PRIME);
            place += 1;
        }
        TIx(hash)
    }
}

/// **Failable** how matching an element ended; the caller can always roll back or go on.
/// * `Success` matched; the next element goes on from here.
/// * `Mismatch` no match before `%`; the choice tries the next variant.
/// * `Failure` an element after `%` failed, or a nested call escalated; the choice tries the `#[error]` variants
///   right after the failed one, and escalates if none matches. Inside an `#[error]` pattern it becomes `Mismatch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failable {
    Success,
    Mismatch,
    Failure,
}

/// One recorded message: the input it covers, its kind and its text.
#[derive(Debug, Clone, Copy)]
pub struct ErrorMsg<'a> {
    pub span: &'a str,
    pub kind: ErrorKind,
    pub text: &'static str,
}

/// **ErrorKind** what a message reports.
/// * `Error` an `#[error]` variant matched `span`, and parsing went on.
/// * `Fatal` the parse stopped: `span` is the input left, from where the start rule ended or failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    Error,
    Fatal,
}

impl<'a> ErrorMsg<'a> {
    /// Line and column of the start of `span` inside `input`, both from 1; the column counts chars.
    /// Panics if `span` is not inside `input`.
    /// Caller obligation: `input` is the string given to `parse`.
    pub fn locate(&self, input: &str) -> (usize, usize) {
        let base = input.as_ptr() as usize;
        let from = (self.span.as_ptr() as usize).wrapping_sub(base);
        let inside = from <= input.len() && self.span.len() <= input.len() - from && input.is_char_boundary(from);
        assert!(inside, "peggen: `ErrorMsg::locate` got an input that does not hold this message's span");
        let head = &input[..from];
        let line = head.matches('\n').count() + 1;
        let column = head.rsplit('\n').next().unwrap_or("").chars().count() + 1;
        (line, column)
    }
}

/// **Memo** what `Matcher` keeps for docs/ARCH_MEMO.md; `default` keeps nothing.
/// * `tab` per (type, group, start): how the call ended, where, and its messages in `msg`.
/// * `rep` per (item, separator, position) a repetition's item ended at: the rest of the run.
/// * `grw` per (type, group, seed end) of a direct growth: the rest of the growth.
/// * `msg` the stored messages, each run's or growth's copied once.
/// * `hit` whether a `Hole`, `Tail` or `Grow` tag was ever pushed.
#[derive(Default)]
pub(crate) struct Memo<'a> {
    pub(crate) tab: HashMap<(TIx, u128, usize), (Failable, usize, Range<usize>), FxBuildHasher>,
    pub(crate) rep: HashMap<(usize, usize, usize), RepeatTail, FxBuildHasher>,
    pub(crate) grw: HashMap<(TIx, u128, usize), GrowthTail, FxBuildHasher>,
    pub(crate) msg: Vec<ErrorMsg<'a>>,
    pub(crate) hit: bool,
}

/// **RepeatTail** the rest of a repetition from one of its item ends.
/// * `end` where its last item ends.
/// * `cnt` how many items.
/// * `msg` their messages in `Memo::msg`.
pub(crate) struct RepeatTail {
    pub(crate) end: usize,
    pub(crate) cnt: usize,
    pub(crate) msg: Range<usize>,
}

/// **GrowthTail** the rest of a direct growth from one of its seed ends.
/// * `var` its last seed's variant.
/// * `end` its last seed's end.
/// * `cnt` how many rounds.
/// * `msg` their messages in `Memo::msg`.
pub(crate) struct GrowthTail {
    pub(crate) var: VIx,
    pub(crate) end: usize,
    pub(crate) cnt: usize,
    pub(crate) msg: Range<usize>,
}
