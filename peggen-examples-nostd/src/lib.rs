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
    use alloc::{string::String, vec::Vec};
    use peggen::ErrorMsg;
    use rand::Rng;

    /// Removes one random char of `text` a third of the time, so that some valid texts become invalid.
    pub fn mangle(rng: &mut impl Rng, text: &mut String) {
        let count = text.chars().count();
        if count > 0 && rng.random_ratio(1, 3) {
            let (at, _) = text.char_indices().nth(rng.random_range(0..count)).unwrap();
            text.remove(at);
        }
    }

    /// Each message as its line and column in `input`, and its text.
    pub fn located(input: &str, messages: Vec<ErrorMsg>) -> Vec<((usize, usize), &'static str)> {
        messages.iter().map(|message| (message.locate(input), message.text)).collect()
    }
}
