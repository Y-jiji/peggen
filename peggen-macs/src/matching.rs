use crate::automaton;
use crate::syntax::{Apply, Attr, Elem, Grammar, Seq};
use proc_macro2::{Literal, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{Ident, Path};

/// How a step handles a part that did not return `Success`.
#[derive(Clone, Copy)]
enum Mode {
    /// Before `%` in a `#[parse]` rule: returns the state as it is.
    Front,
    /// After `%` in a `#[parse]` rule: `Mismatch` becomes `Failure`.
    After,
    /// In an `#[error]` rule: every state becomes `Mismatch`.
    Error,
}

/// Phase 1: the space regex static from `automaton::compile`, `impl Match`, one `impl MatchVariant` per variant from
/// `single`, and `impl LeftRecursion` from `starts`.
pub fn emit(grammar: &Grammar) -> TokenStream {
    let space = grammar.setup.space.as_ref().map(|space| {
        let regex = automaton::compile(space).unwrap_or_else(syn::Error::into_compile_error);
        quote! { static PEGGEN_SPACE: ::peggen::Regex = #regex; }
    });
    let implement = implement(grammar);
    let singles = (0..grammar.cases.len())
        .filter(|&case| !matches!(grammar.cases[case].attrs, Attr::Empty))
        .map(|case| single(grammar, case));
    let starts = starts(grammar);
    quote! { #space #implement #(#singles)* #starts }
}

/// The body of `variant` for one case. `#[parse]`: `sequence` with no `skip` at its edges, which `call` skips as
/// `trim` says. `#[error]`: takes `m.input()` at its start, runs `sequence` in `Mode::Error`, then records its message
/// over what it matched with `MessageKind::Error`.
fn arm(grammar: &Grammar, case: usize) -> TokenStream {
    match &grammar.cases[case].attrs {
        Attr::Empty => TokenStream::new(),
        Attr::Parse(body) => {
            let steps = sequence(grammar, &body.items, false, false);
            quote!({ #steps ::peggen::Failable::Success })
        }
        Attr::Error(message, body) => {
            let steps = sequence(grammar, &body.items, false, true);
            quote!({
                let from = m.input();
                #steps
                let span = &from[..from.len() - m.input().len()];
                m.message(span, ::peggen::MessageKind::Error, #message);
                ::peggen::Failable::Success
            })
        }
    }
}

/// One statement per element; `skip` between elements, and also before the first when `lead`, unless `_` stands
/// there. Elements before `%` take `Mode::Front` and after it `Mode::After`, or all `Mode::Error` when `error`.
fn sequence(grammar: &Grammar, seq: &Seq, lead: bool, error: bool) -> TokenStream {
    let skip = grammar.setup.space.as_ref().map(|_| quote! { m.skip(&PEGGEN_SPACE); });
    let (front, after) = if error { (Mode::Error, Mode::Error) } else { (Mode::Front, Mode::After) };
    let mut glued = !lead;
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

/// The `Failable` expression of one element: `literal`; `regex` with its own static from `automaton::compile`;
/// `choice` for a bare type;
/// `variants` for a listed one, with the list from `listed`, and its `branches` and `tgix` each in `const { … }`
/// spanned at its path, so a list out of declaration order fails to compile there; `repeat`, or a closure call, for a
/// group, whose inner sequence keeps `mode` only when it is `Mode::Error`.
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
        Elem::Field(_, ty) => quote!(m.choice::<#ty>()),
        Elem::Typed(path, names) => {
            let own = path.is_ident(&grammar.title);
            let ty = if own { quote!(Self) } else { quote!(#path) };
            if names.is_empty() {
                return quote!(m.choice::<#ty>());
            }
            let list = listed(grammar, path, names);
            let count = Literal::usize_unsuffixed(names.len());
            let span = path.span();
            let kinds = quote_spanned!(span=> const { &::peggen::branches::<#ty, #count>(#list) });
            let group = quote_spanned!(span=> const { <#ty as ::peggen::LeftRecursion>::BARE.with(#list).tgix() });
            quote!(m.variants::<#ty>(#list, #kinds, #group))
        }
        Elem::Bound(_, group) | Elem::Group(group) => {
            let inner = sequence(grammar, &group.inner, false, error);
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

/// `impl Match`: `VARIANTS`, `PARSE`, `head`, `tail`, `errors` (one `match` over the `#[parse]` cases), and
/// `variant`: one `match` over `vix.0` that calls `MatchVariant<N>::variant` for each case with `#[parse]` or
/// `#[error]`, and panics for the others.
fn implement(grammar: &Grammar) -> TokenStream {
    let title = &grammar.title;
    let name = title.to_string();
    let (ig, tg, wc) = grammar.param.split_for_impl();
    let number = |case: usize| Literal::u16_unsuffixed(case as u16);
    let names = grammar.cases.iter().map(|case| case.title.to_string());
    let parse: Vec<usize> = (0..grammar.cases.len())
        .filter(|&case| matches!(grammar.cases[case].attrs, Attr::Parse(_)))
        .collect();
    let every = parse.iter().map(|&case| number(case));
    let errors = parse.iter().filter_map(|&case| {
        let fixes: Vec<Literal> = (case + 1..grammar.cases.len())
            .take_while(|&next| !matches!(grammar.cases[next].attrs, Attr::Parse(_)))
            .filter(|&next| matches!(grammar.cases[next].attrs, Attr::Error(..)))
            .map(number)
            .collect();
        if fixes.is_empty() {
            return None;
        }
        let case = number(case);
        Some(quote!(#case => &[#(::peggen::VIx(#fixes)),*],))
    });
    let edge = |side: bool| match (&grammar.setup.space, side) {
        (Some(_), true) => quote!(::core::option::Option::Some(&PEGGEN_SPACE)),
        _ => quote!(::core::option::Option::None),
    };
    let (head, tail) = (edge(grammar.setup.start), edge(grammar.setup.trail));
    let calls = (0..grammar.cases.len()).filter(|&case| !matches!(grammar.cases[case].attrs, Attr::Empty)).map(|case| {
        let case = number(case);
        quote!(#case => <Self as ::peggen::MatchVariant<#case>>::variant(m, first),)
    });
    quote! {
        impl #ig ::peggen::Match for #title #tg #wc {
            const VARIANTS: &'static [&'static str] = &[#(#names),*];
            const PARSE: &'static [::peggen::VIx] = &[#(::peggen::VIx(#every)),*];
            fn head() -> ::core::option::Option<&'static ::peggen::Regex> {
                #head
            }
            fn tail() -> ::core::option::Option<&'static ::peggen::Regex> {
                #tail
            }
            fn errors(vix: ::peggen::VIx) -> &'static [::peggen::VIx] {
                match vix.0 {
                    #(#errors)*
                    _ => &[],
                }
            }
            fn variant(
                m: &mut ::peggen::Matcher<'_>,
                vix: ::peggen::VIx,
                first: ::core::option::Option<::peggen::VIx>,
            ) -> ::peggen::Failable {
                match vix.0 {
                    #(#calls)*
                    _ => ::core::panic!("peggen: {:?} of {} has no `#[parse]` or `#[error]`", vix, #name),
                }
            }
        }
    }
}

/// `impl MatchVariant<N>` for case `case`, whose `variant` is one `match` over `first`: `None` runs the case's `arm`;
/// `Some(seed)` runs the case without its first element when `left` accepts the case and that element takes `seed`;
/// any other `Some` is `Mismatch`.
fn single(grammar: &Grammar, case: usize) -> TokenStream {
    let title = &grammar.title;
    let (ig, tg, wc) = grammar.param.split_for_impl();
    let found = match &grammar.cases[case].attrs {
        Attr::Parse(body) => left(grammar, &body.items).filter(|(heads, _)| !heads.is_empty()),
        _ => None,
    };
    let grows = found.map(|(heads, tail)| {
        let steps = sequence(grammar, &tail, true, false);
        let heads = heads.into_iter().map(|head| Literal::u16_unsuffixed(head as u16));
        quote! {
            ::core::option::Option::Some(seed) if matches!(seed.0, #(#heads)|*) => {
                #steps
                ::peggen::Failable::Success
            }
        }
    });
    let body = arm(grammar, case);
    let place = Literal::u16_unsuffixed(case as u16);
    quote! {
        impl #ig ::peggen::MatchVariant<#place> for #title #tg #wc {
            #[allow(unused_variables)]
            fn variant<'peggen>(
                m: &mut ::peggen::Matcher<'peggen>,
                first: ::core::option::Option<::peggen::VIx>,
            ) -> ::peggen::Failable {
                match first {
                    #grows
                    ::core::option::Option::Some(_) => ::peggen::Failable::Mismatch,
                    ::core::option::Option::None => #body,
                }
            }
        }
    }
}

/// If `seq` starts with this enum, directly or inside a plain or closure group: the variants that first element
/// accepts, and `seq` without it.
fn left(grammar: &Grammar, seq: &Seq) -> Option<(Vec<usize>, Seq)> {
    let mut rest = seq.clone();
    let list = if rest.front.iter().any(|elem| !matches!(elem, Elem::Glued)) {
        &mut rest.front
    } else {
        rest.after.as_mut()?
    };
    let at = list.iter().position(|elem| !matches!(elem, Elem::Glued))?;
    let (heads, drop) = match &mut list[at] {
        Elem::Typed(path, names) if path.is_ident(&grammar.title) => {
            let heads: Vec<usize> = if names.is_empty() {
                (0..grammar.cases.len()).filter(|&case| matches!(grammar.cases[case].attrs, Attr::Parse(_))).collect()
            } else {
                names.iter().filter_map(|name| grammar.cases.iter().position(|case| case.title == *name)).collect()
            };
            (heads, true)
        }
        Elem::Bound(_, group) | Elem::Group(group) if matches!(group.apply, Apply::Plain | Apply::Close(_)) => {
            let (heads, inner) = left(grammar, &group.inner)?;
            group.inner = inner;
            (heads, false)
        }
        _ => return None,
    };
    if drop {
        list.remove(at);
    }
    Some((heads, rest))
}

/// `impl LeftRecursion`: `BARE` over a `static` `PEGGEN_STARTS` with one `VariantStart` per case, `first` from what
/// `left` accepts, `empty` from `blank` on what `left` leaves, `early` from `early`; `BRANCHES` from `branches`.
fn starts(grammar: &Grammar) -> TokenStream {
    let title = &grammar.title;
    let name = title.to_string();
    let (ig, tg, wc) = grammar.param.split_for_impl();
    let parse: Vec<Literal> = (0..grammar.cases.len())
        .filter(|&case| matches!(grammar.cases[case].attrs, Attr::Parse(_)))
        .map(|case| Literal::u16_unsuffixed(case as u16))
        .collect();
    let (count, total) = (Literal::usize_unsuffixed(grammar.cases.len()), Literal::usize_unsuffixed(parse.len()));
    let cases = grammar.cases.iter().map(|entry| {
        let (Attr::Parse(body) | Attr::Error(_, body)) = &entry.attrs else {
            return quote!(::peggen::VariantStart::new(::core::option::Option::None, true, &[]));
        };
        let found = matches!(entry.attrs, Attr::Parse(_)).then(|| left(grammar, &body.items)).flatten();
        let (first, empty) = match found.filter(|(heads, _)| !heads.is_empty()) {
            Some((heads, rest)) => {
                let heads = heads.into_iter().map(|head| Literal::u16_unsuffixed(head as u16));
                let empty = rest.front.iter().chain(rest.after.iter().flatten()).all(blank);
                (quote!(::core::option::Option::Some(&[#(::peggen::VIx(#heads)),*])), empty)
            }
            None => (quote!(::core::option::Option::None), true),
        };
        let groups = early(grammar, &body.items);
        quote!(::peggen::VariantStart::new(#first, #empty, &[#(#groups),*]))
    });
    quote! {
        impl #ig ::peggen::LeftRecursion for #title #tg #wc {
            const BARE: ::peggen::GroupStart = {
                static PEGGEN_STARTS: [::peggen::VariantStart; #count] = [#(#cases),*];
                ::peggen::GroupStart::new(
                    ::core::concat!(::core::module_path!(), "::", #name),
                    &PEGGEN_STARTS,
                    &[#(::peggen::VIx(#parse)),*],
                )
            };
            const BRANCHES: &'static [(::peggen::Branch, ::peggen::Branch)] =
                &::peggen::branches::<Self, #total>(<Self as ::peggen::Match>::PARSE);
        }
    }
}

/// Whether `elem` can match empty input: an empty literal, a regex whose shortest match is empty, `_`, any call, an
/// optional group, a `*` fold, or a plain, closure or `+` group whose inner sequence can.
fn blank(elem: &Elem) -> bool {
    match elem {
        Elem::Plain(text) => text.value().is_empty(),
        Elem::Regex(text, _) => {
            regex_syntax::parse(&text.value()).map_or(true, |hir| hir.properties().minimum_len() == Some(0))
        }
        Elem::Glued | Elem::Typed(..) | Elem::Field(..) => true,
        Elem::Bound(_, group) | Elem::Group(group) => match &group.apply {
            Apply::Maybe(_) => true,
            Apply::Folds(fold) if fold.least == 0 => true,
            _ => group.inner.front.iter().chain(group.inner.after.iter().flatten()).all(blank),
        },
    }
}

/// The `GroupStart` of each call `seq` can make before eating input, in order: the calls of each element, up to and
/// including the first element that cannot match empty input; in a fold whose item can, the delimiter's too.
fn early(grammar: &Grammar, seq: &Seq) -> Vec<TokenStream> {
    let mut found = Vec::new();
    for elem in seq.front.iter().chain(seq.after.iter().flatten()) {
        match elem {
            Elem::Bound(_, group) | Elem::Group(group) => {
                found.extend(early(grammar, &group.inner));
                let inner = &group.inner;
                if let Apply::Folds(fold) = &group.apply {
                    if let Some(delim) = fold.delim.as_deref() {
                        if inner.front.iter().chain(inner.after.iter().flatten()).all(blank) {
                            found.extend(early(grammar, &Seq { front: vec![delim.clone()], after: None }));
                        }
                    }
                }
            }
            other => found.extend(target(grammar, other)),
        }
        if !blank(elem) {
            break;
        }
    }
    found
}

/// The `GroupStart` of one call element, inside `PEGGEN_STARTS`: this enum by `GroupStart::new` over
/// `&PEGGEN_STARTS`, as `Self` cannot be named there; another type by its `BARE`, or `BARE.with` for a listed one;
/// `None` for any other element.
fn target(grammar: &Grammar, elem: &Elem) -> Option<TokenStream> {
    match elem {
        Elem::Field(_, ty) => Some(quote!(<#ty as ::peggen::LeftRecursion>::BARE)),
        Elem::Typed(path, names) if path.is_ident(&grammar.title) => {
            let name = grammar.title.to_string();
            let list = match names.is_empty() {
                true => {
                    let parse = (0..grammar.cases.len())
                        .filter(|&case| matches!(grammar.cases[case].attrs, Attr::Parse(_)))
                        .map(|case| Literal::u16_unsuffixed(case as u16));
                    quote!(&[#(::peggen::VIx(#parse)),*])
                }
                false => listed(grammar, path, names),
            };
            Some(quote_spanned!(path.span()=> ::peggen::GroupStart::new(
                ::core::concat!(::core::module_path!(), "::", #name), &PEGGEN_STARTS, #list,
            )))
        }
        Elem::Typed(path, names) if names.is_empty() => Some(quote!(<#path as ::peggen::LeftRecursion>::BARE)),
        Elem::Typed(path, names) => {
            let list = listed(grammar, path, names);
            Some(quote_spanned!(path.span()=> <#path as ::peggen::LeftRecursion>::BARE.with(#list)))
        }
        _ => None,
    }
}

/// The list `const { &[…] }` of `names` in `path`'s type, so it is `'static`: `VIx(n)` for this enum's names,
/// `const { vix::<Ty>(…) }` for another type's.
fn listed(grammar: &Grammar, path: &Path, names: &[Ident]) -> TokenStream {
    let own = path.is_ident(&grammar.title);
    let list = names.iter().map(|name| match grammar.cases.iter().position(|entry| entry.title == *name) {
        Some(place) if own => {
            let place = Literal::u16_unsuffixed(place as u16);
            quote!(::peggen::VIx(#place))
        }
        _ => {
            let name = name.to_string();
            quote!(const { ::peggen::vix::<#path>(#name) })
        }
    });
    quote!(const { &[#(#list),*] })
}
