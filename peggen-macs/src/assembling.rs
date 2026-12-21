use crate::syntax::{Apply, Elem, Fold, Grammar, Group};
use proc_macro2::{Literal, Span, TokenStream};
use quote::{ToTokens, format_ident, quote};
use syn::{Expr, Fields, Ident, Lifetime};

/// **emit** phase 2 of the grammar
/// - `grammar` the checked grammar
/// - `@return` `impl Assemble` over the extra type, whose `assemble` takes the variant, then runs its `arm`
pub fn emit(grammar: &Grammar) -> TokenStream {
    let (ig, tg, input) = header(grammar);
    let extra = extra(grammar);
    let title = &grammar.title;
    let arms = (0..grammar.cases.len()).map(|case| {
        let body = arm(grammar, case, &input);
        let case = Literal::u8_unsuffixed(case as u8);
        quote! { #case => #body, }
    });
    let name = title.to_string();
    quote! {
        impl #ig ::peggen::Assemble<#input, #extra> for #title #tg {
            #[allow(unused_variables)]
            fn assemble(assembler: &mut ::peggen::Assembler<#input>, extra: &mut #extra) -> Self {
                let variant = assembler.variant();
                match variant {
                    #(#arms)*
                    _ => ::core::panic!("peggen: {:?} is not a variant of {}", variant, #name),
                }
            }
        }
    }
}

/// **header** what `impl Assemble` is generic over
/// - `grammar` the checked grammar
/// - `@return` the impl generics, with `PeggenEx` without `extra`; the type generics and where clause; the lifetime
fn header(grammar: &Grammar) -> (TokenStream, TokenStream, Lifetime) {
    let mut param = grammar.param.clone();
    let input = match grammar.param.lifetimes().next() {
        Some(found) => found.lifetime.clone(),
        None => {
            let fresh = Lifetime::new("'input", Span::call_site());
            param.params.insert(0, syn::GenericParam::Lifetime(syn::LifetimeParam::new(fresh.clone())));
            fresh
        }
    };
    if grammar.setup.extra.is_none() {
        param.params.push(syn::parse_quote!(PeggenEx));
    }
    let (ig, _, _) = param.split_for_impl();
    let (_, tg, wc) = grammar.param.split_for_impl();
    (quote!(#ig), quote!(#tg #wc), input)
}

/// **extra** the extra type of `impl Assemble`
/// - `grammar` the checked grammar
/// - `@return` `T` under `extra = T`, else the impl's parameter `PeggenEx`
fn extra(grammar: &Grammar) -> TokenStream {
    match &grammar.setup.extra {
        Some(ty) => quote!(#ty),
        None => quote!(PeggenEx),
    }
}

/// **arm** the arm of one case
/// - `grammar` the checked grammar
/// - `case` the case, by place
/// - `input` the input lifetime
/// - `@return` a block that reads the case's matches from the last and builds it from its fields or its closure
fn arm(grammar: &Grammar, case: usize, input: &Lifetime) -> TokenStream {
    let entry = &grammar.cases[case];
    let mut names = Vec::new();
    let reads = backward(grammar, &entry.parse.items, false, input, &mut names);
    let fields = entry.fields();
    let values = entry.parse.close.as_ref().map(|close| {
        let call = apply(grammar, &Expr::Closure(close.clone()), &names);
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
        #reads
        #values
        #build
    })
}

/// **backward** statements that read a sequence's matches from the last
/// - `grammar` the checked grammar
/// - `elems` the sequence
/// - `group` whether it is inside a group
/// - `input` the input lifetime
/// - `names` gets the names of the values the sequence passes on, in input order
/// - `@return` the statements
fn backward(grammar: &Grammar, elems: &[Elem], group: bool, input: &Lifetime, names: &mut Vec<Ident>) -> TokenStream {
    let reads: Vec<TokenStream> = elems.iter().map(|elem| element(grammar, elem, group, input, names)).collect();
    let reads = reads.into_iter().rev();
    quote! { #(#reads)* }
}

/// **element** statements that read one element's matches
/// - `grammar` the checked grammar
/// - `elem` the element; a literal passes its text on at a rule's top only; `_` and a predicate pass nothing
/// - `group` whether it is inside a group
/// - `input` the input lifetime
/// - `names` gets the name of the value it passes on, if any
/// - `@return` the statements
fn element(grammar: &Grammar, elem: &Elem, group: bool, input: &Lifetime, names: &mut Vec<Ident>) -> TokenStream {
    let fresh = format_ident!("peggen_v{}", names.len());
    let value = match elem {
        Elem::Plain(_) if group => return TokenStream::new(),
        Elem::Glued => return TokenStream::new(),
        Elem::Plain(text) => quote!(#text),
        Elem::Regex(_) => quote!(assembler.text()),
        Elem::Typed(path, _) => {
            let ty = if path.is_ident(&grammar.title) { quote!(Self) } else { quote!(#path) };
            let extra = extra(grammar);
            quote!(<#ty as ::peggen::Assemble<#input, #extra>>::assemble(assembler, &mut *extra))
        }
        Elem::Field(name, ty) => {
            let extra = extra(grammar);
            let read = quote!(<#ty as ::peggen::Assemble<#input, #extra>>::assemble(assembler, &mut *extra));
            if !group {
                return quote! { let #name = #read; };
            }
            read
        }
        Elem::Bound(_, inner) | Elem::Group(inner) => {
            let Some(value) = grouped(grammar, inner, input) else {
                return TokenStream::new();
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

/// **grouped** the expression that reads a group's matches from the last and gives its value
/// - `grammar` the checked grammar
/// - `group` the group; a fold reads its items first to last, each `sep` after its item, and drops `sep`'s values
/// - `input` the input lifetime
/// - `@return` a block giving the value, or none for a predicate or a closure-free group in one, which record nothing
fn grouped(grammar: &Grammar, group: &Group, input: &Lifetime) -> Option<TokenStream> {
    let mut local = Vec::new();
    let reads = backward(grammar, &group.inner, true, input, &mut local);
    let tuple = match local.as_slice() {
        [one] => quote!(#one),
        many => quote!((#(#many),*)),
    };
    let value = match &group.apply {
        Apply::Looks(_) | Apply::Maybe(None) | Apply::Folds(Fold { close: None, .. }) => return None,
        Apply::Plain => quote!({ #reads #tuple }),
        Apply::Close(close) => {
            let call = apply(grammar, close, &local);
            quote!({ #reads #call })
        }
        Apply::Maybe(Some(close)) => {
            let call = apply(grammar, close, &[quote!(peggen_found)]);
            quote!({
                let peggen_found = if assembler.many() == 1 {
                    #reads
                    ::core::option::Option::Some(#tuple)
                } else {
                    ::core::option::Option::None
                };
                #call
            })
        }
        Apply::Folds(Fold { close: Some((start, merge)), delim, .. }) => {
            let delim = delim.as_deref().map(|delim| element(grammar, delim, true, input, &mut Vec::new()));
            let start = match grammar.setup.extra {
                Some(_) => apply::<TokenStream>(grammar, start, &[]),
                None => start.to_token_stream(),
            };
            let mut args = vec![quote!(&mut peggen_acc)];
            args.extend(local.iter().map(|name| quote!(#name)));
            let call = apply(grammar, merge, &args);
            quote!({
                let mut peggen_acc = #start;
                for peggen_nth in 0..assembler.many() {
                    #reads
                    #call;
                    if peggen_nth > 0 { #delim }
                }
                peggen_acc
            })
        }
    };
    Some(value)
}

/// **apply** a closure's call on values
/// - `grammar` the checked grammar; under `extra = T`, `&mut *extra` goes after the values
/// - `Tk` the type of a value's tokens
/// - `closure` the closure
/// - `values` its arguments
/// - `@return` `::peggen::callN(closure, values…)`, with `&mut *extra` last under `extra = T`
fn apply<Tk: ToTokens>(grammar: &Grammar, closure: &Expr, values: &[Tk]) -> TokenStream {
    let mut args: Vec<TokenStream> = values.iter().map(|value| quote!(#value)).collect();
    if grammar.setup.extra.is_some() {
        args.push(quote!(&mut *extra));
    }
    let call = format_ident!("call{}", args.len());
    quote!(::peggen::#call(#closure, #(#args),*))
}
