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

/// Phase 1: the space regex static from `automaton::compile`, `impl MatchType`, and one `impl MatchVariant` per
/// variant from `single`.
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
            Apply::Plain | Apply::Close(_) | Apply::Ahead | Apply::Avoid => None,
            Apply::Given(_) | Apply::Lacks(_) | Apply::Zeros(_) => None,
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

/// One element's expression: `literal`; `regex` over its static; `calling` with set `0` for a bare type, else
/// `{ PEGGEN_CALLS[n] }`, `n` from `lead::calls`; a closure call for plain groups; `m.maybe` for `?`; `m.look` for
/// `&` and `!`; `m.repeat` for `*` and `+`, with `Layout::Within`, or if leading `Behind` when `lead::late` holds,
/// else `Before`. Inner sequences keep `mode` only if `Mode::Error`.
/// SADDLER: SHAME(TALLFUNC), SHAME(WIDEFUNC)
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
        Elem::Typed(path, names, slot) => {
            let own = path.is_ident(&grammar.title);
            let ty = if own { quote!(Self) } else { quote!(#path) };
            if names.is_empty() {
                return calling(&ty, quote!(0));
            }
            assert!(slot.get() != usize::MAX, "peggen: `lead::calls` numbers a call before `express` reads it");
            let slot = Literal::usize_unsuffixed(slot.get());
            let set = quote_spanned!(path.span()=> { PEGGEN_CALLS[#slot] });
            calling(&ty, set)
        }
        Elem::Bound(_, group) | Elem::Group(group) => {
            let inner = sequence(grammar, &group.inner, error);
            let item = quote!(|m: &mut ::peggen::Matcher<'peggen>| -> #out { #inner ::peggen::Failable::Success });
            match &group.apply {
                Apply::Plain | Apply::Close(_) | Apply::Given(_) => quote!((#item)(&mut *m)),
                Apply::Maybe(_) => {
                    let leading = group.order.is_some();
                    quote!(m.maybe(#item, #leading))
                }
                Apply::Ahead => quote!(m.look(#item, true)),
                Apply::Avoid | Apply::Lacks(_) | Apply::Zeros(_) => quote!(m.look(#item, false)),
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
                            let late = crate::lead::late(group);
                            quote!(if #late { ::peggen::Layout::Behind } else { ::peggen::Layout::Before })
                        }
                    };
                    quote!(m.repeat(#least, ::core::primitive::usize::MAX, #sep, #item, #layout))
                }
            }
        }
    }
}

/// A call of `ty`'s variants `set`: compiles only unless `<ty as MatchType>::NULLABLE`, asserted in const
/// evaluation; skips `ty`'s `space` regex before if its `SPACETRIM` says so, runs `m.choose::<ty, set>()`, and after
/// `Success` skips it if its `SPACETRIM` says so.
fn calling(ty: &TokenStream, set: TokenStream) -> TokenStream {
    let here = quote!(<#ty as ::peggen::MatchType>);
    let some = quote!(::core::option::Option::Some);
    quote!({
        const { ::core::assert!(!#here::NULLABLE, "peggen: a `nullable` type is called by another peggen type") };
        if let #some((rx, true, _)) = #here::SPACETRIM {
            m.skip(rx);
        }
        let done = m.choose::<#ty, #set>();
        if let (::peggen::Failable::Success, #some((rx, _, true))) = (done, #here::SPACETRIM) {
            m.skip(rx);
        }
        done
    })
}

/// `impl MatchType`: `TYPEPATH`, `SPACETRIM` and `NULLABLE` from the setup; `TYPENODE` at the `()` ending the
/// `static` `PEGGEN_NODE` of `TYPEPATH`, `SPACETRIM` and each case's `RULE`, which fulfills `TYPENODE`'s obligation;
/// and `variant`, a `match` over `vix.get()` calling `MatchVariant<N>::variant`, panicking past the last.
fn implement(grammar: &Grammar) -> TokenStream {
    let title = &grammar.title;
    let name = title.to_string();
    let (ig, tg, wc) = grammar.param.split_for_impl();
    let fixed = crate::lead::statical(quote!(#title #tg));
    let cases: Vec<_> = (0..grammar.cases.len()).map(|case| Literal::u16_unsuffixed(case as u16)).collect();
    let (start, trail, nullable) = (grammar.setup.start, grammar.setup.trail, grammar.setup.empty);
    let space = match &grammar.setup.space {
        Some(_) => quote!(::core::option::Option::Some((&PEGGEN_SPACE, #start, #trail))),
        None => quote!(::core::option::Option::None),
    };
    let (trim, rule) = (quote!(::core::option::Option<(&'static ::peggen::Regex, bool, bool)>), ruletype());
    quote! {
        static PEGGEN_NODE: (&'static str, #trim, &'static [#rule], ()) = (
            <#fixed as ::peggen::MatchType>::TYPEPATH,
            <#fixed as ::peggen::MatchType>::SPACETRIM,
            &[#(<#fixed as ::peggen::MatchVariant<#cases>>::RULE),*],
            (),
        );
        impl #ig ::peggen::MatchType for #title #tg #wc {
            const TYPEPATH: &'static str = ::core::concat!(::core::module_path!(), "::", #name);
            const SPACETRIM: #trim = #space;
            const NULLABLE: bool = #nullable;
            const TYPENODE: &'static () = &PEGGEN_NODE.3;
            fn variant(m: &mut ::peggen::Matcher<'_>, vix: ::peggen::VIx) -> ::peggen::Failable {
                match vix.get() {
                    #(#cases => <Self as ::peggen::MatchVariant<#cases>>::variant(m),)*
                    _ => ::core::panic!("peggen: {:?} is past the last variant of {}", vix, #name),
                }
            }
        }
    }
}

/// `impl MatchVariant<N>` for case `case`: `RULE`, the case's name, whether it is `#[error]`, `lead::first`,
/// `lead::calls` and `lead::rest`; and `variant`, which runs the case's `arm` after `PEGGEN_CALLS`, its `CALLGROUPS`,
/// which fulfills `lead::late`'s obligation.
fn single(grammar: &Grammar, case: usize) -> TokenStream {
    let title = &grammar.title;
    let (ig, tg, wc) = grammar.param.split_for_impl();
    let fixed = crate::lead::statical(quote!(#title #tg));
    let place = Literal::u16_unsuffixed(case as u16);
    let name = grammar.cases[case].title.to_string();
    let (fails, items) = match &grammar.cases[case].attrs {
        Attr::Parse(body) => (true, &body.items),
        Attr::Error(_, body) => (false, &body.items),
    };
    let (calls, ahead, head) = crate::lead::calls(items);
    let body = arm(grammar, case);
    let lead = words(crate::lead::first(grammar, items, fails));
    let rest = match crate::lead::rest(grammar, items, fails) {
        Some((bytes, glue)) => {
            let bytes = words(bytes);
            quote!(::core::option::Option::Some((#bytes, #glue)))
        }
        None => quote!(::core::option::Option::None),
    };
    let (error, ahead, rule) = (!fails, Literal::usize_unsuffixed(ahead), ruletype());
    quote! {
        impl #ig ::peggen::MatchVariant<#place> for #title #tg #wc {
            const RULE: #rule = (#name, #error, #head, #lead, &[#(#calls),*], #ahead, #rest);
            #[allow(unused_variables, unused_mut, unused_assignments)]
            fn variant<'peggen>(m: &mut ::peggen::Matcher<'peggen>) -> ::peggen::Failable {
                #[allow(dead_code)]
                const PEGGEN_CALLS: [u128; 128] = <#fixed as ::peggen::MatchVariant<#place>>::CALLGROUPS;
                #body
            }
        }
    }
}

/// The type of `MatchVariant::RULE` in `core` and `std` types, as `peggen` exports none of its own for it.
fn ruletype() -> TokenStream {
    let calls = quote!(&'static [(&'static (), &'static [&'static str])]);
    quote!((&'static str, bool, bool, [u64; 4], #calls, usize, ::core::option::Option<([u64; 4], bool)>))
}

/// `[a, b, c, d]`: the four words of a byte set, bit `b % 64` of word `b / 64` for byte `b`, as `u64` literals.
fn words(bits: [u64; 4]) -> TokenStream {
    let bits = bits.map(Literal::u64_unsuffixed);
    quote!([#(#bits),*])
}
