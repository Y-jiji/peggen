mod syntax;
mod check;
mod matching;
mod assembling;
mod automaton;

use proc_macro::TokenStream;

/// **peggen** makes a parser of an enum or a struct from its `#[parse(…)]` rules
/// - `attr` `space = r"…"` with at most one `trim = start` or `trim = end` (none trims both ends), `extra = T`, `root`
/// - `item` an enum with one `#[parse(…)]` per variant, or a struct with one `#[parse(…)]` after `#[peggen]`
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
