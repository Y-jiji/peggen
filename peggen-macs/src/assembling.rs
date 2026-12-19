use crate::matching::lead;
use crate::syntax::{Apply, Attr, Elem, Grammar, Seq};
use proc_macro2::{Literal, Span, TokenStream};
use quote::{format_ident, quote};
use syn::{Expr, Fields, Ident, Lifetime};

/// Phase 2: `impl Assemble`, whose `assemble` takes the `Case` tag's `VIx` through `assembler.variant()` and runs
/// its `arm` through one `match` over its `get()`.
pub fn emit(grammar: &Grammar) -> TokenStream {
    let (ig, tg, input, extra) = header(grammar);
    let title = &grammar.title;
    let arms = (0..grammar.cases.len()).map(|case| {
        let body = arm(grammar, case);
        let case = Literal::u16_unsuffixed(case as u16);
        quote! { #case => #body, }
    });
    let name = title.to_string();
    quote! {
        impl #ig ::peggen::Assemble<#input, #extra> for #title #tg {
            #[allow(unused_variables)]
            fn assemble(assembler: &mut ::peggen::Assembler<#input>, extra: &mut #extra) -> Self {
                let variant = assembler.variant();
                match variant.get() {
                    #(#arms)*
                    _ => ::core::panic!("peggen: {:?} is not a variant of {}", variant, #name),
                }
            }
        }
    }
}

/// Phase 2 impl generics, type generics with the where clause, the input lifetime, and the extra type.
/// The input lifetime is the enum's first lifetime or a fresh `'input`; the extra type is `extra`'s or a fresh `Ex`.
fn header(grammar: &Grammar) -> (TokenStream, TokenStream, Lifetime, TokenStream) {
    let mut param = grammar.param.clone();
    let input = match grammar.param.lifetimes().next() {
        Some(found) => found.lifetime.clone(),
        None => {
            let fresh = Lifetime::new("'input", Span::call_site());
            param.params.insert(0, syn::GenericParam::Lifetime(syn::LifetimeParam::new(fresh.clone())));
            fresh
        }
    };
    let extra = match &grammar.setup.extra {
        Some(ty) => quote!(#ty),
        None => {
            param.params.push(syn::parse_quote!(Ex));
            quote!(Ex)
        }
    };
    let (ig, _, _) = param.split_for_impl();
    let (_, tg, wc) = grammar.param.split_for_impl();
    (quote!(#ig), quote!(#tg #wc), input, extra)
}

/// One case's arm of `assemble`: `PEGGEN_CALLS`, its `MatchVariant::CALLGROUPS`, which fulfills `lead::late`'s
/// obligation; reads its unit `backward`, then builds the variant, or the struct when `alone`, from bindings or the
/// closure.
fn arm(grammar: &Grammar, case: usize) -> TokenStream {
    let (own, (_, tg, _)) = (&grammar.title, grammar.param.split_for_impl());
    let (fixed, place) = (crate::lead::statical(quote!(#own #tg)), Literal::u16_unsuffixed(case as u16));
    let entry = &grammar.cases[case];
    let (Attr::Parse(body) | Attr::Error(_, body)) = &entry.attrs;
    let mut names = Vec::new();
    let reads = backward(grammar, &body.items, body.leads, false, &mut names);
    let fields: Vec<Ident> = entry.shape.iter().enumerate()
        .map(|(place, field)| field.ident.clone().unwrap_or_else(|| format_ident!("_{}", place)))
        .collect();
    let values = body.close.as_ref().map(|close| {
        let values: Vec<TokenStream> = names.iter().map(|name| quote!(#name)).collect();
        let call = apply(grammar, &Expr::Closure(close.clone()), &values);
        match fields.as_slice() {
            [field] => quote!(let #field = #call;),
            many => quote!(let (#(#many),*) = #call;),
        }
    });
    let title = &entry.title;
    let path = if grammar.alone { quote!(Self) } else { quote!(Self::#title) };
    let build = match &entry.shape {
        Fields::Named(_) => quote!(#path { #(#fields),* }),
        Fields::Unnamed(_) => quote!(#path(#(#fields),*)),
        Fields::Unit => quote!(#path),
    };
    quote!({
        #[allow(dead_code)]
        const PEGGEN_CALLS: [u128; 128] = <#fixed as ::peggen::MatchVariant<#place>>::CALLGROUPS;
        #reads
        #values
        #build
    })
}

/// Statements that read `seq`'s tags from its last: `leads` leading `Many` tags into `leadN`, the last first, then
/// its elements last to first; pushes the names of the values they pass onto `names`, in input order.
fn backward(grammar: &Grammar, seq: &Seq, leads: usize, group: bool, names: &mut Vec<Ident>) -> TokenStream {
    let counts = (0..leads).rev().map(lead);
    let reads: Vec<TokenStream> = seq.front.iter().chain(seq.after.iter().flatten())
        .map(|elem| element(grammar, elem, group, names))
        .collect();
    let reads = reads.into_iter().rev();
    quote! {
        #(let #counts = assembler.many();)*
        #(#reads)*
    }
}

/// Statements that read one element's tags; pushes the names of the values it passes onto `names`. A type is read
/// through `Assemble::assemble`; a `?`, `*` or `+` takes its count from `leadN` if leading, else from its `Many` tag;
/// a repetition reads each item before its separator, then `Open`, or, if `lead::late` holds, uses `behind`; `&` and
/// `!` read nothing.
/// SADDLER: SHAME(TALLFUNC)
fn element(grammar: &Grammar, elem: &Elem, group: bool, names: &mut Vec<Ident>) -> TokenStream {
    let (_, _, input, extra) = header(grammar);
    let fresh = format_ident!("_v{}", names.len());
    let value = match elem {
        Elem::Glued => return TokenStream::new(),
        Elem::Plain(_) if group => return TokenStream::new(),
        Elem::Plain(text) => quote!(#text),
        Elem::Regex(..) => quote!(assembler.text()),
        Elem::Typed(path, ..) => {
            let ty = if path.is_ident(&grammar.title) { quote!(Self) } else { quote!(#path) };
            quote!(<#ty as ::peggen::Assemble<#input, #extra>>::assemble(assembler, &mut *extra))
        }
        Elem::Field(name, ty) => {
            let read = quote!(<#ty as ::peggen::Assemble<#input, #extra>>::assemble(assembler, &mut *extra));
            if !group {
                return quote! { let #name = #read; };
            }
            read
        }
        Elem::Bound(_, inner) | Elem::Group(inner) => {
            let mut local = Vec::new();
            let leads = match &inner.apply {
                Apply::Folds(fold) | Apply::Zeros(fold) => fold.leads,
                Apply::Plain | Apply::Close(_) | Apply::Maybe(_) | Apply::Ahead | Apply::Avoid => 0,
                Apply::Given(_) | Apply::Lacks(_) => 0,
            };
            let reads = backward(grammar, &inner.inner, leads, true, &mut local);
            let count = match (&inner.apply, inner.order) {
                (Apply::Given(_), _) => quote!(1usize),
                (Apply::Lacks(_) | Apply::Zeros(_), _) => quote!(0usize),
                (_, Some(place)) => {
                    let place = lead(place);
                    quote!(#place)
                }
                (_, None) => quote!(assembler.many()),
            };
            let values: Vec<TokenStream> = local.iter().map(|name| quote!(#name)).collect();
            let tuple = match values.as_slice() {
                [one] => one.clone(),
                many => quote!((#(#many),*)),
            };
            let value = match &inner.apply {
                Apply::Ahead | Apply::Avoid => return TokenStream::new(),
                Apply::Plain => quote!({ #reads #tuple }),
                Apply::Close(close) => {
                    let call = apply(grammar, close, &values);
                    quote!({ #reads #call })
                }
                Apply::Maybe(close) | Apply::Given(close) | Apply::Lacks(close) => {
                    let call = apply(grammar, close, &[quote!(found)]);
                    quote!({
                        let found = if #count == 1 {
                            #reads
                            ::core::option::Option::Some(#tuple)
                        } else {
                            ::core::option::Option::None
                        };
                        #call
                    })
                }
                Apply::Folds(fold) | Apply::Zeros(fold) => {
                    let mut dropped = Vec::new();
                    let delim = fold.delim.as_deref().map(|delim| element(grammar, delim, true, &mut dropped));
                    let (start, merge) = (&fold.start, &fold.merge);
                    let start = match grammar.setup.extra {
                        Some(_) => apply(grammar, start, &[]),
                        None => quote!(#start),
                    };
                    let mut args = vec![quote!(&mut acc)];
                    args.extend(values.iter().cloned());
                    let call = apply(grammar, merge, &args);
                    let within = quote! {
                        let count = #count;
                        for index in 0..count {
                            #reads
                            #call;
                            if index > 0 { #delim }
                        }
                    };
                    let read = match (&inner.apply, inner.order) {
                        (Apply::Zeros(_), _) => within,
                        (_, None) => quote! { #within assembler.open(); },
                        (_, Some(_)) => {
                            let late = crate::lead::late(inner);
                            quote! {
                                if #late {
                                    let held = assembler.behind(#count, |assembler, sep| {
                                        #reads
                                        if sep { #delim }
                                        #tuple
                                    });
                                    for #tuple in held { #call; }
                                } else {
                                    #within
                                    if count > 0 { assembler.open(); }
                                }
                            }
                        }
                    };
                    quote!({
                        let mut acc = #start;
                        #read
                        acc
                    })
                }
            };
            if let Elem::Bound(name, _) = elem {
                return quote! { let #name = #value; };
            }
            value
        }
    };
    names.push(fresh.clone());
    quote! { let #fresh = #value; }
}

/// `callN(closure, values…)`, with `&mut *extra` last when `extra` is declared.
fn apply(grammar: &Grammar, closure: &Expr, values: &[TokenStream]) -> TokenStream {
    let mut args = values.to_vec();
    if grammar.setup.extra.is_some() {
        args.push(quote!(&mut *extra));
    }
    let call = format_ident!("call{}", args.len());
    quote!(::peggen::#call(#closure, #(#args),*))
}
