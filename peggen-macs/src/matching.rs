use crate::automaton;
use crate::syntax::{Elem, Grammar};
use proc_macro2::{Literal, TokenStream};
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;

/// **emit** phase 1 of the grammar
/// - `grammar` the checked grammar
/// - `@return` `impl Match`, whose `INFO` holds each variant's place, name, and a closure that matches its sequence
pub fn emit(grammar: &Grammar) -> TokenStream {
    let title = &grammar.title;
    let (ig, tg, wc) = grammar.param.split_for_impl();
    let vars = grammar.cases.iter().enumerate().map(|(numb, case)| {
        let (numb, name) = (Literal::u8_unsuffixed(numb as u8), case.title.to_string());
        let steps = sequence(grammar, &case.parse.items);
        quote!(::peggen::VariantInfo { numb: #numb, name: #name, func: |m| { #steps ::peggen::Failable::Pass } })
    });
    quote! {
        impl #ig ::peggen::Match for #title #tg #wc {
            const INFO: ::peggen::TypeInfo = ::peggen::TypeInfo { vars: &[#(#vars),*] };
        }
    }
}

/// **sequence** statements that match a sequence
/// - `grammar` the checked grammar
/// - `elems` the sequence
/// - `@return` one statement per element, each returning `Miss` from the variant's closure if its element misses
fn sequence(grammar: &Grammar, elems: &[Elem]) -> TokenStream {
    let steps = elems.iter().map(|elem| express(grammar, elem));
    quote! { #(if let ::peggen::Failable::Miss = #steps { return ::peggen::Failable::Miss; })* }
}

/// **express** the expression that matches one element
/// - `grammar` the checked grammar
/// - `elem` the element; a call's group comes from `all` or `select` in a `const` block spanned at its path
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
        Elem::Field(_, ty) => quote!(m.choose(const { &<#ty as ::peggen::Match>::INFO.all() })),
        Elem::Typed(path, names) => {
            let ty = if path.is_ident(&grammar.title) { quote!(Self) } else { quote!(#path) };
            let info = quote!(<#ty as ::peggen::Match>::INFO);
            let group = match names.is_empty() {
                true => quote_spanned!(path.span()=> const { &#info.all() }),
                false => {
                    let names = names.iter().map(|name| name.to_string());
                    quote_spanned!(path.span()=> const { &#info.select(&[#(#names),*]) })
                }
            };
            quote!(m.choose(#group))
        }
        Elem::Bound(_, group) | Elem::Group(group) => {
            let inner = sequence(grammar, &group.inner);
            quote!({ #inner ::peggen::Failable::Pass })
        }
    }
}
