mod syntax;
mod check;
mod matching;
mod assembling;
mod automaton;

use proc_macro::TokenStream;

/// **peggen** makes a parser of an enum or a struct from its rules
/// A `%` commits the rest of its sequence. On escalation, the parser tries the adjacent
/// `#[error("message" : …)]` variants in order from the same starting position.
/// - `attr` accepts `root`, `extra = T` and `space = r"…"`. With space, `trim` takes `start`, `end` or `neither`.
///   Omitting `trim` trims both ends. Adding `nullable` allows an empty match and restricts the type to root use.
///   With the `fuzz` feature, `fuzz` enables this type as a generation entry independently of `root`.
/// - `item` an enum of `#[parse(…)]` variants and their handlers, or a struct with one `#[parse(…)]` rule
/// - `@return` the item without its rules, then its static `TypeInfo`, `PatternInfo`, `Pattern` if `root`, and
///   `Assemble` in one `const _` block
#[proc_macro_attribute]
pub fn peggen(attr: TokenStream, item: TokenStream) -> TokenStream {
    let mut item = syn::parse_macro_input!(item as syn::Item);
    let output = syntax::grammar(attr.into(), &mut item).and_then(|mut grammar| {
        check::check(&mut grammar)?;
        Ok((matching::emit(&grammar)?, assembling::emit(&grammar)))
    });
    match output {
        Ok((phase1, phase2)) => quote::quote! { #item const _: () = { #phase1 #phase2 }; }.into(),
        Err(error) => {
            let error = error.to_compile_error();
            quote::quote! { #item #error }.into()
        }
    }
}
