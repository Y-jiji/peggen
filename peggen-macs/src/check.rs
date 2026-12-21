use crate::syntax::{Apply, Case, Elem, Grammar, Group};
use syn::{Ident, LitStr};

/// **check** turns field names into `Elem::Field` and rejects, with a spanned error, what peggen cannot run
/// - `grammar` the grammar; rejected for type or const parameters, a bad `space`, no variant, or over 128 variants
/// - `@return` nothing, or the first error, which `resolve` and `rule` give per rule
pub fn check(grammar: &mut Grammar) -> syn::Result<()> {
    if let Some(param) = grammar.param.type_params().next() {
        return Err(syn::Error::new(param.ident.span(), "a peggen type takes lifetime parameters only"));
    }
    if let Some(param) = grammar.param.const_params().next() {
        return Err(syn::Error::new(param.ident.span(), "a peggen type takes lifetime parameters only"));
    }
    if let Some(space) = &grammar.setup.space {
        crate::automaton::compile(space)?;
    }
    if grammar.cases.is_empty() || grammar.cases.len() > 128 {
        return Err(syn::Error::new(grammar.title.span(), "a peggen enum takes 1 to 128 variants"));
    }
    for case in 0..grammar.cases.len() {
        let mut items = std::mem::take(&mut grammar.cases[case].parse.items);
        let done = resolve(grammar, case, &mut items, true);
        grammar.cases[case].parse.items = items;
        done?;
        rule(&grammar.cases[case])?;
    }
    Ok(())
}

/// **resolve** checks one sequence of a rule and turns its field names into `Elem::Field`
/// - `grammar` the grammar
/// - `case` the rule's case, by place
/// - `elems` the sequence; rejected for an empty literal or item, a bad regex, an unknown `@{…}` name, or `var = (…)&`
/// - `top` whether it is the rule's own sequence; inside a group or a fold's `sep`, `var = (…)` is rejected
/// - `@return` nothing, or the first error
fn resolve(grammar: &Grammar, case: usize, elems: &mut [Elem], top: bool) -> syn::Result<()> {
    for elem in elems.iter_mut() {
        if let Elem::Bound(name, Group { apply: Apply::Looks(_), .. }) = &*elem {
            return Err(syn::Error::new(name.span(), "`var = (…)&` or `(…)!` binds nothing: a predicate has no value"));
        }
        if let (false, Elem::Bound(name, _)) = (top, &*elem) {
            return Err(syn::Error::new(name.span(), "`var = (…)` belongs at the top of a rule, not inside a group"));
        }
        if let Some(field) = field(&grammar.cases[case], elem)? {
            *elem = field;
            continue;
        }
        match elem {
            Elem::Plain(text) if text.value().is_empty() => {
                return Err(syn::Error::new(text.span(), "a peggen literal must eat input; this one is empty"));
            }
            Elem::Regex(text) => regex(text)?,
            Elem::Typed(path, names) if path.is_ident(&grammar.title) => {
                if let Some(name) = names.iter().find(|name| grammar.cases.iter().all(|entry| entry.title != **name)) {
                    let text = format!("`{name}` is not a variant of `{}`", grammar.title);
                    return Err(syn::Error::new(name.span(), text));
                }
            }
            Elem::Bound(_, group) | Elem::Group(group) => {
                resolve(grammar, case, &mut group.inner, false)?;
                if matches!(group.apply, Apply::Maybe(_) | Apply::Folds(_)) && empty(&group.inner) {
                    let text = "the item of a `?`, `*` or `+` must eat input; this one can match nothing";
                    return Err(syn::Error::new(grammar.cases[case].title.span(), text));
                }
                if let Apply::Folds(fold) = &mut group.apply
                    && let Some(delim) = &mut fold.delim
                {
                    resolve(grammar, case, std::slice::from_mut(delim.as_mut()), false)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// **field** the field a bare name stands for
/// - `case` the rule's case
/// - `elem` the element; rejected if it names a field and takes `@{…}`
/// - `@return` `Elem::Field` if `elem` is a bare name of a field of `case`, else none
fn field(case: &Case, elem: &Elem) -> syn::Result<Option<Elem>> {
    let Elem::Typed(path, names) = elem else {
        return Ok(None);
    };
    let Some(name) = path.get_ident() else {
        return Ok(None);
    };
    let Some(place) = case.fields().iter().position(|field| field == name) else {
        return Ok(None);
    };
    if !names.is_empty() {
        return Err(syn::Error::new(name.span(), "a field takes no `@{…}`"));
    }
    let ty = case.shape.iter().nth(place).map(|field| field.ty.clone());
    Ok(ty.map(|ty| Elem::Field(name.clone(), ty)))
}

/// **regex** rejects a regex that does not compile or can match nothing
/// - `text` the regex
/// - `@return` nothing, or the error
fn regex(text: &LitStr) -> syn::Result<()> {
    crate::automaton::compile(text)?;
    let hir = regex_syntax::parse(&text.value()).map_err(|error| syn::Error::new(text.span(), error))?;
    if hir.properties().minimum_len() == Some(0) {
        return Err(syn::Error::new(text.span(), "a peggen regex must eat input; this one can match nothing"));
    }
    Ok(())
}

/// **rule** rejects a rule that can match nothing, starts or ends with `_`, or whose bindings do not fit its fields
/// - `case` the case and its resolved rule; with an end-of-rule closure it binds no `var`, else each field once
/// - `@return` nothing, or the first error
fn rule(case: &Case) -> syn::Result<()> {
    let body = &case.parse;
    if matches!(body.items.first(), Some(Elem::Glued)) || matches!(body.items.last(), Some(Elem::Glued)) {
        return Err(syn::Error::new(case.title.span(), "`_` at a rule's start or end: a call's edges follow `trim`"));
    }
    if empty(&body.items) {
        return Err(syn::Error::new(case.title.span(), "a peggen rule must eat input; this one can match nothing"));
    }
    let bound: Vec<&Ident> = body.items.iter()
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
    let fields = case.fields();
    if let Some(name) = bound.iter().find(|name| !fields.contains(name)) {
        return Err(syn::Error::new(name.span(), format!("`{name}` is not a field of `{}`", case.title)));
    }
    for field in &fields {
        let hits: Vec<&&Ident> = bound.iter().filter(|name| ***name == *field).collect();
        match hits.as_slice() {
            [] => return Err(syn::Error::new(case.title.span(), format!("field `{field}` is never bound"))),
            [_] => {}
            [_, again, ..] => return Err(syn::Error::new(again.span(), format!("field `{field}` is bound twice"))),
        }
    }
    Ok(())
}

/// **empty** whether a sequence can match nothing
/// - `elems` the sequence
/// - `@return` true if no element eats input: only `_`, `?`, `*`, `&`, `!`, a lacked `?` or `*`, and such groups
fn empty(elems: &[Elem]) -> bool {
    elems.iter().all(|elem| match elem {
        Elem::Plain(_) | Elem::Regex(_) | Elem::Typed(..) | Elem::Field(..) => false,
        Elem::Bound(_, group) | Elem::Group(group) => match &group.apply {
            Apply::Maybe(_) | Apply::Looks(_) | Apply::Lacks(_) | Apply::Zeros(_) => true,
            Apply::Folds(fold) if fold.least == 0 => true,
            _ => empty(&group.inner),
        },
        Elem::Glued => true,
    })
}
