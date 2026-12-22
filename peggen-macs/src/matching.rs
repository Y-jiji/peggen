use crate::automaton;
use crate::check;
use crate::syntax::{Apply, Elem, Grammar, Group};
use proc_macro2::{Ident, Literal, TokenStream, TokenTree};
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;

/// **Callee** a call's type, each lifetime `'static`, and its `@{…}` names
type Callee = (TokenStream, Vec<String>);

/// **Skip** what a skip can start with, as `VariantInfo::leadbyte`, and whether it can eat nothing
type Skip = ([u8; 32], bool);

/// **Next** what can come at a point of a rule before more input is eaten
/// - `byte` each byte a terminal there, or the space before it, starts with; as `VariantInfo::leadbyte`
/// - `call` each call that can run there
/// - `last` whether the rule can end there
#[derive(Clone, Default)]
struct Next {
    byte: [u8; 32],
    call: Vec<Callee>,
    last: bool,
}

/// **emit** phase 1 of the grammar
/// - `grammar` the checked grammar
/// - `@return` `static PEGGEN_SPACE` if `space` is set, `static PEGGEN_INFO`, and `unsafe impl Match` pointing at it
pub fn emit(grammar: &Grammar) -> syn::Result<TokenStream> {
    let title = &grammar.title;
    let (ig, tg, wc) = grammar.param.split_for_impl();
    let setup = &grammar.setup;
    let (decl, space, skip): (_, _, Skip) = match &setup.space {
        Some(text) => {
            let regex = automaton::compile(text)?;
            let decl = quote!(static PEGGEN_SPACE: ::peggen::Regex = #regex;);
            let skip = (automaton::leadbyte(text)?, automaton::nullable(text)?);
            (decl, quote!(::core::option::Option::Some(&PEGGEN_SPACE)), skip)
        }
        None => (TokenStream::new(), quote!(::core::option::Option::None), ([0; 32], true)),
    };
    let mut vars = Vec::new();
    for (numb, case) in grammar.cases.iter().enumerate() {
        let (numb, name) = (Literal::u8_unsuffixed(numb as u8), case.title.to_string());
        let steps = sequence(grammar, &case.parse.items);
        let (end, mut found) = (Next { last: true, ..Next::default() }, Vec::new());
        let leadbyte = walk(grammar, &skip, &case.parse.items, &end, Some(&mut found))?.byte;
        let leadnont = found.iter().map(|(callee, next)| callinfo(callee, next));
        vars.push(quote!(::peggen::VariantInfo {
            numb: #numb,
            name: #name,
            func: |m| { #steps ::peggen::Failable::Pass },
            leadnont: &[#(#leadnont),*],
            leadbyte: [#(#leadbyte),*],
        }));
    }
    let (name, trimhead, trimtail) = (title.to_string(), setup.start, setup.trail);
    let (skipbyte, skipnone) = skip;
    Ok(quote! {
        #decl
        static PEGGEN_INFO: ::peggen::TypeInfo = ::peggen::TypeInfo {
            path: ::core::concat!(::core::module_path!(), "::", #name, "@", ::core::line!(), ":", ::core::column!()),
            vars: &[#(#vars),*],
            space: #space,
            trimhead: #trimhead,
            trimtail: #trimtail,
            skipbyte: [#(#skipbyte),*],
            skipnone: #skipnone,
        };
        unsafe impl #ig ::peggen::Match for #title #tg #wc {
            const INFO: *const ::peggen::TypeInfo = &raw const PEGGEN_INFO;
        }
    })
}

/// **callinfo** the `CallInfo` of one leading call
/// - `callee` the call
/// - `next` what can come right after it
/// - `@return` the expression
fn callinfo(callee: &Callee, next: &Next) -> TokenStream {
    let ((ty, names), byte, last) = (callee, next.byte, next.last);
    let nextnont = next.call.iter().map(|(ty, names)| {
        quote!((<#ty as ::peggen::Match>::INFO, &[#(#names),*] as &[&str]))
    });
    quote!(::peggen::CallInfo {
        calltype: <#ty as ::peggen::Match>::INFO,
        callname: &[#(#names),*],
        nextnont: &[#(#nextnont),*],
        nextbyte: [#(#byte),*],
        nextnone: #last,
    })
}

/// **sequence** statements that match a sequence
/// - `grammar` the checked grammar
/// - `elems` the sequence
/// - `@return` per element, a statement returning `Miss` if it misses; between two, the same for `m.space` unless `_`
fn sequence(grammar: &Grammar, elems: &[Elem]) -> TokenStream {
    let skip = grammar.setup.space.as_ref().map(|_| {
        quote!(if let ::peggen::Failable::Miss = m.space(&PEGGEN_SPACE) { return ::peggen::Failable::Miss; })
    });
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
/// - `elem` the element; a call's group comes from `all` or `select` in a `const` block spanned at its type
/// - `@return` a `literal`, `regex` or `choose` call, or what `grouped` gives for a group, giving its `Failable`
fn express(grammar: &Grammar, elem: &Elem) -> TokenStream {
    if let Some((ty, names)) = callee(grammar, elem) {
        let info = quote!(::peggen::TypeInfo::of::<#ty>());
        let group = match names.is_empty() {
            true => quote_spanned!(ty.span()=> const { &#info.all() }),
            false => quote_spanned!(ty.span()=> const { &#info.select(&[#(#names),*]) }),
        };
        return quote!(m.choose(#group));
    }
    match elem {
        Elem::Plain(text) => quote!(m.literal(#text)),
        Elem::Regex(text) => {
            let regex = automaton::compile(text).unwrap_or_else(syn::Error::into_compile_error);
            quote!({
                static PEGGEN_REGEX: ::peggen::Regex = #regex;
                m.regex(&PEGGEN_REGEX)
            })
        }
        Elem::Bound(_, group) | Elem::Group(group) => grouped(grammar, group),
        _ => quote!(::peggen::Failable::Pass),
    }
}

/// **grouped** the expression that matches a group
/// - `grammar` the checked grammar
/// - `group` the group: `?` to `m.maybe`; `*`, `+` to `m.repeat`, with its `sep` inside `m.skip`
/// - `@return` a block, or a `maybe` or `repeat` call on closures that each match an item, giving its `Failable`
fn grouped(grammar: &Grammar, group: &Group) -> TokenStream {
    let inner = sequence(grammar, &group.inner);
    let item = quote!(|m| { #inner ::peggen::Failable::Pass });
    let fold = match &group.apply {
        Apply::Plain | Apply::Close(_) => return quote!({ #inner ::peggen::Failable::Pass }),
        Apply::Maybe(_) => return quote!(m.maybe(#item)),
        Apply::Folds(fold) => fold,
    };
    let skip = grammar.setup.space.as_ref().map(|_| {
        quote!(if let ::peggen::Failable::Miss = m.space(&PEGGEN_SPACE) { return ::peggen::Failable::Miss; })
    });
    let sep = match (&fold.delim, &skip) {
        (None, None) => quote!(|_| ::peggen::Failable::Pass),
        (None, Some(skip)) => quote!(|m| { #skip ::peggen::Failable::Pass }),
        (Some(delim), _) => {
            let step = express(grammar, delim);
            let step = quote!(if let ::peggen::Failable::Miss = #step { return ::peggen::Failable::Miss; });
            quote!(|m| m.skip(|m| { #skip #step #skip ::peggen::Failable::Pass }))
        }
    };
    let least = fold.least;
    quote!(m.repeat(#least, #sep, #item))
}

/// **callee** the type and names of a call, as the static `TypeInfo` writes them
/// - `grammar` the checked grammar; its own type is written with each lifetime `'static`, not as `Self`
/// - `elem` the element
/// - `@return` the callee if `elem` is a call or a field, else none
fn callee(grammar: &Grammar, elem: &Elem) -> Option<Callee> {
    let (ty, names) = match elem {
        Elem::Typed(path, names) => {
            let statics: Vec<TokenStream> = grammar.param.lifetimes().map(|_| quote!('static)).collect();
            let own = path.is_ident(&grammar.title) && !statics.is_empty();
            (if own { quote!(#path<#(#statics),*>) } else { quote!(#path) }, names.as_slice())
        }
        Elem::Field(_, ty) => (quote!(#ty), &[][..]),
        _ => return None,
    };
    Some((erase(ty), names.iter().map(Ident::to_string).collect()))
}

/// **erase** a type with each lifetime made `'static`, as a static needs
/// - `tokens` the type
/// - `@return` the type
fn erase(tokens: TokenStream) -> TokenStream {
    let (mut tick, mut out) = (false, TokenStream::new());
    for tree in tokens {
        let tree = match tree {
            TokenTree::Ident(word) if tick => TokenTree::Ident(Ident::new("static", word.span())),
            TokenTree::Group(group) => {
                let mut fresh = proc_macro2::Group::new(group.delimiter(), erase(group.stream()));
                fresh.set_span(group.span());
                TokenTree::Group(fresh)
            }
            other => other,
        };
        tick = matches!(&tree, TokenTree::Punct(punct) if punct.as_char() == '\'');
        out.extend([tree]);
    }
    out
}

/// **walk** what can come at the front of `elems` when `then` comes after them
/// - `grammar` the checked grammar
/// - `skip` the type's skip, which stands between two elements but where `_` is
/// - `elems` a sequence
/// - `then` what can come right after it
/// - `out` none unless the sequence starts before the rule eats input; then gets each leading call with its `Next`;
///   a call past a skip that must eat does not lead
/// - `@return` what can come at its front
fn walk(
    grammar: &Grammar, skip: &Skip, elems: &[Elem], then: &Next, mut out: Option<&mut Vec<(Callee, Next)>>,
) -> syn::Result<Next> {
    let (mut next, none) = (then.clone(), skip.1);
    for (place, elem) in elems.iter().enumerate().rev() {
        if let Elem::Glued = elem {
            continue;
        }
        // [1] a skip right before
        let gap = place > 0 && !matches!(elems[place - 1], Elem::Glued);
        let lead = check::empty(&elems[..place], none) && (none || !gap);
        next = front(grammar, skip, elem, &next, if lead { out.as_deref_mut() } else { None })?;
        if gap {
            next.skipped(skip);
        }
    }
    Ok(next)
}

/// **front** what can come at the front of `elem` when `then` comes after it
/// - `grammar` the checked grammar
/// - `skip` as in `walk`
/// - `elem` the element; after an item of a repetition comes `sep` or another item, each after space, or `then`
/// - `then` what can come right after it
/// - `out` as in `walk`
/// - `@return` what can come at its front
fn front(
    grammar: &Grammar, skip: &Skip, elem: &Elem, then: &Next, out: Option<&mut Vec<(Callee, Next)>>,
) -> syn::Result<Next> {
    let mut next = Next::default();
    if let Some(callee) = callee(grammar, elem) {
        if let Some(out) = out {
            out.push((callee.clone(), then.clone()));
        }
        next.call.push(callee);
        return Ok(next);
    }
    let group = match elem {
        Elem::Plain(text) => {
            let byte = text.value().as_bytes()[0];
            next.byte[usize::from(byte / 8)] |= 1 << (byte % 8);
            return Ok(next);
        }
        Elem::Regex(text) => return Ok(Next { byte: automaton::leadbyte(text)?, ..next }),
        Elem::Bound(_, group) | Elem::Group(group) => group,
        _ => return Ok(then.clone()),
    };
    let fold = match &group.apply {
        Apply::Plain | Apply::Close(_) => return walk(grammar, skip, &group.inner, then, out),
        Apply::Maybe(_) => {
            next = walk(grammar, skip, &group.inner, then, out)?;
            next.join(then);
            return Ok(next);
        }
        Apply::Folds(fold) => fold,
    };
    // [1] what follows an item
    let mut after = walk(grammar, skip, &group.inner, &Next::default(), None)?;
    after.skipped(skip);
    if let Some(delim) = &fold.delim {
        after = front(grammar, skip, delim, &after, None)?;
        after.skipped(skip);
    }
    after.join(then);
    next = walk(grammar, skip, &group.inner, &after, out)?;
    if fold.least == 0 {
        next.join(then);
    }
    Ok(next)
}

impl Next {
    /// **join** adds what `other` holds
    /// - `other` the other
    fn join(&mut self, other: &Next) {
        self.byte.iter_mut().zip(other.byte).for_each(|(into, from)| *into |= from);
        for (ty, names) in &other.call {
            if !self.call.iter().any(|(mine, held)| mine.to_string() == ty.to_string() && held == names) {
                self.call.push((ty.clone(), names.clone()));
            }
        }
        self.last |= other.last;
    }

    /// **skipped** what can come where a skip stands right before what `self` holds
    /// - `skip` the skip; unless it can eat nothing, only its bytes can come there
    fn skipped(&mut self, skip: &Skip) {
        let &(byte, none) = skip;
        if !none {
            *self = Next::default();
        }
        self.byte.iter_mut().zip(byte).for_each(|(into, from)| *into |= from);
    }
}
