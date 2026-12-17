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

/// The body of `variant` for one case: its `unit`. `#[parse]`: with no `skip` at its edges, which the caller skips
/// as `trim` says. `#[error]`: in `Mode::Error`, then `m.message` with `ErrorKind::Error` over what it matched.
fn arm(grammar: &Grammar, case: usize) -> TokenStream {
    match &grammar.cases[case].attrs {
        Attr::Parse(body) => {
            let steps = unit(grammar, &body.items, body.leads, false);
            quote!({ #steps ::peggen::Failable::Success })
        }
        Attr::Error(message, body) => {
            let steps = unit(grammar, &body.items, body.leads, true);
            quote!({
                #steps
                m.message(::peggen::ErrorKind::Error, #message);
                ::peggen::Failable::Success
            })
        }
    }
}

/// The name of a unit's `n`th leading group's count.
pub fn lead(n: usize) -> proc_macro2::Ident {
    format_ident!("peggen_lead{}", n)
}

/// A unit's statements: `let mut leadN = 0usize;` per leading group, `sequence`, then `m.many(leadN)` for each in
/// order, so their `Many` tags close the unit; for a variant they precede the `Case` tag that `choose` pushes.
fn unit(grammar: &Grammar, seq: &Seq, leads: usize, error: bool) -> TokenStream {
    let names: Vec<_> = (0..leads).map(lead).collect();
    let steps = sequence(grammar, seq, error);
    quote! {
        #(let mut #names: usize = 0;)*
        #steps
        #(m.many(#names);)*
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
/// `mode` says; a `?`, `*` or `+` group gives `(state, count)` and, when leading, stores its count in `leadN`.
fn element(grammar: &Grammar, elem: &Elem, mode: Mode) -> TokenStream {
    if let Elem::Glued = elem {
        return TokenStream::new();
    }
    let step = express(grammar, elem, mode);
    let counted = match elem {
        Elem::Bound(_, group) | Elem::Group(group) => match &group.apply {
            Apply::Maybe(_) | Apply::Folds(_) => Some(group.order.map(|n| {
                let name = lead(n);
                quote!(#name = count;)
            })),
            Apply::Plain | Apply::Close(_) => None,
        },
        _ => None,
    };
    let other = match mode {
        Mode::Front => quote!(other => return other,),
        Mode::After => quote! {
            ::peggen::Failable::Mismatch => return ::peggen::Failable::Failure,
            other => return other,
        },
        Mode::Error => quote!(_ => return ::peggen::Failable::Mismatch,),
    };
    match counted {
        Some(store) => quote! {{
            let (done, count) = #step;
            #store
            match done {
                ::peggen::Failable::Success => {}
                #other
            }
        }},
        None => quote! {
            match #step {
                ::peggen::Failable::Success => {}
                #other
            }
        },
    }
}

/// One element's expression: `literal`; `regex` over its static from `automaton::compile`; `calling` with set `0`
/// for a bare type, or with `{ mask::<Type>(…) }` spanned at the path for a listed one, so a wrong or unordered name
/// fails to compile there; a closure call for plain groups; `m.maybe` for `?`, its item a closure that may set the
/// unit's `leadN`; `m.repeat` for `*` and `+`, its item a `fn` whose body is a `unit`, with `Layout::Within`, or for
/// a leading one `Layout::Behind` if `lead::late` holds, else `Layout::Before`. Groups' inner sequences keep `mode`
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
                    let leading = group.order.is_some();
                    quote!(m.maybe(#item, #leading))
                }
                Apply::Folds(fold) => {
                    let skip = grammar.setup.space.as_ref().map(|_| quote!(m.skip(&PEGGEN_SPACE);));
                    let inner = if error { Mode::Error } else { Mode::Front };
                    let delim = fold.delim.as_deref().map(|delim| element(grammar, delim, inner));
                    let least = Literal::usize_unsuffixed(fold.least);
                    let sep = quote! {
                        |m: &mut ::peggen::Matcher<'peggen>| -> #out { #skip #delim #skip ::peggen::Failable::Success }
                    };
                    let body = unit(grammar, &group.inner, fold.leads, error);
                    let item = quote!(|m: &mut ::peggen::Matcher<'peggen>| -> #out { #body ::peggen::Failable::Success });
                    let layout = match group.order {
                        None => quote!(::peggen::Layout::Within),
                        Some(_) => {
                            let late = crate::lead::late(grammar, group);
                            quote!(if #late { ::peggen::Layout::Behind } else { ::peggen::Layout::Before })
                        }
                    };
                    quote!(m.repeat(#least, ::core::primitive::usize::MAX, #sep, #item, #layout))
                }
            }
        }
    }
}

/// A call of `ty`'s variants `set`: compiles only if `<ty as Match>::NESTED`, asserted in const evaluation; skips
/// `ty`'s `SPACE` before under its `TRIMHEAD`, runs `m.choose::<ty, set>()`, and after `Success` skips it under its
/// `TRIMTAIL`.
fn calling(ty: &TokenStream, set: TokenStream) -> TokenStream {
    let here = quote!(<#ty as ::peggen::Match>);
    let some = quote!(::core::option::Option::Some);
    quote!({
        const { ::core::assert!(#here::NESTED, "peggen: a `nullable` type is called by another peggen type") };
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

/// `impl Match`: `TITLE`, `VNAME`, `ERROR` (a `u128` literal), `SPACE`, `TRIMHEAD`, `TRIMTAIL`, `NESTED` (not
/// `nullable`), `NODE` over a `static` `Node::new` of `TITLE`, `ERROR`, the bytes a trim skips
/// (`automaton::first`) and each case's `lead::calls`, `lead::first` and `lead::rest` as a `Rule::new`, and
/// `variant`: a `match` over `vix.get()` calling `MatchVariant<N>::variant`, panicking past the last.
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
    let nested = !grammar.setup.empty;
    let words = |bits: [u64; 4]| {
        let bits = bits.map(Literal::u64_unsuffixed);
        quote!([#(#bits),*])
    };
    let trim = match (&grammar.setup.space, start) {
        (Some(space), true) => words(automaton::first(space)),
        _ => words([0; 4]),
    };
    let rules = grammar.cases.iter().map(|case| {
        let (fails, body) = match &case.attrs {
            Attr::Parse(body) => (true, body),
            Attr::Error(_, body) => (false, body),
        };
        let (calls, head) = crate::lead::calls(grammar, &body.items);
        let lead = words(crate::lead::first(grammar, &body.items, fails));
        let rest = match crate::lead::rest(grammar, &body.items, fails) {
            Some((bytes, glue)) => {
                let bytes = words(bytes);
                quote!(::core::option::Option::Some((#bytes, #glue)))
            }
            None => quote!(::core::option::Option::None),
        };
        quote!(::peggen::Rule::new(#head, #lead, &[#(#calls),*], #rest))
    });
    let calls = (0..grammar.cases.len()).map(|case| {
        let case = number(case);
        quote!(#case => <Self as ::peggen::MatchVariant<#case>>::variant(m),)
    });
    quote! {
        static PEGGEN_NODE: ::peggen::Node = ::peggen::Node::new(
            ::core::concat!(::core::module_path!(), "::", #name),
            #error,
            #trim,
            &[#(#rules),*],
        );
        impl #ig ::peggen::Match for #title #tg #wc {
            const TITLE: &'static str = ::core::concat!(::core::module_path!(), "::", #name);
            const VNAME: &'static [&'static str] = &[#(#names),*];
            const ERROR: u128 = #error;
            const SPACE: ::core::option::Option<&'static ::peggen::Regex> = #space;
            const TRIMHEAD: bool = #start;
            const TRIMTAIL: bool = #trail;
            const NODE: ::peggen::NodeRef = ::peggen::NodeRef::new(&PEGGEN_NODE);
            const NESTED: bool = #nested;
            fn variant(m: &mut ::peggen::Matcher<'_>, vix: ::peggen::VIx) -> ::peggen::Failable {
                match vix.get() {
                    #(#calls)*
                    _ => ::core::panic!("peggen: {:?} is past the last variant of {}", vix, #name),
                }
            }
        }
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
            #[allow(unused_variables, unused_mut, unused_assignments)]
            fn variant<'peggen>(m: &mut ::peggen::Matcher<'peggen>) -> ::peggen::Failable #body
        }
    }
}
