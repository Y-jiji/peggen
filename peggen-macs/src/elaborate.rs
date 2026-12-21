use crate::syntax::{Apply, Elem, Fold, Grammar};

/// **ElaboratedVariant** a variant's rule, split at leading `?`, `*` and `+` (docs/ARCH_ELABORATE.md)
/// - `owner` its variant's place in declaration order
/// - `items` its sequence, which starts, past its guards, with a call or a terminal
pub struct ElaboratedVariant {
    pub owner: usize,
    pub items: Vec<Elem>,
}

/// **variants** every variant's elaborated variants, each variant's in a row, in declaration order
/// - `grammar` the checked grammar
/// - `@return` the elaborated variants; an error at the type's name if there are more than 128
pub fn variants(grammar: &Grammar) -> syn::Result<Vec<ElaboratedVariant>> {
    let mut all = Vec::new();
    for (owner, case) in grammar.cases.iter().enumerate() {
        all.extend(split(&case.parse.items).into_iter().map(|(items, _)| ElaboratedVariant { owner, items }));
    }
    if all.len() > 128 {
        return Err(syn::Error::new(grammar.title.span(), "a peggen type takes at most 128 elaborated variants"));
    }
    Ok(all)
}

/// **split** the elaborations of a sequence
/// - `elems` the sequence
/// - `@return` each elaboration, in order, with whether it matches nothing
fn split(elems: &[Elem]) -> Vec<(Vec<Elem>, bool)> {
    let mut out = Vec::new();
    branch(elems.to_vec(), 0, &mut out);
    out
}

/// **branch** appends to `out` the elaborations of `elems`, from its item `at` on
/// - `elems` the sequence, whose items before `at` are settled
/// - `at` its first item not yet settled
/// - `out` gets each elaboration, with whether it matches nothing
fn branch(elems: Vec<Elem>, at: usize, out: &mut Vec<(Vec<Elem>, bool)>) {
    let group = match elems.get(at) {
        None => return out.push((elems, true)),
        Some(Elem::Glued) => return branch(elems, at + 1, out),
        Some(Elem::Bound(_, group) | Elem::Group(group)) => group.clone(),
        Some(_) => return out.push((elems, false)),
    };
    let swap = |apply: Apply, inner: Vec<Elem>| {
        let mut copy = elems.clone();
        if let Elem::Bound(_, group) | Elem::Group(group) = &mut copy[at] {
            (group.apply, group.inner) = (apply, inner);
        }
        copy
    };
    match group.apply {
        Apply::Looks(_) => branch(elems, at + 1, out),
        Apply::Plain | Apply::Close(_) => {
            for (inner, blank) in split(&group.inner) {
                let copy = swap(group.apply.clone(), inner);
                if blank {
                    branch(copy, at + 1, out);
                } else {
                    out.push((copy, false));
                }
            }
        }
        Apply::Maybe(close) => {
            for (inner, _) in split(&group.inner) {
                out.push((swap(Apply::Given(close.clone()), inner), false));
            }
            branch(swap(Apply::Lacks(close), group.inner), at + 1, out);
        }
        Apply::Folds(fold) => {
            for (first, _) in split(&group.inner) {
                let taken = Fold { least: fold.least.max(1), first: Some(first), ..fold.clone() };
                out.push((swap(Apply::Folds(taken), group.inner.clone()), false));
            }
            if fold.least == 0 {
                branch(swap(Apply::Zeros(fold), group.inner), at + 1, out);
            }
        }
        Apply::Given(_) | Apply::Lacks(_) | Apply::Zeros(_) => out.push((elems, false)),
    }
}
