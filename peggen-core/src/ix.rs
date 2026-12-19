use crate::Matcher;

/// **Tag** one matched element; a node's tag follows its children's tags (RPN).
/// * `Text` a regex match: the matched slice.
/// * `Case` a variant's match: its `VIx`, after its items' tags; its place in the reading order gives its type.
/// * `Many` how many items a repetition or a `?` matched.
/// * `Open` before a `*` or `+`'s items, which follow it last to first.
/// * `Hole` a memoized call's match, in place of its tags: the call and its start; `Matcher::end` runs it again.
/// * `Tail` a memoized repetition tail, in place of its items' tags: its place in `Matcher::rpl`; `Matcher::end`
///   runs it again.
/// * `Grow` a stored growth tail, in place of its rounds' tags: its place in `Matcher::rpl`; `Matcher::end` runs it
///   again.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Tag<'a> {
    Text(&'a str),
    Case(VIx),
    Many(usize),
    Open,
    Hole(fn(&mut Matcher<'a>) -> Failable, usize),
    Tail(usize),
    Grow(usize),
}

/// A variant's place among its type's pieces (docs/ARCH_ELABORATE.md), in declaration order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VIx(u16);

impl VIx {
    /// Its place among its type's variants, the `VIX` of its `MatchVariant`, which generated `variant` dispatches on.
    #[inline]
    pub const fn get(self) -> u16 {
        self.0
    }

    /// Its bit in a group.
    #[inline]
    pub(crate) const fn bit(self) -> u128 {
        1 << self.0
    }

    /// The variant of the lowest bit of `set`. Panics if `set` is `0`.
    #[inline]
    pub(crate) const fn low(set: u128) -> VIx {
        assert!(set != 0, "peggen: `VIx::low` got an empty group");
        VIx(set.trailing_zeros() as u16)
    }

    /// The `#[error]` variants of `errs` right after the last piece of its variant, `ties` holding each piece but the
    /// first, up to the next variant not in `errs`, as bits.
    #[inline]
    pub(crate) const fn after(self, errs: u128, ties: u128) -> u128 {
        let from = self.0 as u32 + 1;
        if from >= 128 {
            return 0;
        }
        let from = from + (!((ties & !errs) >> from)).trailing_zeros();
        if from >= 128 {
            return 0;
        }
        let width = (!(errs >> from)).trailing_zeros();
        let run = if width >= 128 { u128::MAX } else { (1u128 << width) - 1 };
        run << from
    }
}

/// A type's number: one FNV-1a hash of its name, worked out in const evaluation; types differ unless the hash collides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TIx(u64);

impl TIx {
    /// The type named `title`: FNV-1a over the bytes of `title`.
    pub const fn of(title: &str) -> TIx {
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

    /// Whether both name one type; `==` in const evaluation.
    #[inline]
    pub(crate) const fn same(self, other: TIx) -> bool {
        self.0 == other.0
    }

    /// Whether it sorts before `other`; `<` in const evaluation.
    pub(crate) const fn before(self, other: TIx) -> bool {
        self.0 < other.0
    }

    /// Its slot in an open-addressing table of `size` slots.
    pub(crate) const fn slot(self, size: usize) -> usize {
        (self.0 % size as u64) as usize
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
