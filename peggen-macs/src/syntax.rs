use proc_macro2::{TokenStream, TokenTree};
use syn::parse::{Parse, ParseStream};
use syn::{Attribute, Expr, ExprClosure, Fields, Generics, Ident, Item, LitStr, Path, Token, Type};

/// **Setup** `#[peggen(…)]`'s arguments
/// - `space` `space = r"…"`: the regex skipped between two elements, and around a call as `trim` says
/// - `start` whether a call of the type skips `space` before it: with `space`, unless `trim = end`
/// - `trail` whether a call of the type skips `space` after it matched: with `space`, unless `trim = start`
/// - `extra` `extra = T`: the extra value's type; each closure gets `&mut T` after its values
pub struct Setup {
    pub space: Option<LitStr>,
    pub start: bool,
    pub trail: bool,
    pub extra: Option<Type>,
}

/// **Grammar** the annotated enum or struct
/// - `title` its name
/// - `param` its generics
/// - `setup` its `#[peggen(…)]` arguments
/// - `cases` its variants, in declaration order; a struct's one case is named after it
/// - `alone` whether it is a struct, whose one case is built as `Self`
pub struct Grammar {
    pub title: Ident,
    pub param: Generics,
    pub setup: Setup,
    pub cases: Vec<Case>,
    pub alone: bool,
}

/// **Case** one variant and its rule
/// - `title` the variant's name
/// - `shape` the variant's fields
/// - `parse` its `#[parse(…)]` rule
pub struct Case {
    pub title: Ident,
    pub shape: Fields,
    pub parse: Body,
}

impl Case {
    /// **fields** the names its fields are bound by
    /// - `@return` each field's name, or `_N` for the unnamed field at place `N`, in declaration order
    pub fn fields(&self) -> Vec<Ident> {
        self.shape.iter().enumerate()
            .map(|(place, field)| field.ident.clone().unwrap_or_else(|| quote::format_ident!("_{}", place)))
            .collect()
    }
}

/// **Body** a rule
/// - `items` its sequence
/// - `close` its end-of-rule closure, which builds the fields from the sequence's values
pub struct Body {
    pub items: Vec<Elem>,
    pub close: Option<ExprClosure>,
}

/// **Elem** one element of a sequence
/// - `Plain` `"abc"`: the text itself
/// - `Regex` `r"abc"`: a regex
/// - `Typed` `Type` or `Type@{V1, V2}`: a call of the type; an empty list means every variant
/// - `Field` `var`, a field's name: a call of the field's type; stored in `var` at a rule's top, passed on in a group
/// - `Bound` `var = (…)`: a group whose value is stored in `var`
/// - `Group` `(…)` without `var =`: a group whose value goes to the enclosing closure
/// - `Glued` `_`: no space is skipped between its two neighbors
#[derive(Clone)]
pub enum Elem {
    Plain(LitStr),
    Regex(LitStr),
    Typed(Path, Vec<Ident>),
    Field(Ident, Type),
    Bound(Ident, Group),
    Group(Group),
    Glued,
}

/// **Group** a parenthesized sequence and what is done with its values
/// - `inner` the sequence
/// - `apply` what is done with the sequence's values
#[derive(Clone)]
pub struct Group {
    pub inner: Vec<Elem>,
    pub apply: Apply,
}

/// **Apply** what a group does with its values
/// - `Plain` `(…)`: passes them on as they are
/// - `Close` `(… ; f)`: calls `f` on them
/// - `Maybe` `(… ; f)?`, or `(…)?` if bare: matches the sequence at most once; `f` gets `Some` of its values or `None`
/// - `Folds` `(… ; init ; fold) sep *` or `+`: matches the sequence as items and folds them first to last
/// - `Looks` `(…)&` or `(…)!`: a predicate, inside which no group takes a closure; true for `&`, where it must match
/// - `Given` a `(… ; f)?` an elaborated variant takes: matches as a plain group; `f` gets `Some` of its values
/// - `Lacks` a `(… ; f)?` an elaborated variant lacks: matches as `(…)!`; `f` gets `None`
/// - `Zeros` a `(… ; init ; fold) sep *` an elaborated variant lacks: matches as `(…)!`; gives `init`
#[derive(Clone)]
pub enum Apply {
    Plain,
    Close(Expr),
    Maybe(Option<Expr>),
    Folds(Fold),
    Looks(bool),
    Given(Option<Expr>),
    Lacks(Option<Expr>),
    Zeros(Fold),
}

/// **Fold** a repetition's `init` and `fold`, `sep` and fewest items
/// - `close` `init`, a closure on the extra value under `extra`, and `fold`, on `&mut` it and an item; none if bare
/// - `delim` `sep`: one element between two items, with space skipped around it; its values are dropped
/// - `least` the fewest items: 0 for `*`, 1 for `+`
/// - `first` in an elaborated variant, the item's elaboration that the first item matches; later items match the item
#[derive(Clone)]
pub struct Fold {
    pub close: Option<(Expr, Expr)>,
    pub delim: Option<Box<Elem>>,
    pub least: usize,
    pub first: Option<Vec<Elem>>,
}

/// **grammar** reads `#[peggen]`'s enum or struct and takes the `#[parse(…)]` attributes off it
/// - `attr` `#[peggen]`'s arguments, read as a `Setup`
/// - `item` the enum, each variant with one `#[parse(…)]`, or the struct, with one `#[parse(…)]`
/// - `@return` the grammar
pub fn grammar(attr: TokenStream, item: &mut Item) -> syn::Result<Grammar> {
    let setup: Setup = syn::parse2(attr)?;
    let ours = |attrs: &mut Vec<Attribute>| -> Vec<Attribute> {
        let (ours, rest): (Vec<_>, Vec<_>) = attrs.drain(..).partition(|attr| attr.path().is_ident("parse"));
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
    let mut cases = Vec::new();
    for (name, shape, ours) in found {
        let [attr] = ours.as_slice() else {
            return Err(syn::Error::new(name.span(), "a peggen variant or struct takes exactly one `#[parse(…)]`"));
        };
        cases.push(Case { title: name, shape, parse: attr.parse_args()? });
    }
    Ok(Grammar { title, param, setup, cases, alone })
}

impl Parse for Setup {
    /// **parse** reads `space = r"…"`, at most one `trim = start` or `trim = end`, and `extra = T`, in any order
    /// - `input` the arguments
    /// - `@return` the setup; `trim` without `space`, a key given twice, or an unknown key or value is an error
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let (mut space, mut trim): (Option<LitStr>, Option<(Ident, Ident)>) = (None, None);
        let mut extra: Option<Type> = None;
        while !input.is_empty() {
            let key: Ident = input.parse()?;
            input.parse::<Token![=]>()?;
            match key.to_string().as_str() {
                "space" if space.is_none() => space = Some(input.parse()?),
                "space" => return Err(syn::Error::new(key.span(), "`space` given twice")),
                "trim" if trim.is_none() => {
                    let side: Ident = input.parse()?;
                    if side != "start" && side != "end" {
                        return Err(syn::Error::new(side.span(), "expected `start` or `end`"));
                    }
                    trim = Some((key, side));
                }
                "trim" => {
                    return Err(syn::Error::new(key.span(), "`trim` given twice; without it, both ends are trimmed"));
                }
                "extra" if extra.is_none() => extra = Some(input.parse()?),
                "extra" => return Err(syn::Error::new(key.span(), "`extra` given twice")),
                _ => return Err(syn::Error::new(key.span(), "expected `space`, `trim` or `extra`")),
            }
            if !input.is_empty() {
                input.parse::<Token![,]>()?;
            }
        }
        let (start, trail) = match (&space, &trim) {
            (None, Some((key, _))) => return Err(syn::Error::new(key.span(), "`trim` needs `space`")),
            (None, None) => (false, false),
            (Some(_), None) => (true, true),
            (Some(_), Some((_, side))) => (side == "start", side == "end"),
        };
        Ok(Setup { space, start, trail, extra })
    }
}

impl Parse for Body {
    /// **parse** reads a rule: a sequence, then an optional closure
    /// - `input` the rule's tokens
    /// - `@return` the rule
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let items = sequence(input, false)?;
        let close = if input.is_empty() { None } else { Some(input.parse::<ExprClosure>()?) };
        if !input.is_empty() {
            return Err(input.error("expected the end of the rule"));
        }
        Ok(Body { items, close })
    }
}

/// **element** reads one element
/// - `input` the tokens from the element on
/// - `bare` whether it stands in a predicate or a `sep`, where no group takes a closure
/// - `@return` the element
fn element(input: ParseStream, bare: bool) -> syn::Result<Elem> {
    if input.peek(LitStr) {
        let text: LitStr = input.parse()?;
        let raw = text.token().to_string().starts_with('r');
        return Ok(if raw { Elem::Regex(text) } else { Elem::Plain(text) });
    }
    if input.peek(Token![_]) {
        input.parse::<Token![_]>()?;
        return Ok(Elem::Glued);
    }
    if input.peek(syn::token::Paren) {
        return Ok(Elem::Group(group(input, bare, false)?));
    }
    if input.peek(Ident) && input.peek2(Token![=]) {
        let name: Ident = input.parse()?;
        input.parse::<Token![=]>()?;
        if !input.peek(syn::token::Paren) {
            return Err(input.error("expected `(` after `var =`"));
        }
        return Ok(Elem::Bound(name, group(input, bare, false)?));
    }
    if !input.peek(Ident) && !input.peek(Token![::]) {
        return Err(input.error("expected an element: \"…\", r\"…\", a type, a field, `(…)` or `_`"));
    }
    let path = Path::parse_mod_style(input)?;
    let mut names = Vec::new();
    if input.peek(Token![@]) {
        input.parse::<Token![@]>()?;
        let content;
        syn::braced!(content in input);
        names = content.parse_terminated(Ident::parse, Token![,])?.into_iter().collect();
    }
    Ok(Elem::Typed(path, names))
}

/// **sequence** reads elements up to `;`, a closure or the end
/// - `input` the tokens from the first element on
/// - `bare` whether it stands in a predicate or a `sep`
/// - `@return` the elements
fn sequence(input: ParseStream, bare: bool) -> syn::Result<Vec<Elem>> {
    let mut elems = Vec::new();
    while !input.is_empty() && !input.peek(Token![;]) && !input.peek(Token![|]) && !input.peek(Token![||]) {
        elems.push(element(input, bare)?);
    }
    Ok(elems)
}

/// **group** reads `(…)`, then its operator, then what is inside, which is bare in a predicate or a `sep`
/// - `input` the tokens from the `(` on
/// - `bare` whether it stands in a predicate or a `sep`
/// - `sep` whether it is a `sep`, which leaves the `*` or `+` after it to the repetition it separates
/// - `@return` the group
fn group(input: ParseStream, bare: bool, sep: bool) -> syn::Result<Group> {
    let content;
    let paren = syn::parenthesized!(content in input);
    let folds = !sep && repeats(input, &content, bare);
    let apply = suffix(input, bare, folds)?;
    let bare = bare || matches!(apply, Apply::Looks(_));
    let inner = sequence(&content, bare)?;
    let mut exprs = Vec::new();
    while content.peek(Token![;]) && exprs.len() < 2 {
        if bare {
            return Err(content.error("no closure in a predicate or a `sep`: nothing in it is built"));
        }
        content.parse::<Token![;]>()?;
        exprs.push(content.parse::<Expr>()?);
    }
    if !content.is_empty() {
        return Err(content.error("expected `)`: a group takes at most two `;`"));
    }
    let fail = |text: &str| Err(syn::Error::new(paren.span.join(), text));
    let mut exprs = exprs.into_iter();
    let apply = match (apply, exprs.next(), exprs.next()) {
        (Apply::Plain, Some(close), None) => Apply::Close(close),
        (Apply::Maybe(None), Some(close), None) => Apply::Maybe(Some(close)),
        (Apply::Folds(fold), Some(start), Some(merge)) => Apply::Folds(Fold { close: Some((start, merge)), ..fold }),
        (apply @ (Apply::Plain | Apply::Looks(_)), None, _) => apply,
        (apply, None, _) if bare => apply,
        (Apply::Maybe(_), ..) => return fail("an option takes one closure: `(… ; f)?`"),
        _ => return fail("a repetition takes two closures: `(… ; init ; fold)`"),
    };
    Ok(Group { inner, apply })
}

/// **suffix** reads what follows a group's `)`: `&`, `!`, `?`, or an optional `sep` then `*` or `+`; else nothing
/// - `input` the tokens after the `)`
/// - `bare` whether the group stands in a predicate or a `sep`
/// - `folds` whether the group is a repetition: then it reads `sep`, bare, if one stands before `*` or `+`
/// - `@return` what the group does, with no closure yet
fn suffix(input: ParseStream, bare: bool, folds: bool) -> syn::Result<Apply> {
    let ahead = input.peek(Token![*]) || input.peek(Token![+]);
    if folds {
        let delim = match (ahead, input.peek(syn::token::Paren)) {
            (true, _) => None,
            (false, true) => Some(Box::new(Elem::Group(group(input, true, true)?))),
            (false, false) => Some(Box::new(element(input, true)?)),
        };
        let least = match (input.peek(Token![*]), input.peek(Token![+])) {
            (true, _) => input.parse::<Token![*]>().map(|_| 0)?,
            (_, true) => input.parse::<Token![+]>().map(|_| 1)?,
            _ => return Err(input.error("expected `*` or `+` after a repetition and its `sep`")),
        };
        return Ok(Apply::Folds(Fold { close: None, delim, least, first: None }));
    }
    if ahead && !bare {
        return Err(input.error("a repetition needs `(… ; init ; fold)`"));
    }
    if input.peek(Token![&]) {
        input.parse::<Token![&]>()?;
        return Ok(Apply::Looks(true));
    }
    if input.peek(Token![!]) {
        input.parse::<Token![!]>()?;
        return Ok(Apply::Looks(false));
    }
    if input.peek(Token![?]) {
        input.parse::<Token![?]>()?;
        return Ok(Apply::Maybe(None));
    }
    Ok(Apply::Plain)
}

/// **repeats** whether a group is a repetition, by lookahead, before what is inside is read
/// - `input` the tokens after the `)`
/// - `content` the tokens inside the brackets
/// - `bare` whether the group stands in a predicate or a `sep`
/// - `@return` with closures: whether the inside has two `;`; bare: whether `*` or `+` follows, maybe after an element
fn repeats(input: ParseStream, content: ParseStream, bare: bool) -> bool {
    if !bare {
        let (fork, mut semis) = (content.fork(), 0);
        while let Ok(tree) = fork.parse::<TokenTree>() {
            semis += usize::from(matches!(&tree, TokenTree::Punct(punct) if punct.as_char() == ';'));
        }
        return semis == 2;
    }
    let ahead = |stream: ParseStream| stream.peek(Token![*]) || stream.peek(Token![+]);
    if ahead(input) {
        return true;
    }
    let fork = input.fork();
    let read = match fork.peek(syn::token::Paren) {
        true => group(&fork, true, true).is_ok(),
        false => element(&fork, true).is_ok(),
    };
    read && ahead(&fork)
}
