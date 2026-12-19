use std::cell::Cell;
use syn::parse::{Parse, ParseStream};
use syn::{Attribute, Expr, ExprClosure, Fields, Generics, Ident, Item, LitBool, LitStr, Path, Token, Type};

/// **Setup** `#[peggen(…)]` arguments.
/// * `space` `space = r"…"`: the regex skipped between elements, and around a call as `trim` says.
/// * `extra` `extra = T`: closures get `&mut T` as their last argument.
/// * `start` whether a call skips `space` before its match: `trim = true` or `trim = start`.
/// * `trail` whether a call skips `space` after its match: `trim = true` or `trim = end`.
/// * `empty` `nullable`: its rules may match the empty input; `MatchType::NULLABLE` is true, so no peggen type may
///   call it.
pub struct Setup {
    pub space: Option<LitStr>,
    pub extra: Option<Type>,
    pub start: bool,
    pub trail: bool,
    pub empty: bool,
}

/// **Grammar** the annotated enum or struct.
/// * `alone` true for a struct: its one case is the whole type and is built as `Self`.
pub struct Grammar {
    pub title: Ident,
    pub param: Generics,
    pub setup: Setup,
    pub cases: Vec<Case>,
    pub alone: bool,
}

/// One variant.
#[derive(Clone)]
pub struct Case {
    pub title: Ident,
    pub shape: Fields,
    pub attrs: Attr,
}

/// **Attr** a variant's peggen attribute.
/// * `Parse` `#[parse(…)]`.
/// * `Error` `#[error("message" : …)]`.
#[derive(Clone)]
pub enum Attr {
    Parse(Body),
    Error(LitStr, Body),
}

/// A variant's pattern and its optional end-of-rule closure.
/// * `leads` how many leading `?`, `*` and `+` groups its unit has, from `lead::order`.
#[derive(Clone)]
pub struct Body {
    pub items: Seq,
    pub close: Option<ExprClosure>,
    pub leads: usize,
}

/// A sequence; `%` splits it into the part before and the part after.
#[derive(Clone)]
pub struct Seq {
    pub front: Vec<Elem>,
    pub after: Option<Vec<Elem>>,
}

/// **Elem** one element of a sequence.
/// * `Plain` `"abc"`: plain text.
/// * `Regex` `r"abc"`: a regex and the index of its static.
/// * `Glued` `_`: no space here, between two elements.
/// * `Typed` `Type` or `Type@{V1, V2}`; an empty list means every `#[parse]` variant. With its place among its
///   variant's `MatchVariant::RULE` calls, which `lead::calls` sets.
/// * `Field` `var`, parsed as its field's type; stored in `var` at a rule's top, passed on inside a group.
/// * `Bound` `var = (…)`: the group's value, stored in `var`; never `(…)!` or `(…)&`, which have none.
/// * `Group` `(…)` without `var =`: its value goes to the enclosing closure.
#[derive(Clone)]
pub enum Elem {
    Plain(LitStr),
    Regex(LitStr, usize),
    Glued,
    Typed(Path, Vec<Ident>, Cell<usize>),
    Field(Ident, Type),
    Bound(Ident, Group),
    Group(Group),
}

/// A parenthesized group and what is done with its values.
/// * `order` its place among the leading groups of its unit, if it is one, from `lead::order`.
#[derive(Clone)]
pub struct Group {
    pub inner: Seq,
    pub apply: Apply,
    pub order: Option<usize>,
}

/// **Apply** what a group does with its values.
/// * `Plain` `(exp)`: passes them on.
/// * `Close` `(exp ; closure)`: calls `closure` on them.
/// * `Maybe` `(exp ; closure)?`: calls `closure` on `Some(values)` or `None`.
/// * `Folds` `(exp ; init ; fold) sep *` or `+`.
/// * `Ahead` `(exp)&`: eats nothing, where `exp` matches; drops them.
/// * `Avoid` `(exp)!`: eats nothing, where `exp` does not match; drops them.
/// * `Given` a `(exp ; closure)?` that a piece takes (`elaborate`): matches as a plain group; calls `closure` on
///   `Some(values)`.
/// * `Lacks` a `(exp ; closure)?` that a piece lacks: matches as `(exp)!`; calls `closure` on `None`.
/// * `Zeros` a `(exp ; init ; fold) sep *` that a piece lacks: matches as `(exp)!`; gives `init`.
#[derive(Clone)]
pub enum Apply {
    Plain,
    Close(Expr),
    Maybe(Expr),
    Folds(Fold),
    Ahead,
    Avoid,
    Given(Expr),
    Lacks(Expr),
    Zeros(Fold),
}

/// `(exp ; init ; fold) sep *` or `+`.
/// With `extra`, `init` is a closure called on it; without, an expression.
/// * `leads` how many leading groups its item, a unit, has, from `lead::order`.
#[derive(Clone)]
pub struct Fold {
    pub start: Expr,
    pub merge: Expr,
    pub delim: Option<Box<Elem>>,
    pub least: usize,
    pub leads: usize,
}

/// Reads the `#[peggen]` arguments and the enum or struct, and removes `#[parse]` / `#[error]` from it.
/// A struct takes exactly one `#[parse(…)]`, which becomes its one case, named after the struct.
/// Each enum variant takes exactly one `#[parse]` or `#[error]`.
pub fn grammar(attr: proc_macro2::TokenStream, item: &mut Item) -> syn::Result<Grammar> {
    let ours = |attrs: &mut Vec<Attribute>| -> Vec<Attribute> {
        let (ours, rest): (Vec<_>, Vec<_>) = attrs.drain(..)
            .partition(|attr| attr.path().is_ident("parse") || attr.path().is_ident("error"));
        *attrs = rest;
        ours
    };
    let (title, param, alone, found) = match item {
        Item::Enum(item) => {
            let found: Vec<_> = item.variants.iter_mut()
                .map(|variant| (variant.ident.clone(), variant.fields.clone(), ours(&mut variant.attrs)))
                .collect();
            (item.ident.clone(), item.generics.clone(), false, found)
        }
        Item::Struct(item) => {
            let found = vec![(item.ident.clone(), item.fields.clone(), ours(&mut item.attrs))];
            (item.ident.clone(), item.generics.clone(), true, found)
        }
        other => return Err(syn::Error::new_spanned(other, "`#[peggen]` goes on an enum or a struct")),
    };
    let setup: Setup = syn::parse2(attr)?;
    let mut cases = Vec::new();
    for (name, shape, ours) in found {
        let mut attrs = None;
        for attr in ours {
            if attrs.is_some() {
                return Err(syn::Error::new_spanned(attr, "a variant takes one `#[parse]` or `#[error]`"));
            }
            attrs = Some(if attr.path().is_ident("parse") {
                Attr::Parse(attr.parse_args()?)
            } else {
                attr.parse_args_with(|input: ParseStream| {
                    let message: LitStr = input.parse()?;
                    input.parse::<Token![:]>()?;
                    Ok(Attr::Error(message, input.parse()?))
                })?
            });
        }
        if alone && !matches!(attrs, Some(Attr::Parse(_))) {
            return Err(syn::Error::new(name.span(), "a peggen struct takes exactly one `#[parse(…)]`"));
        }
        let Some(attrs) = attrs else {
            return Err(syn::Error::new(name.span(), "a peggen enum variant takes one `#[parse]` or `#[error]`"));
        };
        cases.push(Case { title: name, shape, attrs });
    }
    Ok(Grammar { title, param, setup, cases, alone })
}

impl Parse for Setup {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut setup = Setup { space: None, extra: None, start: false, trail: false, empty: false };
        let (mut trim, mut space) = (None, None);
        while !input.is_empty() {
            let key: Ident = input.parse()?;
            if key != "nullable" {
                input.parse::<Token![=]>()?;
            }
            if key == "nullable" {
                setup.empty = true;
            } else if key == "space" {
                setup.space = Some(input.parse()?);
                space = Some(key.span());
            } else if key == "extra" {
                setup.extra = Some(input.parse()?);
            } else if key == "trim" {
                (setup.start, setup.trail) = if input.peek(LitBool) {
                    let both = input.parse::<LitBool>()?.value;
                    (both, both)
                } else {
                    let side: Ident = input.parse()?;
                    match side.to_string().as_str() {
                        "start" => (true, false),
                        "end" => (false, true),
                        _ => return Err(syn::Error::new(side.span(), "expected `true`, `false`, `start` or `end`")),
                    }
                };
                trim = Some(key.span());
            } else {
                return Err(syn::Error::new(key.span(), "expected `space`, `extra`, `trim` or `nullable`"));
            }
            if !input.is_empty() {
                input.parse::<Token![,]>()?;
            }
        }
        match (trim, space) {
            (Some(span), None) => Err(syn::Error::new(span, "`trim` needs `space`")),
            (None, Some(span)) => Err(syn::Error::new(span, "`space` needs `trim = true | false | start | end`")),
            _ => Ok(setup),
        }
    }
}

impl Parse for Body {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let items: Seq = input.parse()?;
        let close = if input.is_empty() { None } else { Some(input.parse::<ExprClosure>()?) };
        if !input.is_empty() {
            return Err(input.error("expected the end of the rule"));
        }
        Ok(Body { items, close, leads: 0 })
    }
}

impl Parse for Seq {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut seq = Seq { front: Vec::new(), after: None };
        while !input.is_empty() && !input.peek(Token![;]) && !input.peek(Token![|]) && !input.peek(Token![||]) {
            if input.peek(Token![%]) {
                let split = input.parse::<Token![%]>()?;
                if seq.after.is_some() {
                    return Err(syn::Error::new_spanned(split, "a sequence takes one `%`"));
                }
                seq.after = Some(Vec::new());
                continue;
            }
            let elem: Elem = input.parse()?;
            match &mut seq.after {
                Some(after) => after.push(elem),
                None => seq.front.push(elem),
            }
        }
        Ok(seq)
    }
}

impl Parse for Elem {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        if input.peek(LitStr) {
            let text: LitStr = input.parse()?;
            let raw = text.token().to_string().starts_with('r');
            return Ok(if raw { Elem::Regex(text, 0) } else { Elem::Plain(text) });
        }
        if input.peek(Token![_]) {
            input.parse::<Token![_]>()?;
            return Ok(Elem::Glued);
        }
        if input.peek(syn::token::Paren) {
            return Ok(Elem::Group(group(input)?));
        }
        if input.peek(Ident) && input.peek2(Token![=]) {
            let name: Ident = input.parse()?;
            input.parse::<Token![=]>()?;
            if !input.peek(syn::token::Paren) {
                return Err(input.error("expected `(` after `var =`"));
            }
            let bound = group(input)?;
            if matches!(bound.apply, Apply::Ahead | Apply::Avoid) {
                return Err(syn::Error::new(name.span(), "a predicate has no value to bind"));
            }
            return Ok(Elem::Bound(name, bound));
        }
        if !input.peek(Ident) && !input.peek(Token![::]) {
            return Err(input.error("expected an element: \"…\", r\"…\", `_`, a type, a field, or `(…)`"));
        }
        let path = Path::parse_mod_style(input)?;
        let mut names = Vec::new();
        if input.peek(Token![@]) {
            input.parse::<Token![@]>()?;
            let content;
            syn::braced!(content in input);
            names = content.parse_terminated(Ident::parse, Token![,])?.into_iter().collect();
        }
        Ok(Elem::Typed(path, names, Cell::new(usize::MAX)))
    }
}

/// `(…)` and its suffix: `?`, `sep *`, `sep +`, `&`, `!`, or nothing; `&` and `!` only after a group with no `;`.
fn group(input: ParseStream) -> syn::Result<Group> {
    let content;
    syn::parenthesized!(content in input);
    let inner: Seq = content.parse()?;
    let mut exprs = Vec::new();
    while content.peek(Token![;]) {
        content.parse::<Token![;]>()?;
        exprs.push(content.parse::<Expr>()?);
    }
    if !content.is_empty() {
        return Err(content.error("expected `;` or `)`"));
    }
    if !exprs.is_empty() && (input.peek(Token![&]) || input.peek(Token![!])) {
        return Err(input.error("a predicate takes no `;`"));
    }
    let mut exprs = exprs.into_iter();
    let apply = match (exprs.next(), exprs.next(), exprs.next()) {
        (None, _, _) if input.peek(Token![&]) => {
            input.parse::<Token![&]>()?;
            Apply::Ahead
        }
        (None, _, _) if input.peek(Token![!]) => {
            input.parse::<Token![!]>()?;
            Apply::Avoid
        }
        (None, _, _) => Apply::Plain,
        (Some(close), None, _) if input.peek(Token![?]) => {
            input.parse::<Token![?]>()?;
            Apply::Maybe(close)
        }
        (Some(close), None, _) => Apply::Close(close),
        (Some(start), Some(merge), None) => {
            let bare = input.peek(Token![*]) || input.peek(Token![+]);
            let delim = if bare { None } else { Some(Box::new(input.parse::<Elem>()?)) };
            let least = if input.peek(Token![+]) {
                input.parse::<Token![+]>()?;
                1
            } else {
                input.parse::<Token![*]>()?;
                0
            };
            Apply::Folds(Fold { start, merge, delim, least, leads: 0 })
        }
        _ => return Err(input.error("a group takes at most two `;`")),
    };
    Ok(Group { inner, apply, order: None })
}
