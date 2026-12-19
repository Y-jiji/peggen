use crate::check::empty;
use crate::syntax::{Apply, Elem, Fold, Seq};

/// A rule's pieces in order (docs/ARCH_ELABORATE.md): at each leading `?` or `*` before `%` whose items cannot match
/// nothing, one piece takes it, as `Apply::Given` or as `+`, and splits again inside a taken `?`; the next lacks it,
/// as `Apply::Lacks` or `Apply::Zeros`, and splits again after it. A rule with no such item is its one piece.
pub fn pieces(seq: &Seq) -> Vec<Seq> {
    split(seq).into_iter().map(|(piece, _)| piece).collect()
}

/// The pieces of `seq`, each with whether it matches nothing, so the items after `seq` are still leading.
fn split(seq: &Seq) -> Vec<(Seq, bool)> {
    let mut out = Vec::new();
    branch(seq.clone(), 0, &mut out);
    out
}

/// Appends to `out` the pieces of `seq`, `at` its first item not yet settled.
fn branch(seq: Seq, at: usize, out: &mut Vec<(Seq, bool)>) {
    let group = match seq.front.get(at) {
        None => {
            let blank = seq.after.is_none();
            return out.push((seq, blank));
        }
        Some(Elem::Glued) => return branch(seq, at + 1, out),
        Some(Elem::Bound(_, group) | Elem::Group(group)) => group.clone(),
        Some(_) => return out.push((seq, false)),
    };
    let swap = |apply: Apply, inner: Seq| {
        let mut copy = seq.clone();
        if let Elem::Bound(_, group) | Elem::Group(group) = &mut copy.front[at] {
            (group.apply, group.inner) = (apply, inner);
        }
        copy
    };
    let open = !empty(&group.inner);
    match group.apply {
        Apply::Ahead | Apply::Avoid => branch(seq, at + 1, out),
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
        Apply::Maybe(close) if open => {
            for (inner, _) in split(&group.inner) {
                out.push((swap(Apply::Given(close.clone()), inner), false));
            }
            branch(swap(Apply::Lacks(close), group.inner), at + 1, out);
        }
        Apply::Folds(fold) if open && fold.least == 0 => {
            out.push((swap(Apply::Folds(Fold { least: 1, ..fold.clone() }), group.inner.clone()), false));
            branch(swap(Apply::Zeros(fold), group.inner), at + 1, out);
        }
        _ => out.push((seq, false)),
    }
}
