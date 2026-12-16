use crate::automaton;
use crate::syntax::{Apply, Attr, Elem, Grammar, Seq};
use proc_macro2::{Literal, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use syn::spanned::Spanned;

/// **Mode** how a step handles a part that did not return `Success`.
/// * `Front` before `%` in a `#[parse]` rule: returns the state as it is.
/// * `After` after `%` in a `#[parse]` rule: `Mismatch` becomes `Failure`.
/// * `Error` in an `#[error]` rule: every state becomes `Mismatch`.
#[derive(Clone, Copy)]
enum Mode {
    Front,
    After,
    Error,
}

/// Phase 1: the space regex static from `automaton::compile`, `impl Match`, and one `impl MatchVariant` per variant
/// from `single`.
pub fn emit(grammar: &Grammar) -> TokenStream {
    let space = grammar.setup.space.as_ref().map(|space| {
        let regex = automaton::compile(space).unwrap_or_else(syn::Error::into_compile_error);
        quote! { static PEGGEN_SPACE: ::peggen::Regex = #regex; }
    });
    let implement = implement(grammar);
    let singles = (0..grammar.cases.len()).map(|case| single(grammar, case));
    quote! { #space #implement #(#singles)* }
}

/// The body of `variant` for one case. `#[parse]`: `sequence` with no `skip` at its edges, which the caller skips as
/// `trim` says. `#[error]`: runs `sequence` in `Mode::Error`, then `m.message` with `ErrorKind::Error` over what it
/// matched.
fn arm(grammar: &Grammar, case: usize) -> TokenStream {
    match &grammar.cases[case].attrs {
        Attr::Parse(body) => {
            let steps = sequence(grammar, &body.items, false);
            quote!({ #steps ::peggen::Failable::Success })
        }
        Attr::Error(message, body) => {
            let steps = sequence(grammar, &body.items, true);
            quote!({
                #steps
                m.message(::peggen::ErrorKind::Error, #message);
                ::peggen::Failable::Success
            })
        }
    }
}

/// One statement per element; `skip` between elements, unless `_` stands there. Elements before `%` take
/// `Mode::Front` and after it `Mode::After`, or all `Mode::Error` when `error`.
fn sequence(grammar: &Grammar, seq: &Seq, error: bool) -> TokenStream {
    let skip = grammar.setup.space.as_ref().map(|_| quote! { m.skip(&PEGGEN_SPACE); });
    let (front, after) = if error { (Mode::Error, Mode::Error) } else { (Mode::Front, Mode::After) };
    let mut glued = true;
    let mut steps = TokenStream::new();
    let items = seq.front.iter().map(|elem| (elem, front)).chain(seq.after.iter().flatten().map(|elem| (elem, after)));
    for (elem, mode) in items {
        if let Elem::Glued = elem {
            glued = true;
            continue;
        }
        if !glued {
            steps.extend(skip.clone());
        }
        steps.extend(element(grammar, elem, mode));
        glued = false;
    }
    steps
}

/// One element as `match … { Failable::Success => {} … }`, returning any other state from the arm or closure as
/// `mode` says.
fn element(grammar: &Grammar, elem: &Elem, mode: Mode) -> TokenStream {
    if let Elem::Glued = elem {
        return TokenStream::new();
    }
    let step = express(grammar, elem, mode);
    let other = match mode {
        Mode::Front => quote!(other => return other,),
        Mode::After => quote! {
            ::peggen::Failable::Mismatch => return ::peggen::Failable::Failure,
            other => return other,
        },
        Mode::Error => quote!(_ => return ::peggen::Failable::Mismatch,),
    };
    quote! {
        match #step {
            ::peggen::Failable::Success => {}
            #other
        }
    }
}

/// One element's `Failable` expression: `literal`; `regex` over its static from `automaton::compile`; `calling` with
/// set `0` for a bare type, or with `{ mask::<Type>(…) }` spanned at the path for a listed one, so a wrong or
/// unordered name fails to compile there; `repeat` or a closure call for groups, whose inner sequence keeps `mode`
/// only if `Mode::Error`.
fn express(grammar: &Grammar, elem: &Elem, mode: Mode) -> TokenStream {
    let out = quote!(::peggen::Failable);
    let error = matches!(mode, Mode::Error);
    match elem {
        Elem::Glued => quote!(::peggen::Failable::Success),
        Elem::Plain(text) => quote!(m.literal(#text)),
        Elem::Regex(text, number) => {
            let name = format_ident!("PEGGEN_REGEX_{}", number);
            let regex = automaton::compile(text).unwrap_or_else(syn::Error::into_compile_error);
            quote!({
                static #name: ::peggen::Regex = #regex;
                m.regex(&#name)
            })
        }
        Elem::Field(_, ty) => calling(&quote!(#ty), quote!(0)),
        Elem::Typed(path, names) => {
            let own = path.is_ident(&grammar.title);
            let ty = if own { quote!(Self) } else { quote!(#path) };
            if names.is_empty() {
                return calling(&ty, quote!(0));
            }
            let names = names.iter().map(|name| name.to_string());
            let set = quote_spanned!(path.span()=> { ::peggen::mask::<#path>(&[#(#names),*]) });
            calling(&ty, set)
        }
        Elem::Bound(_, group) | Elem::Group(group) => {
            let inner = sequence(grammar, &group.inner, error);
            let item = quote!(|m: &mut ::peggen::Matcher<'peggen>| -> #out { #inner ::peggen::Failable::Success });
            match &group.apply {
                Apply::Plain | Apply::Close(_) => quote!((#item)(&mut *m)),
                Apply::Maybe(_) => {
                    let none = quote!(|_: &mut ::peggen::Matcher<'peggen>| -> #out { ::peggen::Failable::Success });
                    quote!(m.repeat(0, 1, #none, #item))
                }
                Apply::Folds(fold) => {
                    let skip = grammar.setup.space.as_ref().map(|_| quote!(m.skip(&PEGGEN_SPACE);));
                    let inner = if error { Mode::Error } else { Mode::Front };
                    let delim = fold.delim.as_deref().map(|delim| element(grammar, delim, inner));
                    let least = Literal::usize_unsuffixed(fold.least);
                    let sep = quote! {
                        |m: &mut ::peggen::Matcher<'peggen>| -> #out { #skip #delim #skip ::peggen::Failable::Success }
                    };
                    quote!(m.repeat(#least, ::core::primitive::usize::MAX, #sep, #item))
                }
            }
        }
    }
}

/// A call of `ty`'s variants `set`: compiles only if `ty` is `MatchNested`; skips `ty`'s `SPACE` before under its
/// `TRIMHEAD`, runs `m.choose::<ty, set>()`, and after `Success` skips it under its `TRIMTAIL`.
fn calling(ty: &TokenStream, set: TokenStream) -> TokenStream {
    let here = quote!(<#ty as ::peggen::Match>);
    let some = quote!(::core::option::Option::Some);
    quote!({
        fn nested<Ty: ::peggen::MatchNested + ?::core::marker::Sized>() {}
        nested::<#ty>();
        if let (true, #some(rx)) = (#here::TRIMHEAD, #here::SPACE) {
            m.skip(rx);
        }
        let done = m.choose::<#ty, #set>();
        if let (::peggen::Failable::Success, true, #some(rx)) = (done, #here::TRIMTAIL, #here::SPACE) {
            m.skip(rx);
        }
        done
    })
}

/// `impl Match`: `TITLE`, `VNAME`, `ERROR` as one `u128` literal, `SPACE`, `TRIMHEAD`, `TRIMTAIL`, `LEFT` from each
/// rule's calls up to its first element that cannot match empty, and `variant`: one `match` over `vix.0` that calls
/// `MatchVariant<N>::variant` for each case, and panics past the last. Then `impl MatchNested` unless `nullable`.
/// SADDLER: SHAME(TALLFUNC)
fn implement(grammar: &Grammar) -> TokenStream {
    let title = &grammar.title;
    let name = title.to_string();
    let (ig, tg, wc) = grammar.param.split_for_impl();
    let number = |case: usize| Literal::u16_unsuffixed(case as u16);
    let names = grammar.cases.iter().map(|case| case.title.to_string());
    let error = (0..grammar.cases.len())
        .filter(|&case| matches!(grammar.cases[case].attrs, Attr::Error(..)))
        .fold(0u128, |set, case| set | 1u128 << case);
    let error = Literal::u128_unsuffixed(error);
    let space = match &grammar.setup.space {
        Some(_) => quote!(::core::option::Option::Some(&PEGGEN_SPACE)),
        None => quote!(::core::option::Option::None),
    };
    let (start, trail) = (grammar.setup.start, grammar.setup.trail);
    let nested = (!grammar.setup.empty).then(|| quote!(impl #ig ::peggen::MatchNested for #title #tg #wc {}));
    let mut left: Vec<TokenStream> = Vec::new();
    for case in &grammar.cases {
        let (Attr::Parse(body) | Attr::Error(_, body)) = &case.attrs;
        let mut todo: Vec<&Seq> = vec![&body.items];
        while let Some(seq) = todo.pop() {
            for elem in seq.front.iter().chain(seq.after.iter().flatten()) {
                let (callee, more) = match elem {
                    Elem::Glued => (None, true),
                    Elem::Plain(_) | Elem::Regex(..) => (None, false),
                    Elem::Typed(path, _) if path.is_ident(title) => (Some(quote!(Self)), false),
                    Elem::Typed(path, _) => (Some(quote!(#path)), false),
                    Elem::Field(_, ty) => (Some(quote!(#ty)), false),
                    Elem::Bound(_, group) | Elem::Group(group) => {
                        todo.push(&group.inner);
                        let more = match &group.apply {
                            Apply::Maybe(_) => true,
                            Apply::Folds(fold) => fold.least == 0,
                            Apply::Plain | Apply::Close(_) => crate::check::empty(&group.inner),
                        };
                        (None, more)
                    }
                };
                if let Some(callee) = callee.filter(|ty| left.iter().all(|seen| seen.to_string() != ty.to_string())) {
                    left.push(callee);
                }
                if !more {
                    break;
                }
            }
        }
    }
    let left = left.iter().map(|ty| quote!(::peggen::Callee(<#ty as ::peggen::Match>::TITLE, ::peggen::callees::<#ty>)));
    let calls = (0..grammar.cases.len()).map(|case| {
        let case = number(case);
        quote!(#case => <Self as ::peggen::MatchVariant<#case>>::variant(m),)
    });
    quote! {
        impl #ig ::peggen::Match for #title #tg #wc {
            const TITLE: &'static str = ::core::concat!(::core::module_path!(), "::", #name);
            const VNAME: &'static [&'static str] = &[#(#names),*];
            const ERROR: u128 = #error;
            const SPACE: ::core::option::Option<&'static ::peggen::Regex> = #space;
            const TRIMHEAD: bool = #start;
            const TRIMTAIL: bool = #trail;
            const LEFT: &'static [::peggen::Callee] = &[#(#left),*];
            fn variant(m: &mut ::peggen::Matcher<'_>, vix: ::peggen::VIx) -> ::peggen::Failable {
                match vix.0 {
                    #(#calls)*
                    _ => ::core::panic!("peggen: {:?} is past the last variant of {}", vix, #name),
                }
            }
        }
        #nested
    }
}

/// `impl MatchVariant<N>` for case `case`, whose `variant` runs the case's `arm`.
fn single(grammar: &Grammar, case: usize) -> TokenStream {
    let title = &grammar.title;
    let (ig, tg, wc) = grammar.param.split_for_impl();
    let body = arm(grammar, case);
    let place = Literal::u16_unsuffixed(case as u16);
    quote! {
        impl #ig ::peggen::MatchVariant<#place> for #title #tg #wc {
            #[allow(unused_variables)]
            fn variant<'peggen>(m: &mut ::peggen::Matcher<'peggen>) -> ::peggen::Failable #body
        }
    }
}
