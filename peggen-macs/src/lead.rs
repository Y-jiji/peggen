use crate::automaton;
use crate::syntax::{Apply, Elem, Grammar, Group, Seq};
use proc_macro2::{Ident, TokenStream, TokenTree};
use quote::quote;

/// Numbers in item order, into each group's `order`, the leading `?`, `*` and `+` groups of the unit that `seq`
/// continues: through plain and `?` groups; each `*` or `+` item is a unit of its own, its count in `Fold::leads`.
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
            Apply::Plain | Apply::Close(_) => lead = order(&mut group.inner, lead, next),
            Apply::Maybe(_) => {
                if lead {
                    group.order = Some(*next);
                    *next += 1;
                }
                order(&mut group.inner, lead, next);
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

/// The calls `seq` makes before it eats input, as `(&'static ::peggen::Node, group)` expressions valid in a
/// `static`: `&PEGGEN_NODE` for the own type, `<Type as Match>::NODE.get()` for another, lifetimes turned `'static`;
/// and whether the first one is `seq`'s first item outside `?`, `*` and `+`.
pub fn calls(grammar: &Grammar, seq: &Seq) -> (Vec<TokenStream>, bool) {
    let (mut out, mut head) = (Vec::new(), None);
    walk(grammar, seq, &mut out, &mut head);
    (out, head == Some(true))
}

/// `calls` over `seq`, appending to `out`; `head` is set by the first item that decides it. Returns whether every
/// item of `seq` can match nothing.
fn walk(grammar: &Grammar, seq: &Seq, out: &mut Vec<TokenStream>, head: &mut Option<bool>) -> bool {
    for elem in seq.front.iter().chain(seq.after.iter().flatten()) {
        let call = match elem {
            Elem::Glued => continue,
            Elem::Plain(_) | Elem::Regex(..) => {
                head.get_or_insert(false);
                return false;
            }
            Elem::Typed(path, names) => {
                let typed = statical(quote!(#path));
                let names = names.iter().map(|name| name.to_string());
                let set = if names.len() == 0 { quote!(0) } else { quote!(::peggen::mask::<#typed>(&[#(#names),*])) };
                match path.is_ident(&grammar.title) {
                    true => quote!((&PEGGEN_NODE, #set)),
                    false => quote!((<#typed as ::peggen::Match>::NODE.get(), #set)),
                }
            }
            Elem::Field(_, ty) => {
                let typed = statical(quote!(#ty));
                quote!((<#typed as ::peggen::Match>::NODE.get(), 0))
            }
            Elem::Bound(_, group) | Elem::Group(group) => {
                let empty = match &group.apply {
                    Apply::Plain | Apply::Close(_) => walk(grammar, &group.inner, out, head),
                    Apply::Maybe(_) => {
                        head.get_or_insert(false);
                        walk(grammar, &group.inner, out, head);
                        true
                    }
                    Apply::Folds(fold) => {
                        head.get_or_insert(false);
                        walk(grammar, &group.inner, out, head);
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
        out.push(call);
        return false;
    }
    true
}

/// The FIRST set of `seq`'s leading items other than calls, whose bytes `analyzefirstterm` adds: the words of
/// `Rule::new`'s `lead`; every byte if `fails` (a `#[parse]` rule) and a leading item follows `%`.
pub fn first(grammar: &Grammar, seq: &Seq, fails: bool) -> [u64; 4] {
    let space = grammar.setup.space.as_ref().map_or([0; 4], automaton::first);
    let mut out = [0; 4];
    if bytes(grammar, seq, fails, space, &mut out) {
        out = [u64::MAX; 4];
    }
    out
}

/// `first` over `seq`, adding to `out` each leading literal's first byte, regex's `automaton::first`, and `space`
/// before an item that a skip precedes. Returns whether every item of `seq` can match nothing.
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
            Apply::Plain | Apply::Close(_) => empty,
            Apply::Maybe(_) => true,
            Apply::Folds(fold) => fold.least == 0,
        };
        if !empty {
            return false;
        }
    }
    true
}

/// `Rule::new`'s `rest`: none unless `seq` starts with a call outside `?`, `*` and `+`, and, if `fails`, before
/// `%`; else the FIRST set of the items after it, past the skips after it, and whether `_` follows it. Every byte
/// unless those items start with a literal or a regex, after optional items, and can neither be empty nor fail.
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
/// comes after `%` (`after` for `seq`'s front). If that first item is a call outside `?`, `*` and `+`, whether it
/// comes after `%`; else none.
fn descend<'a>(seq: &'a Seq, after: bool, levels: &mut Vec<Vec<(&'a Elem, bool)>>) -> Option<bool> {
    let front = seq.front.iter().map(|elem| (elem, after));
    let items: Vec<(&Elem, bool)> = front.chain(seq.after.iter().flatten().map(|elem| (elem, true))).collect();
    let at = items.iter().position(|(elem, _)| !matches!(elem, Elem::Glued))?;
    levels.push(items[at + 1..].to_vec());
    match items[at].0 {
        Elem::Typed(..) | Elem::Field(..) => Some(items[at].1),
        Elem::Bound(_, group) | Elem::Group(group) if matches!(group.apply, Apply::Plain | Apply::Close(_)) => {
            descend(&group.inner, items[at].1, levels)
        }
        _ => None,
    }
}

/// Adds to `out` the bytes `elem` can start with, `space` before each inner item a skip precedes; whether it can
/// match nothing, or none if a call comes first. Every byte if `fails` and an inner item follows `%`.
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
        Apply::Plain | Apply::Close(_) => empty,
        Apply::Maybe(_) => true,
        Apply::Folds(fold) => fold.least == 0 || empty,
    })
}

/// `tokens` with every lifetime, nested ones too, turned `'static`, so a type is valid in a `static`.
fn statical(tokens: TokenStream) -> TokenStream {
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

/// `const { ::peggen::analyzelateopen(&[…]) }` over the calls of `group`'s item: whether a leading `group` puts
/// `Open` after its first item.
pub fn late(grammar: &Grammar, group: &Group) -> TokenStream {
    let (calls, _) = calls(grammar, &group.inner);
    quote!(const { ::peggen::analyzelateopen(&[#(#calls),*]) })
}
