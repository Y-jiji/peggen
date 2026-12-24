use crate::syntax::{Apply, Case, Elem, Grammar, Group};
use proc_macro2::{Literal, Span, TokenStream};
use quote::{ToTokens, format_ident, quote};
use syn::{Expr, Fields, Ident, Lifetime};

/// **emit** phase 2 of the grammar
/// - `grammar` the checked grammar
/// - `@return` `impl Assemble` over the extra type, whose `assemble` takes the variant, then runs its `arm`
pub fn emit(grammar: &Grammar) -> TokenStream {
    let (ig, tg, input) = header(grammar);
    let source = Ident::new("peggen_input", Span::mixed_site());
    let extra = extra(grammar);
    let title = &grammar.title;
    let arms = grammar.cases.iter().enumerate().map(|(numb, case)| {
        let body = arm(grammar, case, &input);
        let numb = Literal::u8_unsuffixed(numb as u8);
        quote! { #numb => #body, }
    });
    let name = title.to_string();
    quote! {
        impl #ig ::peggen::Assemble<#input, #extra> for #title #tg {
            #[allow(unused_variables)]
            fn assemble(
                assembler: &mut impl ::peggen::Assembler<#input>, #source: &#input str, extra: &mut #extra,
            ) -> Self {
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

/// **arm** the arm of one variant
/// - `grammar` the checked grammar
/// - `case` the variant, whose matches it reads; its fields or closure build the value
/// - `input` the input lifetime
/// - `@return` a block that reads the case's matches from the last and builds it from its fields or its closure
fn arm(grammar: &Grammar, case: &Case, input: &Lifetime) -> TokenStream {
    let mut names = Vec::new();
    let reads = backward(grammar, &case.parse.items, false, input, &mut names);
    let fields = case.fields();
    let values = case.parse.close.as_ref().map(|close| {
        let call = apply(grammar, &Expr::Closure(close.clone()), &names);
        match fields.as_slice() {
            [field] => quote!(let #field = #call;),
            many => quote!(let (#(#many),*) = #call;),
        }
    });
    let title = &case.title;
    let path = if grammar.alone { quote!(Self) } else { quote!(Self::#title) };
    let build = match &case.shape {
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
/// - `elem` the element, with no value for `_`, `%`, or a literal inside a group
/// - `group` whether it is inside a group
/// - `input` the input lifetime
/// - `names` gets the name of the value it passes on, if any
/// - `@return` the statements
fn element(grammar: &Grammar, elem: &Elem, group: bool, input: &Lifetime, names: &mut Vec<Ident>) -> TokenStream {
    let fresh = format_ident!("peggen_v{}", names.len());
    let source = Ident::new("peggen_input", Span::mixed_site());
    let value = match elem {
        Elem::Plain(_) if group => return TokenStream::new(),
        Elem::Glued | Elem::Point => return TokenStream::new(),
        Elem::Plain(text) => quote!(#text),
        Elem::Regex(_) => quote!(assembler.text(#source)),
        Elem::Typed(path, _) => {
            let ty = if path.is_ident(&grammar.title) { quote!(Self) } else { quote!(#path) };
            let extra = extra(grammar);
            quote! {
                <#ty as ::peggen::Assemble<#input, #extra>>::assemble(assembler, #source, &mut *extra)
            }
        }
        Elem::Field(name, ty) => {
            let extra = extra(grammar);
            let read = quote! {
                <#ty as ::peggen::Assemble<#input, #extra>>::assemble(assembler, #source, &mut *extra)
            };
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
/// - `group` the group; a `?` reads its count, then one item or none; folds go to `folded`
/// - `input` the input lifetime
/// - `@return` a block giving the value, or none for a closure-free `?` or repetition, which only stands in a `sep`
fn grouped(grammar: &Grammar, group: &Group, input: &Lifetime) -> Option<TokenStream> {
    let mut local = Vec::new();
    let reads = backward(grammar, &group.inner, true, input, &mut local);
    let tuple = match local.as_slice() {
        [one] => quote!(#one),
        many => quote!((#(#many),*)),
    };
    let (close, count) = match &group.apply {
        Apply::Plain => return Some(quote!({ #reads #tuple })),
        Apply::Close(close) => {
            let call = apply(grammar, close, &local);
            return Some(quote!({ #reads #call }));
        }
        Apply::Folds(_) => return folded(grammar, group, input),
        Apply::Maybe(close) => (close.as_ref()?, quote!(assembler.many())),
    };
    let call = apply(grammar, close, &[quote!(peggen_found)]);
    Some(quote!({
        let peggen_found = if #count == 1 {
            #reads
            ::core::option::Option::Some(#tuple)
        } else {
            ::core::option::Option::None
        };
        #call
    }))
}

/// **folded** the expression that reads a repetition's items from the last and folds them first to last
/// - `grammar` the checked grammar
/// - `group` the repetition
/// - `input` the input lifetime
/// - `@return` a block giving the accumulator, or none for a closure-free repetition, which only stands in a `sep`
fn folded(grammar: &Grammar, group: &Group, input: &Lifetime) -> Option<TokenStream> {
    let Apply::Folds(fold) = &group.apply else {
        return None;
    };
    let (start, merge) = fold.close.as_ref()?;
    let mut local = Vec::new();
    let reads = backward(grammar, &group.inner, true, input, &mut local);
    let start = match grammar.setup.extra {
        Some(_) => apply::<TokenStream>(grammar, start, &[]),
        None => start.to_token_stream(),
    };
    let mut args = vec![quote!(&mut peggen_acc)];
    args.extend(local.iter().map(|name| quote!(#name)));
    let call = apply(grammar, merge, &args);
    Some(quote!({
        let mut peggen_acc = #start;
        for _ in 0..assembler.many() {
            #reads
            #call;
        }
        peggen_acc
    }))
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
