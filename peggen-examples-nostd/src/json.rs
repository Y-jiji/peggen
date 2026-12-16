use alloc::vec::Vec;
use bumpalo::Bump;
use bumpalo::collections::{String as BString, Vec as BVec};
use peggen::{peggen, ErrorMsg};

/// A JSON text (RFC 8259), its tree in a `Bump`: one value, with whitespace skipped around it and between its parts.
#[peggen(space = r"[ \t\n\r]*", trim = true, extra = &'b Bump)]
#[derive(Debug, Clone, PartialEq)]
pub enum Json<'b> {
    #[parse("null")]
    Null,
    #[parse(_0 = (r"true|false" ; |x: &str, _| x == "true"))]
    Bool(bool),
    #[parse(_0 = (r"-?(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?" ; |x: &str, _| x.parse::<f64>().unwrap()))]
    Number(f64),
    #[parse(_0 = (Text ; |Text(text), _| text))]
    String(&'b str),
    #[parse("[" % _0 = (Json ; |bump| BVec::new_in(*bump) ; |list, value, _| list.push(value)) "," * "]")]
    Array(BVec<'b, Json<'b>>),
    #[error("bad array, skipped to its `]`" : r"\[[^\]]*\]")]
    BadArray,
    #[parse("{" % _0 = (
        Text ":" Json
        ; |bump| BVec::new_in(*bump)
        ; |members, Text(name), value, _| members.push((name, value))
    ) "," * "}")]
    Object(BVec<'b, (&'b str, Json<'b>)>),
    #[error("bad object, skipped to its `}`" : r"\{[^}]*\}")]
    BadObject,
}

/// A JSON string with its escapes decoded into a `Bump` (RFC 8259, section 7).
#[peggen(extra = &'b Bump)]
#[parse("\"" % _0 = (r#"(?:[^"\\\x00-\x1F]|\\["\\/bfnrt]|\\u[0-9a-fA-F]{4})+"# ; |body, bump| match body { Some(body) => unescape(body, bump), None => "" })? "\"")]
struct Text<'b>(&'b str);

/// Parses a JSON text into `bump`. On any failure, returns every message: the bad arrays and objects that were
/// skipped, and the one that stopped parsing, if any.
pub fn parse<'b>(input: &'b str, bump: &'b Bump) -> Result<Json<'b>, Vec<ErrorMsg<'b>>> {
    let mut extra = bump;
    match peggen::parse::<Json, &Bump>(input, &mut extra) {
        Ok((json, messages)) if messages.is_empty() => Ok(json),
        Ok((_, messages)) | Err(messages) => Err(messages),
    }
}

/// Decodes the escapes in the body of a JSON string into `bump`; a lone surrogate becomes U+FFFD.
/// Caller obligation: `body` matched the string regex of `Text`, so every escape is complete.
fn unescape<'b>(body: &'b str, bump: &mut &'b Bump) -> &'b str {
    let mut text = BString::with_capacity_in(body.len(), *bump);
    let mut rest = body;
    while let Some(at) = rest.find('\\') {
        text.push_str(&rest[..at]);
        let (code, len) = match rest.as_bytes()[at + 1] {
            b'b' => (0x08, 2),
            b'f' => (0x0C, 2),
            b'n' => (0x0A, 2),
            b'r' => (0x0D, 2),
            b't' => (0x09, 2),
            b'u' => unicode(&rest[at..]),
            other => (other as u32, 2),
        };
        text.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
        rest = &rest[at + len..];
    }
    text.push_str(rest);
    text.into_bump_str()
}

/// The code point of the `\uXXXX` escape at the front of `escape`, joining a surrogate pair, and its byte length.
fn unicode(escape: &str) -> (u32, usize) {
    let hex = |at: usize| u32::from_str_radix(&escape[at..at + 4], 16).unwrap();
    let high = hex(2);
    if (0xD800..0xDC00).contains(&high) && escape[6..].starts_with("\\u") {
        let low = hex(8);
        if (0xDC00..0xE000).contains(&low) {
            return (0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00), 12);
        }
    }
    (high, 6)
}

#[cfg(test)]
mod correct {
    use super::*;
    use crate::fixture::{located, mangle};
    use alloc::string::{String, ToString};
    use peggen_examples::json::{self as heap, Json as Owned};
    use rand::rngs::StdRng;
    use rand::{Rng, SeedableRng};

    /// 4000 pseudo-random JSON texts, a third of them with one char removed, parse in a `Bump` as `peggen-examples`
    /// parses them with `Vec` and `String`: the same tree, or the same messages. Over 2000 parse and over 500 fail.
    #[test]
    fn differ() {
        let mut rng = StdRng::seed_from_u64(0x5EED_15);
        let (mut parsed, mut failed) = (0, 0);
        for _ in 0..4000 {
            let mut text = String::new();
            value(&mut rng, 3, &mut text);
            mangle(&mut rng, &mut text);
            let bump = Bump::new();
            let found = parse(&text, &bump).map(|json| owned(&json)).map_err(|list| located(&text, list));
            (parsed, failed) = if found.is_ok() { (parsed + 1, failed) } else { (parsed, failed + 1) };
            assert_eq!(found, heap::parse(&text).map_err(|list| located(&text, list)), "{text:?}");
        }
        assert!(parsed > 2000 && failed > 500, "{parsed} parsed, {failed} failed");
    }

    /// Writes a pseudo-random JSON value, nested at most `depth` deep, with random spaces.
    fn value(rng: &mut StdRng, depth: u32, out: &mut String) {
        let pool = ["null", " true", "-1.5e3 ", "\"a\"", "\"\\n\\u00e9\\ud83d\\ude00\""];
        let (open, close) = match rng.random_range(0..if depth == 0 { 1 } else { 3 }) {
            0 => return out.push_str(pool[rng.random_range(0..pool.len())]),
            1 => ("[", "]"),
            _ => ("{", "}"),
        };
        out.push_str(open);
        for index in 0..rng.random_range(0..4) {
            out.push_str(if index > 0 { ", " } else { "" });
            out.push_str(if open == "{" { "\"k\": " } else { "" });
            value(rng, depth - 1, out);
        }
        out.push_str(close);
    }

    /// The `Vec` and `String` tree that `json` stands for.
    fn owned(json: &Json) -> Owned {
        match json {
            Json::Null => Owned::Null,
            Json::Bool(value) => Owned::Bool(*value),
            Json::Number(value) => Owned::Number(*value),
            Json::String(text) => Owned::String(text.to_string()),
            Json::Array(list) => Owned::Array(list.iter().map(owned).collect()),
            Json::BadArray => Owned::BadArray,
            Json::Object(list) => {
                Owned::Object(list.iter().map(|(name, value)| (name.to_string(), owned(value))).collect())
            }
            Json::BadObject => Owned::BadObject,
        }
    }
}
