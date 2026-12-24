#![no_std]
extern crate alloc;

pub mod calc;
pub mod json;

use bumpalo::Bump;

/// Moves `value` into `bump`: the group closure for a recursive field, in place of `Box::new`.
fn arena<'b, Ty>(value: Ty, bump: &mut &'b Bump) -> &'b Ty {
    Bump::alloc(*bump, value)
}

#[cfg(test)]
mod fixture {
    use alloc::{borrow::Cow, vec::Vec};
    use peggen::ErrorMsg;
    use rand::{Rng, seq::IteratorRandom};

    /// **mangle** removes a non-whitespace character a third of the time
    /// - `rng` the random source for edits
    /// - `text` the generated input
    /// - `@return` the borrowed input or its edited copy
    pub fn mangle<'a>(rng: &mut impl Rng, text: &'a str) -> Cow<'a, str> {
        let mut result = Cow::Borrowed(text);
        if rng.random_ratio(1, 3)
            && let Some((at, _)) = text.char_indices().filter(|(_, ch)| !ch.is_whitespace()).choose(rng)
        {
            result.to_mut().remove(at);
        }
        result
    }

    /// Each message as its line and column in `input`, and its text.
    pub fn located(input: &str, messages: Vec<ErrorMsg>) -> Vec<((usize, usize), &'static str)> {
        messages.iter().map(|message| (message.locate(input), message.text)).collect()
    }
}
