use crate::automaton;
use crate::syntax::{Elem, Grammar};
use proc_macro2::{Literal, TokenStream};
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;

/// **emit** phase 1 of the grammar
/// - `grammar` the checked grammar
/// - `@return` `impl MatchType` and one `impl MatchVariant` per variant
pub fn emit(grammar: &Grammar) -> TokenStream {
    let implement = implement(grammar);
    let singles = (0..grammar.cases.len()).map(|case| single(grammar, case));
    quote! { #implement #(#singles)* }
}

/// **implement** `impl MatchType` of the grammar
/// - `grammar` the checked grammar
/// - `@return` the impl: the variant names, and `variant` calling each variant's `MatchVariant`, panicking past them
fn implement(grammar: &Grammar) -> TokenStream {
    let title = &grammar.title;
    let name = title.to_string();
    let (ig, tg, wc) = grammar.param.split_for_impl();
    let names = grammar.cases.iter().map(|case| case.title.to_string());
    let calls = (0..grammar.cases.len()).map(|case| {
        let case = Literal::u16_unsuffixed(case as u16);
        quote!(#case => <Self as ::peggen::MatchVariant<#case>>::variant(m),)
    });
    quote! {
        impl #ig ::peggen::MatchType for #title #tg #wc {
            const VNAME: &'static [&'static str] = &[#(#names),*];
            fn variant(m: &mut ::peggen::Matcher<'_>, vix: ::peggen::VIx) -> ::peggen::Failable {
                match vix.get() {
                    #(#calls)*
                    _ => ::core::panic!("peggen: {:?} is past the last variant of {}", vix, #name),
                }
            }
        }
    }
}

/// **single** `impl MatchVariant<N>` of one case
/// - `grammar` the checked grammar
/// - `case` the case, by place `N`
/// - `@return` the impl, whose `variant` matches the case's sequence
fn single(grammar: &Grammar, case: usize) -> TokenStream {
    let title = &grammar.title;
    let (ig, tg, wc) = grammar.param.split_for_impl();
    let steps = sequence(grammar, &grammar.cases[case].parse.items);
    let place = Literal::u16_unsuffixed(case as u16);
    quote! {
        impl #ig ::peggen::MatchVariant<#place> for #title #tg #wc {
            fn variant(m: &mut ::peggen::Matcher<'_>) -> ::peggen::Failable {
                #steps
                ::peggen::Failable::Pass
            }
        }
    }
}

/// **sequence** statements that match a sequence
/// - `grammar` the checked grammar
/// - `elems` the sequence
/// - `@return` one statement per element, each returning `Miss` from the variant if its element misses
fn sequence(grammar: &Grammar, elems: &[Elem]) -> TokenStream {
    let steps = elems.iter().map(|elem| express(grammar, elem));
    quote! { #(if let ::peggen::Failable::Miss = #steps { return ::peggen::Failable::Miss; })* }
}

/// **express** the expression that matches one element
/// - `grammar` the checked grammar
/// - `elem` the element; an `@{…}` group's `mask` is spanned at its path, so a wrong name fails to compile there
/// - `@return` a `literal`, `regex` or `choose` call, or a group's block, giving its `Failable`
fn express(grammar: &Grammar, elem: &Elem) -> TokenStream {
    match elem {
        Elem::Plain(text) => quote!(m.literal(#text)),
        Elem::Regex(text) => {
            let regex = automaton::compile(text).unwrap_or_else(syn::Error::into_compile_error);
            quote!({
                static PEGGEN_REGEX: ::peggen::Regex = #regex;
                m.regex(&PEGGEN_REGEX)
            })
        }
        Elem::Field(_, ty) => quote!(m.choose::<#ty, 0>()),
        Elem::Typed(path, names) => {
            let ty = if path.is_ident(&grammar.title) { quote!(Self) } else { quote!(#path) };
            if names.is_empty() {
                return quote!(m.choose::<#ty, 0>());
            }
            let names = names.iter().map(|name| name.to_string());
            let set = quote_spanned!(path.span()=> { ::peggen::mask::<#path>(&[#(#names),*]) });
            quote!(m.choose::<#ty, #set>())
        }
        Elem::Bound(_, group) | Elem::Group(group) => {
            let inner = sequence(grammar, &group.inner);
            quote!({ #inner ::peggen::Failable::Pass })
        }
    }
}
