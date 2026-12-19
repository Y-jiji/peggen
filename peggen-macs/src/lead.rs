use crate::automaton;
use crate::syntax::{Apply, Elem, Grammar, Group, Seq};
use proc_macro2::{Ident, Literal, TokenStream, TokenTree};
use quote::quote;

/// Numbers in item order, into each group's `order`, the leading `?`, `*` and `+` groups of the unit that `seq`
/// continues: through plain and `?` groups, past `&` and `!` groups, which number nothing inside; each `*` or `+`
/// item is a unit of its own, its count in `Fold::leads`.
/// `lead`: every item before `seq` in its unit can match nothing; `next` counts the unit's numbers. Returns whether
/// every item through `seq` can match nothing.
pub fn order(seq: &mut Seq, lead: bool, next: &mut usize) -> bool {
    let mut lead = lead;
    for elem in seq.front.iter_mut().chain(seq.after.iter_mut().flatten()) {
        let group = match elem {
            Elem::Glued => continue,
            Elem::Plain(_) | Elem::Regex(..) | Elem::Typed(..) | Elem::Field(..) => {
                lead = false;
                continue;
            }
            Elem::Bound(_, group) | Elem::Group(group) => group,
        };
        match &mut group.apply {
            Apply::Plain | Apply::Close(_) | Apply::Given(_) => lead = order(&mut group.inner, lead, next),
            Apply::Maybe(_) => {
                if lead {
                    group.order = Some(*next);
                    *next += 1;
                }
                order(&mut group.inner, lead, next);
            }
            Apply::Ahead | Apply::Avoid | Apply::Lacks(_) | Apply::Zeros(_) => {
                order(&mut group.inner, false, next);
            }
            Apply::Folds(fold) => {
                if lead {
                    group.order = Some(*next);
                    *next += 1;
                }
                let mut own = 0;
                order(&mut group.inner, true, &mut own);
                fold.leads = own;
                lead &= fold.least == 0;
            }
        }
    }
    lead
}

/// The calls of a variant's `MatchVariant::RULE`, as `(<Type as MatchType>::TYPENODE, &[names…])` expressions,
/// lifetimes turned `'static`: those `seq` makes before it eats input, then its other calls naming a group, in item
/// order; how many come before eating input; and whether the first is `seq`'s first item outside `?`, `*`, `+`, `&`
/// and `!`.
/// Sets each `Typed` call's place in that list.
pub fn calls(seq: &Seq) -> (Vec<TokenStream>, usize, bool) {
    let (mut list, mut head) = (Vec::new(), None);
    walk(seq, &mut list, &mut head);
    let ahead = list.len();
    let mut more = Vec::new();
    for elem in seq.front.iter().chain(seq.after.iter().flatten()) {
        named(elem, &mut more);
    }
    for elem in more {
        if !list.iter().any(|seen| std::ptr::eq(*seen, elem)) {
            list.push(elem);
        }
    }
    let calls = list.iter().enumerate().map(|(place, elem)| match elem {
        Elem::Typed(path, names, slot) => {
            slot.set(place);
            let (typed, names) = (statical(quote!(#path)), names.iter().map(|name| name.to_string()));
            quote!((<#typed as ::peggen::MatchType>::TYPENODE, &[#(#names),*]))
        }
        Elem::Field(_, ty) => {
            let typed = statical(quote!(#ty));
            quote!((<#typed as ::peggen::MatchType>::TYPENODE, &[]))
        }
        _ => unreachable!("peggen: `walk` and `named` list calls only"),
    });
    (calls.collect(), ahead, head == Some(true))
}

/// `calls` over `seq` before it eats input, those inside `&` and `!` included, appending each call to `out`; `head`
/// is set by the first item that decides it, false for `?`, `*`, `+`, `&` and `!`. Returns whether every item of
/// `seq` can match nothing.
fn walk<'a>(seq: &'a Seq, out: &mut Vec<&'a Elem>, head: &mut Option<bool>) -> bool {
    for elem in seq.front.iter().chain(seq.after.iter().flatten()) {
        match elem {
            Elem::Glued => continue,
            Elem::Plain(_) | Elem::Regex(..) => {
                head.get_or_insert(false);
                return false;
            }
            Elem::Typed(..) | Elem::Field(..) => {}
            Elem::Bound(_, group) | Elem::Group(group) => {
                let empty = match &group.apply {
                    Apply::Plain | Apply::Close(_) | Apply::Given(_) => walk(&group.inner, out, head),
                    Apply::Maybe(_) | Apply::Ahead | Apply::Avoid | Apply::Lacks(_) | Apply::Zeros(_) => {
                        head.get_or_insert(false);
                        walk(&group.inner, out, head);
                        true
                    }
                    Apply::Folds(fold) => {
                        head.get_or_insert(false);
                        walk(&group.inner, out, head);
                        fold.least == 0
                    }
                };
                if !empty {
                    return false;
                }
                continue;
            }
        };
        head.get_or_insert(true);
        out.push(elem);
        return false;
    }
    true
}

/// Appends to `out` each `Typed` call naming a group in `elem`, in item order, a repetition's separator after its
/// item.
fn named<'a>(elem: &'a Elem, out: &mut Vec<&'a Elem>) {
    match elem {
        Elem::Typed(_, names, _) if !names.is_empty() => out.push(elem),
        Elem::Bound(_, group) | Elem::Group(group) => {
            for inner in group.inner.front.iter().chain(group.inner.after.iter().flatten()) {
                named(inner, out);
            }
            if let Apply::Folds(fold) = &group.apply {
                if let Some(delim) = fold.delim.as_deref() {
                    named(delim, out);
                }
            }
        }
        _ => {}
    }
}

/// The FIRST set of `seq`'s leading items other than calls, whose bytes `analyzefirstterm` adds: the words of
/// `MatchVariant::RULE`'s; every byte if `fails` (a `#[parse]` rule) and a leading item follows `%`.
pub fn first(grammar: &Grammar, seq: &Seq, fails: bool) -> [u64; 4] {
    let space = grammar.setup.space.as_ref().map_or([0; 4], automaton::first);
    let mut out = [0; 4];
    if bytes(grammar, seq, fails, space, &mut out) {
        out = [u64::MAX; 4];
    }
    out
}

/// `first` over `seq`, adding to `out` each leading literal's first byte, regex's `automaton::first`, and `space`
/// before an item that a skip precedes, items inside `&` and `!` included. Returns whether every item of `seq` can
/// match nothing.
fn bytes(grammar: &Grammar, seq: &Seq, fails: bool, space: [u64; 4], out: &mut [u64; 4]) -> bool {
    let mut glued = true;
    let items = seq.front.iter().map(|elem| (elem, false)).chain(seq.after.iter().flatten().map(|elem| (elem, true)));
    for (elem, after) in items {
        if let Elem::Glued = elem {
            glued = true;
            continue;
        }
        if after && fails {
            *out = [u64::MAX; 4];
            return false;
        }
        if !glued {
            (0..4).for_each(|word| out[word] |= space[word]);
        }
        glued = false;
        let group = match elem {
            Elem::Glued => continue,
            Elem::Typed(..) | Elem::Field(..) => return false,
            Elem::Plain(text) => {
                let byte = text.value().as_bytes().first().copied().unwrap_or(0);
                out[usize::from(byte / 64)] |= 1 << (byte % 64);
                return false;
            }
            Elem::Regex(text, _) => {
                let found = automaton::first(text);
                (0..4).for_each(|word| out[word] |= found[word]);
                return false;
            }
            Elem::Bound(_, group) | Elem::Group(group) => group,
        };
        let empty = bytes(grammar, &group.inner, fails, space, out);
        let empty = match &group.apply {
            Apply::Plain | Apply::Close(_) | Apply::Given(_) => empty,
            Apply::Maybe(_) | Apply::Ahead | Apply::Avoid | Apply::Lacks(_) | Apply::Zeros(_) => true,
            Apply::Folds(fold) => fold.least == 0,
        };
        if !empty {
            return false;
        }
    }
    true
}

/// `MatchVariant::RULE`'s `rest`: none unless `seq` starts with a call outside `?`, `*`, `+`, `&` and `!`, and, if
/// `fails`, before `%`; else the FIRST set of the items after it, past the skips after it, and whether `_` follows
/// it. Every byte unless those items start with a literal or a regex, after optional items, and can neither be empty
/// nor fail.
pub fn rest(grammar: &Grammar, seq: &Seq, fails: bool) -> Option<([u64; 4], bool)> {
    let space = grammar.setup.space.as_ref().map_or([0; 4], automaton::first);
    let mut levels = Vec::new();
    if descend(seq, false, &mut levels)? && fails {
        return None;
    }
    Some(follows(grammar, &levels, fails, space))
}

/// `rest` over `levels` from `descend`.
fn follows(grammar: &Grammar, levels: &[Vec<(&Elem, bool)>], fails: bool, space: [u64; 4]) -> ([u64; 4], bool) {
    let (mut out, mut glue, mut first) = ([0; 4], false, true);
    for level in levels.iter().rev() {
        let mut glued = false;
        for &(elem, after) in level {
            if let Elem::Glued = elem {
                glued = true;
                continue;
            }
            if first {
                (glue, first) = (glued, false);
            } else if !glued {
                (0..4).for_each(|word| out[word] |= space[word]);
            }
            glued = false;
            if after && fails {
                return ([u64::MAX; 4], glue);
            }
            match follow(grammar, elem, fails, space, &mut out) {
                None => return ([u64::MAX; 4], glue),
                Some(false) => return (out, glue),
                Some(true) => {}
            }
        }
    }
    ([u64::MAX; 4], glue)
}

/// Pushes, per level from `seq` down to its first item, the items after the one that holds it, each with whether it
/// comes after `%` (`after` for `seq`'s front). If that first item is a call outside `?`, `*`, `+`, `&` and `!`,
/// whether it comes after `%`; else none.
fn descend<'a>(seq: &'a Seq, after: bool, levels: &mut Vec<Vec<(&'a Elem, bool)>>) -> Option<bool> {
    let front = seq.front.iter().map(|elem| (elem, after));
    let items: Vec<(&Elem, bool)> = front.chain(seq.after.iter().flatten().map(|elem| (elem, true))).collect();
    let at = items.iter().position(|(elem, _)| !matches!(elem, Elem::Glued))?;
    levels.push(items[at + 1..].to_vec());
    match items[at].0 {
        Elem::Typed(..) | Elem::Field(..) => Some(items[at].1),
        Elem::Bound(_, group) | Elem::Group(group)
            if matches!(group.apply, Apply::Plain | Apply::Close(_) | Apply::Given(_)) =>
        {
            descend(&group.inner, items[at].1, levels)
        }
        _ => None,
    }
}

/// Adds to `out` the bytes `elem` can start with, `space` before each inner item a skip precedes; whether it can
/// match nothing, as `?`, `&` and `!` can, or none if a call comes first. Every byte if `fails` and an inner item
/// follows `%`.
fn follow(grammar: &Grammar, elem: &Elem, fails: bool, space: [u64; 4], out: &mut [u64; 4]) -> Option<bool> {
    let group = match elem {
        Elem::Glued => return Some(true),
        Elem::Typed(..) | Elem::Field(..) => return None,
        Elem::Plain(text) => {
            let Some(&byte) = text.value().as_bytes().first() else {
                return Some(true);
            };
            out[usize::from(byte / 64)] |= 1 << (byte % 64);
            return Some(false);
        }
        Elem::Regex(text, _) => {
            let found = automaton::first(text);
            (0..4).for_each(|word| out[word] |= found[word]);
            return Some(false);
        }
        Elem::Bound(_, group) | Elem::Group(group) => group,
    };
    let (mut empty, mut glued) = (true, true);
    let inner = &group.inner;
    let items = inner.front.iter().map(|elem| (elem, false)).chain(inner.after.iter().flatten().map(|e| (e, true)));
    for (elem, after) in items {
        if let Elem::Glued = elem {
            glued = true;
            continue;
        }
        if !glued {
            (0..4).for_each(|word| out[word] |= space[word]);
        }
        glued = false;
        if after && fails {
            *out = [u64::MAX; 4];
            return Some(false);
        }
        match follow(grammar, elem, fails, space, out) {
            None => return None,
            Some(false) => {
                empty = false;
                break;
            }
            Some(true) => {}
        }
    }
    Some(match &group.apply {
        Apply::Plain | Apply::Close(_) | Apply::Given(_) => empty,
        Apply::Maybe(_) | Apply::Ahead | Apply::Avoid | Apply::Lacks(_) | Apply::Zeros(_) => true,
        Apply::Folds(fold) => fold.least == 0 || empty,
    })
}

/// `tokens` with every lifetime, nested ones too, turned `'static`, so a type is valid in a `static`.
pub fn statical(tokens: TokenStream) -> TokenStream {
    let mut tick = false;
    let mut out = TokenStream::new();
    for token in tokens {
        let token = match token {
            TokenTree::Ident(ident) if tick => TokenTree::Ident(Ident::new("static", ident.span())),
            TokenTree::Group(group) => {
                let mut inner = proc_macro2::Group::new(group.delimiter(), statical(group.stream()));
                inner.set_span(group.span());
                TokenTree::Group(inner)
            }
            other => other,
        };
        tick = matches!(&token, TokenTree::Punct(punct) if punct.as_char() == '\'');
        out.extend([token]);
    }
    out
}

/// `const { false || <Type as MatchGroup<set>>::LATEOPEN || … }` over the calls `group`'s item makes before eating
/// input, `set` being `0`, or `PEGGEN_CALLS[n]` for a call naming a group: whether a leading `group` puts `Open` after
/// its first item. Caller obligation: `PEGGEN_CALLS` is the case's `MatchVariant::CALLGROUPS`, in scope.
pub fn late(group: &Group) -> TokenStream {
    let (mut list, mut head) = (Vec::new(), None);
    walk(&group.inner, &mut list, &mut head);
    let opens = list.into_iter().map(|elem| {
        let (typed, set) = match elem {
            Elem::Typed(path, names, _) if names.is_empty() => (statical(quote!(#path)), quote!(0)),
            Elem::Typed(path, _, slot) => {
                assert!(slot.get() != usize::MAX, "peggen: `lead::calls` numbers a call before `late` reads it");
                let slot = Literal::usize_unsuffixed(slot.get());
                (statical(quote!(#path)), quote!({ PEGGEN_CALLS[#slot] }))
            }
            Elem::Field(_, ty) => (statical(quote!(#ty)), quote!(0)),
            _ => unreachable!("peggen: `walk` lists calls only"),
        };
        quote!(<#typed as ::peggen::MatchGroup<#set>>::LATEOPEN)
    });
    quote!(const { false #(|| #opens)* })
}
