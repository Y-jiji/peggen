use crate::syntax::{Apply, Attr, Elem, Grammar, Seq};
use quote::format_ident;
use syn::Ident;

/// Rejects with a spanned error a type or const parameter, or a `space` regex that `automaton::compile` rejects;
/// runs `resolve`, then `verify`, on each case; splits each case into its `elaborate::pieces`, each a case of its
/// own, rejecting more than 128 in all; then runs `lead::order` and `lead::calls` on each piece.
pub fn check(grammar: &mut Grammar) -> syn::Result<()> {
    if let Some(param) = grammar.param.type_params().next() {
        return Err(syn::Error::new(param.ident.span(), "a peggen enum takes lifetime parameters only"));
    }
    if let Some(param) = grammar.param.const_params().next() {
        return Err(syn::Error::new(param.ident.span(), "a peggen enum takes lifetime parameters only"));
    }
    if let Some(space) = &grammar.setup.space {
        crate::automaton::compile(space)?;
    }
    let mut count = 0;
    for case in 0..grammar.cases.len() {
        let (Attr::Parse(body) | Attr::Error(_, body)) = &mut grammar.cases[case].attrs;
        let mut items = std::mem::replace(&mut body.items, Seq { front: Vec::new(), after: None });
        let done = resolve(grammar, case, &mut items, true, &mut count);
        let (Attr::Parse(body) | Attr::Error(_, body)) = &mut grammar.cases[case].attrs;
        body.items = items;
        done?;
        verify(grammar, case)?;
    }
    for case in std::mem::take(&mut grammar.cases) {
        let (Attr::Parse(body) | Attr::Error(_, body)) = &case.attrs;
        for items in crate::elaborate::pieces(&body.items) {
            let mut piece = case.clone();
            let (Attr::Parse(body) | Attr::Error(_, body)) = &mut piece.attrs;
            body.items = items;
            grammar.cases.push(piece);
        }
    }
    if grammar.cases.len() > 128 {
        let text = "a peggen enum takes at most 128 variants, counting each piece of a split variant";
        return Err(syn::Error::new(grammar.title.span(), text));
    }
    for case in &mut grammar.cases {
        let (Attr::Parse(body) | Attr::Error(_, body)) = &mut case.attrs;
        let mut next = 0;
        crate::lead::order(&mut body.items, true, &mut next);
        body.leads = next;
        crate::lead::calls(&body.items);
    }
    Ok(())
}

/// Rejects case `case` with a spanned error: a field bound twice or never, or not a field; `var =` next to an
/// end-of-rule closure; `_` at the rule's start or end, where `trim` decides; a rule that can match the empty
/// string, unless `nullable`.
fn verify(grammar: &Grammar, case: usize) -> syn::Result<()> {
    let entry = &grammar.cases[case];
    let (Attr::Parse(body) | Attr::Error(_, body)) = &entry.attrs;
    let mut elems = body.items.front.iter().chain(body.items.after.iter().flatten());
    if matches!(elems.next(), Some(Elem::Glued)) || matches!(elems.last(), Some(Elem::Glued)) {
        return Err(syn::Error::new(entry.title.span(), "`_` at a rule's edge: use `#[peggen(trim = …)]`"));
    }
    if !grammar.setup.empty && empty(&body.items) {
        return Err(syn::Error::new(entry.title.span(), "a peggen rule must eat input; this one can match nothing"));
    }
    let bound: Vec<&Ident> = body.items.front.iter().chain(body.items.after.iter().flatten())
        .filter_map(|elem| match elem {
            Elem::Field(name, _) | Elem::Bound(name, _) => Some(name),
            _ => None,
        })
        .collect();
    if body.close.is_some() {
        if let Some(name) = bound.first() {
            return Err(syn::Error::new(name.span(), "a rule with an end-of-rule closure takes no `var` bindings"));
        }
        return Ok(());
    }
    let fields: Vec<Ident> = entry.shape.iter().enumerate()
        .map(|(place, field)| field.ident.clone().unwrap_or_else(|| format_ident!("_{}", place)))
        .collect();
    for name in &bound {
        if !fields.contains(*name) {
            return Err(syn::Error::new(name.span(), format!("`{name}` is not a field of `{}`", entry.title)));
        }
    }
    for field in &fields {
        let hits: Vec<&&Ident> = bound.iter().filter(|name| ***name == *field).collect();
        match hits.as_slice() {
            [] => return Err(syn::Error::new(entry.title.span(), format!("field `{field}` is never bound"))),
            [_] => {}
            [_, again, ..] => return Err(syn::Error::new(again.span(), format!("field `{field}` is bound twice"))),
        }
    }
    Ok(())
}

/// Resolves one sequence of case `case`: a bare name that names a field becomes `Elem::Field` with its type,
/// literals must not be empty, regexes get their numbers and must pass `automaton::compile` and not match the empty
/// string, `@{…}` names of this enum must be `#[parse]`
/// variants, or also `#[error]` variants when `case` is an `#[error]` variant. `top` is false inside groups, where
/// `var = (…)` is rejected.
fn resolve(grammar: &Grammar, case: usize, seq: &mut Seq, top: bool, count: &mut usize) -> syn::Result<()> {
    for elem in seq.front.iter_mut().chain(seq.after.iter_mut().flatten()) {
        if let (false, Elem::Bound(name, _)) = (top, &*elem) {
            return Err(syn::Error::new(name.span(), "`var = (…)` belongs at the top of a rule, not inside a group"));
        }
        let field = match &*elem {
            Elem::Typed(path, names, _) => path.get_ident().and_then(|name| {
                grammar.cases[case].shape.iter().enumerate()
                    .find(|(place, field)| field.ident.as_ref().map_or(*name == format!("_{place}"), |id| id == name))
                    .map(|(_, field)| (name.clone(), field.ty.clone(), names.is_empty()))
            }),
            _ => None,
        };
        if let Some((name, ty, plain)) = field {
            if !plain {
                return Err(syn::Error::new(name.span(), "a field takes no `@{…}`"));
            }
            *elem = Elem::Field(name, ty);
            continue;
        }
        match elem {
            Elem::Plain(text) if text.value().is_empty() => {
                return Err(syn::Error::new(text.span(), "a peggen literal must eat input; this one is empty"));
            }
            Elem::Regex(text, number) => {
                crate::automaton::compile(text)?;
                let hir = regex_syntax::parse(&text.value()).map_err(|error| syn::Error::new(text.span(), error))?;
                if hir.properties().minimum_len() == Some(0) {
                    return Err(syn::Error::new(text.span(), "a peggen regex must eat input; this one can match nothing"));
                }
                *number = *count;
                *count += 1;
            }
            Elem::Typed(path, names, _) if path.is_ident(&grammar.title) => {
                let error = matches!(grammar.cases[case].attrs, Attr::Error(..));
                for name in names.iter() {
                    let known = grammar.cases.iter().any(|entry| {
                        entry.title == *name
                            && match entry.attrs {
                                Attr::Parse(_) => true,
                                Attr::Error(..) => error,
                            }
                    });
                    if !known {
                        let kinds = if error { "`#[parse]` or `#[error]`" } else { "`#[parse]`" };
                        let text = format!("`{name}` is not a {kinds} variant of `{}`", grammar.title);
                        return Err(syn::Error::new(name.span(), text));
                    }
                }
            }
            Elem::Bound(_, group) | Elem::Group(group) => {
                resolve(grammar, case, &mut group.inner, false, count)?;
                if let Apply::Folds(fold) = &mut group.apply {
                    if let Some(delim) = fold.delim.take() {
                        let mut single = Seq { front: vec![*delim], after: None };
                        resolve(grammar, case, &mut single, false, count)?;
                        fold.delim = single.front.pop().map(Box::new);
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}
/// Whether `seq` can match the empty string: `_`, `?`, `*`, `&` and `!` can; a literal, a regex, a call and `+`
/// cannot.
pub(crate) fn empty(seq: &Seq) -> bool {
    seq.front.iter().chain(seq.after.iter().flatten()).all(|elem| match elem {
        Elem::Glued => true,
        Elem::Plain(_) | Elem::Regex(..) | Elem::Typed(..) | Elem::Field(..) => false,
        Elem::Bound(_, group) | Elem::Group(group) => match &group.apply {
            Apply::Plain | Apply::Close(_) | Apply::Given(_) => empty(&group.inner),
            Apply::Maybe(_) | Apply::Ahead | Apply::Avoid | Apply::Lacks(_) | Apply::Zeros(_) => true,
            Apply::Folds(fold) => fold.least == 0,
        },
    })
}
