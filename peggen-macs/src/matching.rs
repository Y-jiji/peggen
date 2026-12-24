use crate::automaton;
use crate::check;
use crate::syntax::{Apply, Elem, Grammar, Group};
use proc_macro2::{Ident, Literal, TokenStream, TokenTree};
use quote::{format_ident, quote};
use std::collections::BTreeMap;

/// **Callee** a call's type, each lifetime `'static`, and its `@{…}` names
type Callee = (TokenStream, Vec<String>);

/// **Tables** declarations shared by matching and generation within a grammar
/// - `groups` the selector of each list of variant names
/// - `tokens` the name and DFA of each distinct terminal regex
#[derive(Default)]
struct Tables {
    groups: Vec<(Ident, Vec<String>)>,
    tokens: BTreeMap<String, (Ident, TokenStream)>,
}

/// **Skip** what a skip can start with, as `VariantInfo::leadbyte`, and whether it can eat nothing
type Skip = ([u8; 32], bool);

/// **Mode** how a generated step handles failure
/// - `Plain` passes escalation through and backtracks on a miss
/// - `After` escalates a miss after a commit point
/// - `Error` backtracks on either failure inside a handler
/// - `Build` emits one derivation, omitting commit points and error handlers
#[derive(Clone, Copy)]
enum Mode {
    Plain,
    After,
    Error,
    Build,
}

/// **Next** what can come at a point of a rule before more input is eaten
/// - `byte` each byte a terminal there, or the space before it, starts with; as `VariantInfo::leadbyte`
/// - `call` each call that can run there
/// - `last` whether the rule can end there
/// - `skip` whether a skip stands right at that point, every way through
#[derive(Clone, Default)]
struct Next {
    byte: [u8; 32],
    call: Vec<Callee>,
    last: bool,
    skip: bool,
}

/// **emit** generates matching code and static grammar facts
/// - `grammar` the checked grammar
/// - `@return` the statics and trait implementations
/// SHAME(TALLFUNC)
pub fn emit(grammar: &Grammar) -> syn::Result<TokenStream> {
    let title = &grammar.title;
    let (ig, tg, wc) = grammar.param.split_for_impl();
    let setup = &grammar.setup;
    let nullable = setup.empty;
    let (decl, space, skip): (_, _, Skip) = match &setup.space {
        Some(text) => {
            let regex = automaton::compile(text)?;
            let decl = quote!(static PEGGEN_SPACE: ::peggen::Regex = #regex;);
            let skip = (automaton::leadbyte(text)?, automaton::nullable(text)?);
            (decl, quote!(::core::option::Option::Some(&PEGGEN_SPACE)), skip)
        }
        None => (TokenStream::new(), quote!(::core::option::Option::None), ([0; 32], true)),
    };
    let (own, mut vars, mut arms) = (own(grammar).to_string(), Vec::new(), Vec::new());
    let mut sets = Tables::default();
    for (numb, case) in grammar.cases.iter().enumerate() {
        let number = Literal::u8_unsuffixed(numb as u8);
        let mode = if case.fault.is_some() { Mode::Error } else { Mode::Plain };
        let steps = sequence(grammar, &case.parse.items, mode, &mut sets);
        arms.push(quote!(#number => {
            fn rule<PeggenRoot: ::peggen::Pattern>(m: &mut ::peggen::Matcher<'_, PeggenRoot>) -> ::peggen::Failable {
                #steps
                ::peggen::Failable::Pass
            }
            rule(m)
        }));
        if case.fault.is_some() {
            continue;
        }
        let name = case.title.to_string();
        let (end, mut found, mut every) = (Next { last: true, ..Next::default() }, Vec::new(), Vec::new());
        let front = walk(grammar, &skip, &case.parse.items, &end, Some(&mut found))?;
        // [1] own calls start every way
        let mine = front.call.iter().all(|(ty, _)| ty.to_string() == own);
        let head = front.byte == [0; 32] && !front.call.is_empty() && mine;
        calls(grammar, &case.parse.items, &mut every);
        // [2] optional handler calls
        let ordinary = found.len();
        for handler in grammar.cases[numb + 1..].iter().take_while(|case| case.fault.is_some()) {
            walk(grammar, &skip, &handler.parse.items, &end, Some(&mut found))?;
            calls(grammar, &handler.parse.items, &mut every);
        }
        let leadcall = found.iter().enumerate().map(|(index, (callee, next))| {
            callinfo(grammar, callee, next, head && index < ordinary)
        });
        let rulecall = every.iter().map(|(ty, names)| {
            quote!({
                ::core::assert!(!<#ty as ::peggen::PatternInfo>::NULLABLE, "peggen: a nullable root cannot be called");
                (<#ty as ::peggen::PatternInfo>::INFO, &[#(#names),*] as &[&str])
            })
        });
        let leadbyte = if front.last { [u8::MAX; 32] } else { front.byte };
        vars.push(quote!(::peggen::VariantInfo {
            numb: #number,
            name: #name,
            leadcall: &[#(#leadcall),*],
            leadbyte: [#(#leadbyte),*],
            rulecall: &[#(#rulecall),*],
        }));
    }
    let errors = grammar.cases.iter().any(|case| case.fault.is_some()).then(|| {
        let messages = grammar.cases.iter().map(|case| match &case.fault {
            Some(text) => quote!(::core::option::Option::Some(#text)),
            None => quote!(::core::option::Option::None),
        });
        quote!(const ERRORS: &'static [::core::option::Option<&'static str>] = &[#(#messages),*];)
    });
    let (name, trimhead, trimtail) = (title.to_string(), setup.start, setup.trail);
    let ((skipbyte, skipnone), pattern) = (skip, pattern(grammar));
    let fuzz = if cfg!(feature = "fuzz") { generate(grammar, &mut sets) } else { TokenStream::new() };
    let terminals = sets.tokens.values().map(|(name, regex)| quote! {
        static #name: ::peggen::Regex = #regex;
    });
    let selectors = sets.groups.iter().map(|(marker, names)| quote! {
        struct #marker;
        impl ::peggen::GroupSelector for #marker {
            const NAMES: &'static [&'static str] = &[#(#names),*];
        }
    });
    Ok(quote! {
        #decl
        #(#terminals)*
        #(#selectors)*
        static PEGGEN_INFO: ::peggen::TypeInfo = ::peggen::TypeInfo {
            path: ::core::concat!(::core::module_path!(), "::", #name, "@", ::core::line!(), ":", ::core::column!()),
            vars: &[#(#vars),*],
            space: #space,
            trimhead: #trimhead,
            trimtail: #trimtail,
            skipbyte: [#(#skipbyte),*],
            skipnone: #skipnone,
        };
        unsafe impl #ig ::peggen::PatternInfo for #title #tg #wc {
            const INFO: *const ::peggen::TypeInfo = &raw const PEGGEN_INFO;
            const NULLABLE: bool = #nullable;
            #errors
            fn variant<PeggenRoot: ::peggen::Pattern>(
                m: &mut ::peggen::Matcher<'_, PeggenRoot>, numb: u8,
            ) -> ::peggen::Failable {
                match numb {
                    #(#arms)*
                    _ => ::core::unreachable!("peggen: a variant `numb` past the type's variants"),
                }
            }
        }
        #pattern
        #fuzz
    })
}

/// **generate** implements recursive generation of ordinary variants in declaration order
/// - `grammar` the checked grammar
/// - `sets` the same declarations used by the matcher
/// - `@return` the implementation, including whether this type is an entry
fn generate(grammar: &Grammar, sets: &mut Tables) -> TokenStream {
    let (ig, tg, wc) = grammar.param.split_for_impl();
    let (title, entry) = (&grammar.title, grammar.setup.fuzzy);
    let arms = grammar.cases.iter().enumerate().filter_map(|(numb, case)| {
        if case.fault.is_some() {
            return None;
        }
        let number = Literal::u8_unsuffixed(numb as u8);
        let steps = sequence(grammar, &case.parse.items, Mode::Build, sets);
        Some(quote!(#number => { #steps }))
    });
    quote! {
        impl #ig ::peggen::Fuzz for #title #tg #wc {
            const ENTRY: bool = #entry;
            fn emit(m: &mut ::peggen::Generator<'_>, numb: u8) {
                match numb {
                    #(#arms)*
                    _ => ::core::unreachable!(),
                }
            }
        }
    }
}

/// **pattern** with `root`, `impl Pattern`, its lengths read from the type's `TypeAnalysis`, and a use of its `GROUP`,
/// which builds it at compile time, so a bad call fails there; else nothing
/// - `grammar` the checked grammar
/// - `@return` the items and the statement
fn pattern(grammar: &Grammar) -> TokenStream {
    if !grammar.setup.entry {
        return TokenStream::new();
    }
    let (title, own) = (&grammar.title, own(grammar));
    let (ig, tg, wc) = grammar.param.split_for_impl();
    let size = |field: &str| {
        let field = Ident::new(field, title.span());
        quote!({ <#own as ::peggen::Pattern>::HELPERTYPE.#field })
    };
    let (groups, vars, calls) = (size("groupsize"), size("groupvars"), size("groupcall"));
    quote! {
        impl #ig ::peggen::Pattern for #title #tg #wc {
            const GROUP: &'static [::peggen::GroupPredictor] = &::peggen::GroupPredictor::pool::<Self, #groups>();
            const CALL: &'static [::peggen::CallPredictor] = &::peggen::CallPredictor::pool::<Self, #calls>();
            const VARIANT: &'static [::peggen::VariantPredictor] = &::peggen::VariantPredictor::pool::<Self, #vars>();
            const HELPERGROUP: &'static [::peggen::GroupAnalysis] = &Self::HELPERTYPE.groups::<#groups>();
        }
        let _ = <#own as ::peggen::Pattern>::GROUP;
    }
}

/// **callinfo** the `CallInfo` of one leading call
/// - `grammar` the checked grammar
/// - `callee` the call
/// - `next` what can come right after it; `callglue` holds unless a skip stands there every way through
/// - `head` whether each leading call of its variant is of the type itself, and they start each way it eats input
/// - `@return` the expression
fn callinfo(grammar: &Grammar, callee: &Callee, next: &Next, head: bool) -> TokenStream {
    let ((ty, names), byte, last) = (callee, next.byte, next.last);
    let (callhead, callglue) = (head && ty.to_string() == own(grammar).to_string(), !next.skip);
    let nextnont = next.call.iter().map(|(ty, names)| {
        quote!((<#ty as ::peggen::PatternInfo>::INFO, &[#(#names),*] as &[&str]))
    });
    quote!(::peggen::CallInfo {
        calltype: <#ty as ::peggen::PatternInfo>::INFO,
        callname: &[#(#names),*],
        callhead: #callhead,
        callglue: #callglue,
        nextnont: &[#(#nextnont),*],
        nextbyte: [#(#byte),*],
        nextnone: #last,
    })
}

/// **advance** continues on a match or returns the failure appropriate to the sequence
/// - `step` a generated matcher call
/// - `mode` how to handle a miss or escalation
/// - `@return` a statement matching one step
fn advance(step: TokenStream, mode: Mode) -> TokenStream {
    let fail = match mode {
        Mode::Plain => quote!(failure => return failure,),
        Mode::After => quote!(_ => return ::peggen::Failable::Esca,),
        Mode::Error => quote!(_ => return ::peggen::Failable::Miss,),
        Mode::Build => return quote!(#step;),
    };
    quote! {
        match #step {
            ::peggen::Failable::Pass => {}
            #fail
        };
    }
}

/// **selection** finds or registers the selector of a call
/// - `names` the selected variants
/// - `sets` the grammar's selections
/// - `@return` the marker type, or `()` for a bare call
fn selection(names: Vec<String>, sets: &mut Tables) -> TokenStream {
    if names.is_empty() {
        return quote!(());
    }
    if let Some((marker, _)) = sets.groups.iter().find(|(_, list)| *list == names) {
        return quote!(#marker);
    }
    let marker = format_ident!("__PeggenSelector{}", sets.groups.len());
    sets.groups.push((marker.clone(), names));
    quote!(#marker)
}

/// **sequence** generates a sequence with space between unglued elements
/// - `grammar` the checked grammar
/// - `elems` the sequence
/// - `mode` the initial mode, changed by `%` only in an ordinary rule
/// - `sets` the grammar's selections
/// - `@return` statements that advance the matcher
fn sequence(grammar: &Grammar, elems: &[Elem], mut mode: Mode, sets: &mut Tables) -> TokenStream {
    let (mut glued, mut steps) = (true, TokenStream::new());
    for elem in elems {
        if let Elem::Point = elem {
            if matches!(mode, Mode::Plain) {
                mode = Mode::After;
            }
            continue;
        }
        if let Elem::Glued = elem {
            glued = true;
            continue;
        }
        if !glued && grammar.setup.space.is_some() {
            steps.extend(advance(quote!(m.space(&PEGGEN_SPACE)), mode));
        }
        steps.extend(advance(express(grammar, elem, mode, sets), mode));
        glued = false;
    }
    steps
}

/// **express** generates one matcher call
/// - `grammar` the checked grammar
/// - `elem` the element
/// - `mode` the enclosing sequence's mode
/// - `sets` the grammar's selections
/// - `@return` the match expression
fn express(grammar: &Grammar, elem: &Elem, mode: Mode, sets: &mut Tables) -> TokenStream {
    if let Some((ty, names)) = callee(grammar, elem) {
        if matches!(mode, Mode::Build) {
            return quote!(m.choose::<#ty>(&[#(#names),*]));
        }
        let selector = selection(names, sets);
        return quote!(m.choose::<#ty, #selector>());
    }
    match elem {
        Elem::Plain(text) => quote!(m.literal(#text)),
        Elem::Regex(text) => {
            let next = sets.tokens.len();
            let (name, _) = sets.tokens.entry(text.value()).or_insert_with(|| {
                let regex = automaton::compile(text).unwrap_or_else(syn::Error::into_compile_error);
                (format_ident!("PEGGEN_REGEX_{}", next), regex)
            });
            quote!(m.regex(&#name))
        }
        Elem::Bound(_, group) | Elem::Group(group) => grouped(grammar, group, mode, sets),
        _ => quote!(::peggen::Failable::Pass),
    }
}

/// **grouped** matches a group at the matcher's current position
/// - `grammar` the checked grammar
/// - `group` the group
/// - `mode` inherited by plain groups, reset for each optional or repeated attempt except in handlers
/// - `sets` the grammar's selections
/// - `@return` the group expression with matcher closures for items and separators
fn grouped(grammar: &Grammar, group: &Group, mode: Mode, sets: &mut Tables) -> TokenStream {
    let mode = match group.apply {
        Apply::Plain | Apply::Close(_) => mode,
        _ if matches!(mode, Mode::Error | Mode::Build) => mode,
        _ => Mode::Plain,
    };
    let inner = sequence(grammar, &group.inner, mode, sets);
    let pass = (!matches!(mode, Mode::Build)).then(|| quote!(::peggen::Failable::Pass));
    let item = quote!(|m| { #inner #pass });
    let fold = match &group.apply {
        Apply::Plain | Apply::Close(_) => return quote!({ #inner #pass }),
        Apply::Maybe(_) => return quote!(m.maybe(#item)),
        Apply::Folds(fold) => fold,
    };
    let sep = match &fold.delim {
        None if grammar.setup.space.is_some() => quote!(|m| m.space(&PEGGEN_SPACE)),
        None => quote!(|_| { #pass }),
        Some(delim) => {
            let skip = grammar.setup.space.as_ref().map(|_| advance(quote!(m.space(&PEGGEN_SPACE)), mode));
            let step = advance(express(grammar, delim, mode, sets), mode);
            let body = quote!(|m| { #skip #step #skip #pass });
            if matches!(mode, Mode::Build) { body } else { quote!(|m| m.skip(#body)) }
        }
    };
    let least = fold.least;
    quote!(m.repeat(#least, #sep, #item))
}

/// **own** the type as its calls write it: each lifetime `'static`, as a static needs
/// - `grammar` the checked grammar
/// - `@return` the type
fn own(grammar: &Grammar) -> TokenStream {
    let (title, statics) = (&grammar.title, grammar.param.lifetimes().map(|_| quote!('static)));
    let statics: Vec<TokenStream> = statics.collect();
    if statics.is_empty() { quote!(#title) } else { quote!(#title<#(#statics),*>) }
}

/// **callee** the type and names of a call, as the static `TypeInfo` writes them
/// - `grammar` the checked grammar; its own type is written as `own` gives it, not as `Self`
/// - `elem` the element
/// - `@return` the callee if `elem` is a call or a field, else none
fn callee(grammar: &Grammar, elem: &Elem) -> Option<Callee> {
    let (ty, names) = match elem {
        Elem::Typed(path, names) if path.is_ident(&grammar.title) => (own(grammar), names.as_slice()),
        Elem::Typed(path, names) => (quote!(#path), names.as_slice()),
        Elem::Field(_, ty) => (quote!(#ty), &[][..]),
        _ => return None,
    };
    Some((erase(ty), names.iter().map(Ident::to_string).collect()))
}

/// **calls** each call in `elems`, anywhere, as `VariantInfo::rulecall` lists them
/// - `grammar` the checked grammar
/// - `elems` a sequence
/// - `out` takes each call it does not hold yet: in the sequence, its groups' items, and their `sep`s
fn calls(grammar: &Grammar, elems: &[Elem], out: &mut Vec<Callee>) {
    for elem in elems {
        if let Some(found) = callee(grammar, elem) {
            if !out.iter().any(|(ty, names)| ty.to_string() == found.0.to_string() && *names == found.1) {
                out.push(found);
            }
            continue;
        }
        let (Elem::Bound(_, group) | Elem::Group(group)) = elem else {
            continue;
        };
        calls(grammar, &group.inner, out);
        if let Apply::Folds(fold) = &group.apply
            && let Some(delim) = &fold.delim
        {
            calls(grammar, core::slice::from_ref(&**delim), out);
        }
    }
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
        if let Elem::Point = elem {
            // [1] escalation including EOF
            next.byte = [u8::MAX; 32];
            next.last = true;
            next.skip = false;
            continue;
        }
        if let Elem::Glued = elem {
            continue;
        }
        // [2] a skip right before
        let before = elems[..place].iter().rev().find(|e| !matches!(e, Elem::Point));
        let gap = !matches!(before, None | Some(Elem::Glued));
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
    /// **join** adds what `other` holds; `skip` holds only where both hold it
    /// - `other` the other
    fn join(&mut self, other: &Next) {
        self.byte.iter_mut().zip(other.byte).for_each(|(into, from)| *into |= from);
        for (ty, names) in &other.call {
            if !self.call.iter().any(|(mine, held)| mine.to_string() == ty.to_string() && held == names) {
                self.call.push((ty.clone(), names.clone()));
            }
        }
        self.last |= other.last;
        self.skip &= other.skip;
    }

    /// **skipped** what can come where a skip stands right before what `self` holds
    /// - `skip` the skip; unless it can eat nothing, only its bytes can come there; then `self.skip` holds
    fn skipped(&mut self, skip: &Skip) {
        let &(byte, none) = skip;
        if !none {
            *self = Next::default();
        }
        self.byte.iter_mut().zip(byte).for_each(|(into, from)| *into |= from);
        self.skip = true;
    }
}
