use crate::automaton;
use crate::elaborate::ElaboratedVariant;
use crate::syntax::{Apply, Elem, Grammar, Group};
use proc_macro2::{Literal, TokenStream};
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;

/// **emit** phase 1 of the grammar
/// - `grammar` the checked grammar
/// - `variants` its elaborated variants
/// - `@return` `static PEGGEN_SPACE` if `space` is set, then `impl Match`, whose `INFO` holds `variants` and space
pub fn emit(grammar: &Grammar, variants: &[ElaboratedVariant]) -> TokenStream {
    let title = &grammar.title;
    let (ig, tg, wc) = grammar.param.split_for_impl();
    let vars = variants.iter().enumerate().map(|(numb, variant)| {
        let (numb, name) = (Literal::u8_unsuffixed(numb as u8), grammar.cases[variant.owner].title.to_string());
        let steps = sequence(grammar, &variant.items);
        quote!(::peggen::VariantInfo { numb: #numb, name: #name, func: |m| { #steps ::peggen::Failable::Pass } })
    });
    let setup = &grammar.setup;
    let (decl, space) = match &setup.space {
        Some(text) => {
            let regex = automaton::compile(text).unwrap_or_else(syn::Error::into_compile_error);
            let decl = quote!(static PEGGEN_SPACE: ::peggen::Regex = #regex;);
            (decl, quote!(::core::option::Option::Some(&PEGGEN_SPACE)))
        }
        None => (TokenStream::new(), quote!(::core::option::Option::None)),
    };
    let (trimhead, trimtail) = (setup.start, setup.trail);
    quote! {
        #decl
        impl #ig ::peggen::Match for #title #tg #wc {
            const INFO: ::peggen::TypeInfo = ::peggen::TypeInfo {
                vars: &[#(#vars),*],
                space: #space,
                trimhead: #trimhead,
                trimtail: #trimtail,
            };
        }
    }
}

/// **sequence** statements that match a sequence
/// - `grammar` the checked grammar
/// - `elems` the sequence
/// - `@return` per element, a statement returning `Miss` if it misses; between two, `m.skip` unless `_` is there
fn sequence(grammar: &Grammar, elems: &[Elem]) -> TokenStream {
    let skip = grammar.setup.space.as_ref().map(|_| quote!(m.skip(&PEGGEN_SPACE);));
    let (mut glued, mut steps) = (true, TokenStream::new());
    for elem in elems {
        if let Elem::Glued = elem {
            glued = true;
            continue;
        }
        if !glued {
            steps.extend(skip.clone());
        }
        let step = express(grammar, elem);
        steps.extend(quote!(if let ::peggen::Failable::Miss = #step { return ::peggen::Failable::Miss; }));
        glued = false;
    }
    steps
}

/// **express** the expression that matches one element
/// - `grammar` the checked grammar
/// - `elem` the element; a call's group comes from `all` or `select` in a `const` block spanned at its path
/// - `@return` a `literal`, `regex` or `choose` call, or what `grouped` gives for a group, giving its `Failable`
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
        Elem::Bound(_, group) | Elem::Group(group) => grouped(grammar, group),
        Elem::Glued => quote!(::peggen::Failable::Pass),
    }
}

/// **grouped** the expression that matches a group
/// - `grammar` the checked grammar
/// - `group` the group: `?` to `m.maybe`; `&`, `!`, a lacked `?` or `*` to `m.look`; `*`, `+` to `m.repeat`
/// - `@return` a block, or a `maybe` or `repeat` call on closures that each match an item, giving its `Failable`
fn grouped(grammar: &Grammar, group: &Group) -> TokenStream {
    let inner = sequence(grammar, &group.inner);
    let item = quote!(|m| { #inner ::peggen::Failable::Pass });
    let fold = match &group.apply {
        Apply::Plain | Apply::Close(_) | Apply::Given(_) => return quote!({ #inner ::peggen::Failable::Pass }),
        Apply::Maybe(_) => return quote!(m.maybe(#item)),
        Apply::Looks(want) => return quote!(m.look(#want, #item)),
        Apply::Lacks(_) | Apply::Zeros(_) => return quote!(m.look(false, #item)),
        Apply::Folds(fold) => fold,
    };
    let skip = grammar.setup.space.as_ref().map(|_| quote!(m.skip(&PEGGEN_SPACE);));
    let sep = match (&fold.delim, &skip) {
        (None, None) => quote!(|_| ::peggen::Failable::Pass),
        (None, Some(skip)) => quote!(|m| { #skip ::peggen::Failable::Pass }),
        (Some(delim), _) => {
            let step = express(grammar, delim);
            let step = quote!(if let ::peggen::Failable::Miss = #step { return ::peggen::Failable::Miss; });
            quote!(|m| { #skip #step #skip ::peggen::Failable::Pass })
        }
    };
    let least = fold.least;
    let Some(first) = &fold.first else {
        return quote!(m.repeat(#least, #sep, #item));
    };
    let first = sequence(grammar, first);
    quote!({
        let mut peggen_head = true;
        m.repeat(#least, #sep, |m| if ::core::mem::take(&mut peggen_head) {
            #first ::peggen::Failable::Pass
        } else {
            #inner ::peggen::Failable::Pass
        })
    })
}
