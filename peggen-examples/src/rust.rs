//! Rust after the Rust Reference's grammar summary. One type per production, named as the Reference names it,
//! matching without keeping anything; character productions sit inside regexes, attribute inputs and `asm!` operands
//! stay token trees, and the operator and postfix expressions are variants of `Expression`. Each type's comment says
//! where it departs from the Reference; `docs/RUST.md` lists the changes to what it reads.
use peggen::peggen;

/// Puts `#[peggen(space = …, trim = false)]` on each item: Rust's whitespace, line comments, and block comments
/// nested at most two deep.
macro_rules! spaced {
    ($($item:item)*) => {
        $(
            #[peggen(
                space = r"(?x)(?:\p{Pattern_White_Space}|//[^\n]*
                        |/\*(?:[^/*]|/+[^/*]|\*+[^/*]|/*/\*(?:[^/*]|/+[^/*]|\*+[^/*])*\*+/)*\*+/)*",
                trim = false,
            )]
            $item
        )*
    };
}

/// Drops what a `?` group matched.
fn skip<Ty>(_: Ty) {}

/// Drops one item of a repetition that passes one value.
fn skipone<Ty>(_: &mut (), _: Ty) {}

/// `IDENTIFIER_OR_KEYWORD`.
#[peggen]
#[parse(r"[_\p{XID_Start}]\p{XID_Continue}*")]
pub struct IdentifierOrKeyword;

/// `RAW_IDENTIFIER`.
#[peggen]
#[parse(r"r#[_\p{XID_Start}]\p{XID_Continue}*")]
pub struct RawIdentifier;

/// `NON_KEYWORD_IDENTIFIER`: an identifier that is no strict or reserved keyword, `gen` and `try` aside. One branch
/// per keyword prefix; a prefix ends only before a byte that is no ASCII word byte, which is where its identifier
/// ends, as keywords are ASCII. `peggen-examples/ident.py` prints the regex.
#[peggen]
#[parse(r"(?x)
    (?:S(?:e(?:l(?:f[0-9A-Z_a-z]|[0-9A-Z_a-eg-z])|[0-9A-Z_a-km-z])|[0-9A-Z_a-df-z])|_[0-9A-Z_a-z]|a(?:b(?:s(?:t(?:
    r(?:a(?:c(?:t[0-9A-Z_a-z]|[0-9A-Z_a-su-z])|[0-9A-Z_a-bd-z])|[0-9A-Z_b-z])|[0-9A-Z_a-qs-z])|[0-9A-Z_a-su-z])|
    [0-9A-Z_a-rt-z])|s(?:y(?:n(?:c[0-9A-Z_a-z]|[0-9A-Z_a-bd-z])|[0-9A-Z_a-mo-z])|[0-9A-Z_a-xz])|w(?:a(?:i(?:t
    [0-9A-Z_a-z]|[0-9A-Z_a-su-z])|[0-9A-Z_a-hj-z])|[0-9A-Z_b-z])|[0-9A-Z_ac-rt-vx-z])|b(?:e(?:c(?:o(?:m(?:e
    [0-9A-Z_a-z]|[0-9A-Z_a-df-z])|[0-9A-Z_a-ln-z])|[0-9A-Z_a-np-z])|[0-9A-Z_a-bd-z])|o(?:x[0-9A-Z_a-z]|
    [0-9A-Z_a-wy-z])|r(?:e(?:a(?:k[0-9A-Z_a-z]|[0-9A-Z_a-jl-z])|[0-9A-Z_b-z])|[0-9A-Z_a-df-z])|
    [0-9A-Z_a-df-np-qs-z])|c(?:o(?:n(?:s(?:t[0-9A-Z_a-z]|[0-9A-Z_a-su-z])|t(?:i(?:n(?:u(?:e[0-9A-Z_a-z]|
    [0-9A-Z_a-df-z])|[0-9A-Z_a-tv-z])|[0-9A-Z_a-mo-z])|[0-9A-Z_a-hj-z])|[0-9A-Z_a-ru-z])|[0-9A-Z_a-mo-z])|r(?:a(?:
    t(?:e[0-9A-Z_a-z]|[0-9A-Z_a-df-z])|[0-9A-Z_a-su-z])|[0-9A-Z_b-z])|[0-9A-Z_a-np-qs-z])|d(?:o[0-9A-Z_a-z]|y(?:n
    [0-9A-Z_a-z]|[0-9A-Z_a-mo-z])|[0-9A-Z_a-np-xz])|e(?:l(?:s(?:e[0-9A-Z_a-z]|[0-9A-Z_a-df-z])|[0-9A-Z_a-rt-z])|n
    (?:u(?:m[0-9A-Z_a-z]|[0-9A-Z_a-ln-z])|[0-9A-Z_a-tv-z])|x(?:t(?:e(?:r(?:n[0-9A-Z_a-z]|[0-9A-Z_a-mo-z])|
    [0-9A-Z_a-qs-z])|[0-9A-Z_a-df-z])|[0-9A-Z_a-su-z])|[0-9A-Z_a-kmo-wy-z])|f(?:a(?:l(?:s(?:e[0-9A-Z_a-z]|
    [0-9A-Z_a-df-z])|[0-9A-Z_a-rt-z])|[0-9A-Z_a-km-z])|i(?:n(?:a(?:l[0-9A-Z_a-z]|[0-9A-Z_a-km-z])|[0-9A-Z_b-z])|
    [0-9A-Z_a-mo-z])|n[0-9A-Z_a-z]|o(?:r[0-9A-Z_a-z]|[0-9A-Z_a-qs-z])|[0-9A-Z_b-hj-mp-z])|i(?:f[0-9A-Z_a-z]|m(?:p
    (?:l[0-9A-Z_a-z]|[0-9A-Z_a-km-z])|[0-9A-Z_a-oq-z])|n[0-9A-Z_a-z]|[0-9A-Z_a-eg-lo-z])|l(?:e(?:t[0-9A-Z_a-z]|
    [0-9A-Z_a-su-z])|o(?:o(?:p[0-9A-Z_a-z]|[0-9A-Z_a-oq-z])|[0-9A-Z_a-np-z])|[0-9A-Z_a-df-np-z])|m(?:a(?:c(?:r(?:o
    [0-9A-Z_a-z]|[0-9A-Z_a-np-z])|[0-9A-Z_a-qs-z])|t(?:c(?:h[0-9A-Z_a-z]|[0-9A-Z_a-gi-z])|[0-9A-Z_a-bd-z])|
    [0-9A-Z_a-bd-su-z])|o(?:d[0-9A-Z_a-z]|v(?:e[0-9A-Z_a-z]|[0-9A-Z_a-df-z])|[0-9A-Z_a-ce-uw-z])|u(?:t[0-9A-Z_a-z]
    |[0-9A-Z_a-su-z])|[0-9A-Z_b-np-tv-z])|o(?:v(?:e(?:r(?:r(?:i(?:d(?:e[0-9A-Z_a-z]|[0-9A-Z_a-df-z])|
    [0-9A-Z_a-ce-z])|[0-9A-Z_a-hj-z])|[0-9A-Z_a-qs-z])|[0-9A-Z_a-qs-z])|[0-9A-Z_a-df-z])|[0-9A-Z_a-uw-z])|p(?:r(?:
    i(?:v[0-9A-Z_a-z]|[0-9A-Z_a-uw-z])|[0-9A-Z_a-hj-z])|u(?:b[0-9A-Z_a-z]|[0-9A-Z_ac-z])|[0-9A-Z_a-qs-tv-z])|r(?:e
    (?:f[0-9A-Z_a-z]|t(?:u(?:r(?:n[0-9A-Z_a-z]|[0-9A-Z_a-mo-z])|[0-9A-Z_a-qs-z])|[0-9A-Z_a-tv-z])|
    [0-9A-Z_a-eg-su-z])|[0-9A-Z_a-df-z])|s(?:e(?:l(?:f[0-9A-Z_a-z]|[0-9A-Z_a-eg-z])|[0-9A-Z_a-km-z])|t(?:a(?:t(?:i
    (?:c[0-9A-Z_a-z]|[0-9A-Z_a-bd-z])|[0-9A-Z_a-hj-z])|[0-9A-Z_a-su-z])|r(?:u(?:c(?:t[0-9A-Z_a-z]|[0-9A-Z_a-su-z])
    |[0-9A-Z_a-bd-z])|[0-9A-Z_a-tv-z])|[0-9A-Z_b-qs-z])|u(?:p(?:e(?:r[0-9A-Z_a-z]|[0-9A-Z_a-qs-z])|[0-9A-Z_a-df-z]
    )|[0-9A-Z_a-oq-z])|[0-9A-Z_a-df-sv-z])|t(?:r(?:a(?:i(?:t[0-9A-Z_a-z]|[0-9A-Z_a-su-z])|[0-9A-Z_a-hj-z])|u(?:e
    [0-9A-Z_a-z]|[0-9A-Z_a-df-z])|[0-9A-Z_b-tv-z])|y(?:p(?:e(?:o(?:f[0-9A-Z_a-z]|[0-9A-Z_a-eg-z])|[0-9A-Z_a-np-z])
    |[0-9A-Z_a-df-z])|[0-9A-Z_a-oq-z])|[0-9A-Z_a-qs-xz])|u(?:n(?:s(?:a(?:f(?:e[0-9A-Z_a-z]|[0-9A-Z_a-df-z])|
    [0-9A-Z_a-eg-z])|i(?:z(?:e(?:d[0-9A-Z_a-z]|[0-9A-Z_a-ce-z])|[0-9A-Z_a-df-z])|[0-9A-Z_a-y])|[0-9A-Z_b-hj-z])|
    [0-9A-Z_a-rt-z])|s(?:e[0-9A-Z_a-z]|[0-9A-Z_a-df-z])|[0-9A-Z_a-mo-rt-z])|v(?:i(?:r(?:t(?:u(?:a(?:l[0-9A-Z_a-z]|
    [0-9A-Z_a-km-z])|[0-9A-Z_b-z])|[0-9A-Z_a-tv-z])|[0-9A-Z_a-su-z])|[0-9A-Z_a-qs-z])|[0-9A-Z_a-hj-z])|w(?:h(?:e
    (?:r(?:e[0-9A-Z_a-z]|[0-9A-Z_a-df-z])|[0-9A-Z_a-qs-z])|i(?:l(?:e[0-9A-Z_a-z]|[0-9A-Z_a-df-z])|[0-9A-Z_a-km-z])
    |[0-9A-Z_a-df-hj-z])|[0-9A-Z_a-gi-z])|y(?:i(?:e(?:l(?:d[0-9A-Z_a-z]|[0-9A-Z_a-ce-z])|[0-9A-Z_a-km-z])|
    [0-9A-Z_a-df-z])|[0-9A-Z_a-hj-z])|[A-RT-Zg-hj-knqxz])\p{XID_Continue}*|(?:S(?:e(?:l(?:f)?)?)?|_|a(?:b(?:s(?:t
    (?:r(?:a(?:c(?:t)?)?)?)?)?)?|s(?:y(?:n(?:c)?)?)?|w(?:a(?:i(?:t)?)?)?)?|b(?:e(?:c(?:o(?:m(?:e)?)?)?)?|o(?:x)?|r
    (?:e(?:a(?:k)?)?)?)?|c(?:o(?:n(?:s(?:t)?|t(?:i(?:n(?:u(?:e)?)?)?)?)?)?|r(?:a(?:t(?:e)?)?)?)?|d(?:o|y(?:n)?)?|e
    (?:l(?:s(?:e)?)?|n(?:u(?:m)?)?|x(?:t(?:e(?:r(?:n)?)?)?)?)?|f(?:a(?:l(?:s(?:e)?)?)?|i(?:n(?:a(?:l)?)?)?|n|o(?:r
    )?)?|i(?:f|m(?:p(?:l)?)?|n)?|l(?:e(?:t)?|o(?:o(?:p)?)?)?|m(?:a(?:c(?:r(?:o)?)?|t(?:c(?:h)?)?)?|o(?:d|v(?:e)?)?
    |u(?:t)?)?|o(?:v(?:e(?:r(?:r(?:i(?:d(?:e)?)?)?)?)?)?)?|p(?:r(?:i(?:v)?)?|u(?:b)?)?|r(?:e(?:f|t(?:u(?:r(?:n)?)?
    )?)?)?|s(?:e(?:l(?:f)?)?|t(?:a(?:t(?:i(?:c)?)?)?|r(?:u(?:c(?:t)?)?)?)?|u(?:p(?:e(?:r)?)?)?)?|t(?:r(?:a(?:i(?:t
    )?)?|u(?:e)?)?|y(?:p(?:e(?:o(?:f)?)?)?)?)?|u(?:n(?:s(?:a(?:f(?:e)?)?|i(?:z(?:e(?:d)?)?)?)?)?|s(?:e)?)?|v(?:i
    (?:r(?:t(?:u(?:a(?:l)?)?)?)?)?)?|w(?:h(?:e(?:r(?:e)?)?|i(?:l(?:e)?)?)?)?|y(?:i(?:e(?:l(?:d)?)?)?)?)
    [\p{XID_Continue}--\x00-\x7F]\p{XID_Continue}*|(?:S(?:e(?:l)?)?|a(?:b(?:s(?:t(?:r(?:a(?:c)?)?)?)?)?|s(?:y(?:n)
    ?)|w(?:a(?:i)?)?)?|b(?:e(?:c(?:o(?:m)?)?)?|o|r(?:e(?:a)?)?)?|c(?:o(?:n(?:s|t(?:i(?:n(?:u)?)?)?)?)?|r(?:a(?:t)?
    )?)?|d(?:y)?|e(?:l(?:s)?|n(?:u)?|x(?:t(?:e(?:r)?)?)?)?|f(?:a(?:l(?:s)?)?|i(?:n(?:a)?)?|o)?|i(?:m(?:p)?)?|l(?:e
    |o(?:o)?)?|m(?:a(?:c(?:r)?|t(?:c)?)?|o(?:v)?|u)?|o(?:v(?:e(?:r(?:r(?:i(?:d)?)?)?)?)?)?|p(?:r(?:i)?|u)?|r(?:e
    (?:t(?:u(?:r)?)?)?)?|s(?:e(?:l)?|t(?:a(?:t(?:i)?)?|r(?:u(?:c)?)?)?|u(?:p(?:e)?)?)?|t(?:r(?:a(?:i)?|u)?|y(?:p
    (?:e(?:o))?)?)?|u(?:n(?:s(?:a(?:f)?|i(?:z(?:e)?)?)?)?|s)?|v(?:i(?:r(?:t(?:u(?:a)?)?)?)?)?|w(?:h(?:e(?:r)?|i(?:
    l)?)?)?|y(?:i(?:e(?:l)?)?)?)(?-u:\b)|[\p{XID_Start}--\x00-\x7F]\p{XID_Continue}*
")]
pub struct NonKeywordIdentifier;

/// `IDENTIFIER`, raw first, as `r` alone is an identifier.
#[peggen]
pub enum Identifier {
    #[parse(RawIdentifier)]
    Hashed,
    #[parse(NonKeywordIdentifier)]
    Normal,
}

/// `CHAR_LITERAL`.
#[peggen]
#[parse(r#"(?x)
    '(?: [^'\\\n\r\t] | \\['"] | \\x[0-7][0-9a-fA-F] | \\[nrt\\0] | \\u\{(?:[0-9a-fA-F]_*){1,6}\} )'
    (?: _\p{XID_Continue}+ | \p{XID_Start}\p{XID_Continue}* )?
"#)]
pub struct CharLiteral;

/// `STRING_LITERAL`, with a CR anywhere, as no CRLF is turned into LF first.
#[peggen]
#[parse(r#"(?x)
    "(?: [^"\\] | \\['"] | \\x[0-7][0-9a-fA-F] | \\[nrt\\0] | \\u\{(?:[0-9a-fA-F]_*){1,6}\} | \\\r?\n )*"
    (?: _\p{XID_Continue}+ | \p{XID_Start}\p{XID_Continue}* )?
"#)]
pub struct StringLiteral;

/// `RAW_STRING_LITERAL`, with at most 6 `#`, as a regex cannot count them back.
#[peggen]
#[parse(r####"(?xs)
    r(?: "[^"]*" | \#".*?"\# | \#\#".*?"\#\# | \#\#\#".*?"\#\#\# | \#\#\#\#".*?"\#\#\#\#
       | \#\#\#\#\#".*?"\#\#\#\#\# | \#\#\#\#\#\#".*?"\#\#\#\#\#\# )
    (?: _\p{XID_Continue}+ | \p{XID_Start}\p{XID_Continue}* )?
"####)]
pub struct RawStringLiteral;

/// `BYTE_LITERAL`.
#[peggen]
#[parse(r#"(?x)
    b'(?: [\x00-\x7F--['\\\n\r\t]] | \\x[0-9a-fA-F]{2} | \\[nrt\\0'"] )'
    (?: _\p{XID_Continue}+ | \p{XID_Start}\p{XID_Continue}* )?
"#)]
pub struct ByteLiteral;

/// `BYTE_STRING_LITERAL`, with a CR anywhere.
#[peggen]
#[parse(r#"(?x)
    b"(?: [\x00-\x7F--["\\]] | \\x[0-9a-fA-F]{2} | \\[nrt\\0'"] | \\\r?\n )*"
    (?: _\p{XID_Continue}+ | \p{XID_Start}\p{XID_Continue}* )?
"#)]
pub struct ByteStringLiteral;

/// `RAW_BYTE_STRING_LITERAL`, with at most 6 `#`.
#[peggen]
#[parse(r####"(?xs)
    br(?: "[\x00-\x7F--["]]*" | \#"[\x00-\x7F]*?"\# | \#\#"[\x00-\x7F]*?"\#\# | \#\#\#"[\x00-\x7F]*?"\#\#\#
        | \#\#\#\#"[\x00-\x7F]*?"\#\#\#\# | \#\#\#\#\#"[\x00-\x7F]*?"\#\#\#\#\#
        | \#\#\#\#\#\#"[\x00-\x7F]*?"\#\#\#\#\#\# )
    (?: _\p{XID_Continue}+ | \p{XID_Start}\p{XID_Continue}* )?
"####)]
pub struct RawByteStringLiteral;

/// `C_STRING_LITERAL`, with a CR anywhere.
#[peggen]
#[parse(r#"(?x)
    c"(?: [^"\\\x00] | \\x[0-9a-fA-F]{2} | \\[nrt\\'"] | \\u\{(?:[0-9a-fA-F]_*){1,6}\} | \\\r?\n )*"
    (?: _\p{XID_Continue}+ | \p{XID_Start}\p{XID_Continue}* )?
"#)]
pub struct CStringLiteral;

/// `RAW_C_STRING_LITERAL`, with at most 6 `#`.
#[peggen]
#[parse(r####"(?xs)
    cr(?: "[^"\x00]*" | \#"[^\x00]*?"\# | \#\#"[^\x00]*?"\#\# | \#\#\#"[^\x00]*?"\#\#\# | \#\#\#\#"[^\x00]*?"\#\#\#\#
        | \#\#\#\#\#"[^\x00]*?"\#\#\#\#\# | \#\#\#\#\#\#"[^\x00]*?"\#\#\#\#\#\# )
    (?: _\p{XID_Continue}+ | \p{XID_Start}\p{XID_Continue}* )?
"####)]
pub struct RawCStringLiteral;

/// `INTEGER_LITERAL`, `SUFFIX_NO_E` included.
#[peggen]
#[parse(r"(?x)
    (?: 0b_*[01][01_]* | 0o_*[0-7][0-7_]* | 0x_*[0-9a-fA-F][0-9a-fA-F_]* | [0-9][0-9_]* )
    (?: _\p{XID_Continue}+ | [\p{XID_Start}--[eE]]\p{XID_Continue}* )?
")]
pub struct IntegerLiteral;

/// The third form of `FLOAT_LITERAL`, `1.`, before no ASCII word byte; `Expression` reads `1..` as `1.` and `.`.
#[peggen]
#[parse(r"[0-9][0-9_]*\.(?-u:\B)")]
pub struct DotLiteral;

/// `TUPLE_INDEX`.
#[peggen]
#[parse(r"0b_*[01][01_]*|0o_*[0-7][0-7_]*|0x_*[0-9a-fA-F][0-9a-fA-F_]*|[0-9][0-9_]*")]
pub struct TupleIndex;

/// `FLOAT_LITERAL` without its third form, `1.`, which `DotLiteral` reads.
#[peggen]
#[parse(r"(?x)
    [0-9][0-9_]*(?:\.[0-9][0-9_]*)?[eE][+-]?_*[0-9][0-9_]* (?: _\p{XID_Continue}+ | \p{XID_Start}\p{XID_Continue}* )?
  | [0-9][0-9_]*\.[0-9][0-9_]* (?: _\p{XID_Continue}+ | [\p{XID_Start}--[eE]]\p{XID_Continue}* )?
")]
pub struct FloatLiteral;

/// `LIFETIME_TOKEN`, which may be followed by `'`.
#[peggen]
#[parse(r"'(?:r\#)?[_\p{XID_Start}]\p{XID_Continue}*")]
pub struct LifetimeToken;

/// `RAW_LIFETIME`, which may be followed by `'`.
#[peggen]
#[parse(r"'r\#[_\p{XID_Start}]\p{XID_Continue}*")]
pub struct RawLifetime;

/// `LIFETIME_OR_LABEL` without its check that no `'` follows, which needs a lookahead: in `break 'a'`, the label
/// takes `'a` and the `'` after it fails.
#[peggen]
pub enum LifetimeOrLabel {
    #[parse(RawLifetime)]
    Hashed,
    #[parse("'" NonKeywordIdentifier)]
    Normal,
}

/// `PUNCTUATION` but `$`, `*`, `+`, `?` and the delimiters, which `Token` reads apart.
#[peggen]
#[parse(r"(?x)
    \.\.\. | \.\.= | <<= | >>= | != | %= | && | &= | \*= | \+= | -= | -> | \.\. | /= | :: | <- | << | <= | == | =>
  | >= | >> | \^= | \|= | \|\| | [!\#%&,\-./:;<=>@^|~]
")]
pub struct Punctuation;

/// `$`.
#[peggen]
#[parse("$")]
pub struct Dollar;

/// `MacroRepOp`.
#[peggen]
#[parse(r"[*+?]")]
pub struct RepetitionOperator;

/// `SHEBANG`, which ends where its line ends; `#!` then `[` past spaces is an inner attribute.
#[peggen]
#[parse(r"\#![\t ]*[^\[\s][^\n]*")]
pub struct Shebang;

/// `Token` without `RESERVED_TOKEN`, which no valid program holds; literals before `IDENTIFIER_OR_KEYWORD`, which
/// takes their prefixes, and `FLOAT_LITERAL` before `INTEGER_LITERAL`.
#[peggen]
pub enum Token {
    #[parse(RawIdentifier)]
    RawWord,
    #[parse(CharLiteral)]
    OneChar,
    #[parse(StringLiteral)]
    Strings,
    #[parse(RawStringLiteral)]
    RawText,
    #[parse(ByteLiteral)]
    OneByte,
    #[parse(ByteStringLiteral)]
    ByteRun,
    #[parse(RawByteStringLiteral)]
    RawByte,
    #[parse(CStringLiteral)]
    CString,
    #[parse(RawCStringLiteral)]
    RawCStr,
    #[parse(FloatLiteral)]
    Floated,
    #[parse(IntegerLiteral)]
    Integer,
    #[parse(LifetimeToken)]
    Regions,
    #[parse(Punctuation)]
    Symbols,
    #[parse(RepetitionOperator)]
    Repeats,
    #[parse(Dollar)]
    Dollars,
    #[parse(IdentifierOrKeyword)]
    AnyWord,
}

/// `Token` except `$`.
#[peggen]
pub enum TokenExceptDollar {
    #[parse(RawIdentifier)]
    RawWord,
    #[parse(CharLiteral)]
    OneChar,
    #[parse(StringLiteral)]
    Strings,
    #[parse(RawStringLiteral)]
    RawText,
    #[parse(ByteLiteral)]
    OneByte,
    #[parse(ByteStringLiteral)]
    ByteRun,
    #[parse(RawByteStringLiteral)]
    RawByte,
    #[parse(CStringLiteral)]
    CString,
    #[parse(RawCStringLiteral)]
    RawCStr,
    #[parse(FloatLiteral)]
    Floated,
    #[parse(IntegerLiteral)]
    Integer,
    #[parse(LifetimeToken)]
    Regions,
    #[parse(Punctuation)]
    Symbols,
    #[parse(RepetitionOperator)]
    Repeats,
    #[parse(IdentifierOrKeyword)]
    AnyWord,
}

/// `Token` except `MacroRepOp`.
#[peggen]
pub enum TokenExceptRepetitionOperator {
    #[parse(RawIdentifier)]
    RawWord,
    #[parse(CharLiteral)]
    OneChar,
    #[parse(StringLiteral)]
    Strings,
    #[parse(RawStringLiteral)]
    RawText,
    #[parse(ByteLiteral)]
    OneByte,
    #[parse(ByteStringLiteral)]
    ByteRun,
    #[parse(RawByteStringLiteral)]
    RawByte,
    #[parse(CStringLiteral)]
    CString,
    #[parse(RawCStringLiteral)]
    RawCStr,
    #[parse(FloatLiteral)]
    Floated,
    #[parse(IntegerLiteral)]
    Integer,
    #[parse(LifetimeToken)]
    Regions,
    #[parse(Punctuation)]
    Symbols,
    #[parse(Dollar)]
    Dollars,
    #[parse(IdentifierOrKeyword)]
    AnyWord,
}

spaced! {
    /// `MacroRulesDefinition`.
    #[parse(r"macro_rules(?-u:\b)" "!" Identifier MacroRulesDef)]
    pub struct MacroRulesDefinition;

    /// `MacroRulesDef`.
    pub enum MacroRulesDef {
        #[parse("(" MacroRules ")" ";")]
        Parens,
        #[parse("[" MacroRules "]" ";")]
        Square,
        #[parse("{" MacroRules "}")]
        Braces,
    }

    /// `MacroRules`.
    #[parse((MacroRule ; () ; skipone) ";" + (";" ; skip)?)]
    pub struct MacroRules;

    /// `MacroRule`.
    #[parse(MacroMatcher "=>" MacroTranscriber)]
    pub struct MacroRule;

    /// `MacroMatcher`.
    pub enum MacroMatcher {
        #[parse("(" (MacroMatch ; () ; skipone)* ")")]
        Parens,
        #[parse("[" (MacroMatch ; () ; skipone)* "]")]
        Square,
        #[parse("{" (MacroMatch ; () ; skipone)* "}")]
        Braces,
    }

    /// `MacroMatch`, and a lone `$`, which rustc takes as a token.
    pub enum MacroMatch {
        #[parse(TokenExceptDollar)]
        Single,
        #[parse(MacroMatcher)]
        Nested,
        #[parse(Dollar MacroMatchName ":" MacroFragSpec)]
        Binder,
        #[parse(Dollar "(" (MacroMatch ; () ; skipone)+ ")" (MacroRepSep ; skip)? RepetitionOperator)]
        Repeat,
        #[parse(Dollar)]
        Dollar,
    }
}

/// The name after `$` in `MacroMatch`, raw first.
#[peggen]
pub enum MacroMatchName {
    #[parse(RawIdentifier)]
    Hashed,
    #[parse(IdentifierOrKeyword)]
    Normal,
}

/// `MacroFragSpec`.
#[peggen]
#[parse(r"(?:block|expr|expr_2021|ident|item|lifetime|literal|meta|pat|pat_param|path|stmt|tt|ty|vis)(?-u:\b)")]
pub struct MacroFragSpec;

/// `MacroRepSep`.
#[peggen]
#[parse(TokenExceptRepetitionOperator)]
pub struct MacroRepSep;

/// `MacroTranscriber`.
#[peggen]
#[parse(DelimTokenTree)]
pub struct MacroTranscriber;

spaced! {
    /// `MacroInvocation`.
    #[parse(SimplePath "!" DelimTokenTree)]
    pub struct MacroInvocation;

    /// `DelimTokenTree`.
    pub enum DelimTokenTree {
        #[parse("(" (TokenTree ; () ; skipone)* ")")]
        Parens,
        #[parse("[" (TokenTree ; () ; skipone)* "]")]
        Square,
        #[parse("{" (TokenTree ; () ; skipone)* "}")]
        Braces,
    }
}

/// `TokenTree`.
#[peggen]
pub enum TokenTree {
    #[parse(DelimTokenTree)]
    Nested,
    #[parse(Token)]
    Single,
}

spaced! {
    /// `MacroInvocationSemi`.
    pub enum MacroInvocationSemi {
        #[parse(SimplePath "!" "(" (TokenTree ; () ; skipone)* ")" ";")]
        Parens,
        #[parse(SimplePath "!" "[" (TokenTree ; () ; skipone)* "]" ";")]
        Square,
        #[parse(SimplePath "!" "{" (TokenTree ; () ; skipone)* "}")]
        Braces,
    }

    /// `InnerAttribute`.
    #[parse("#" "!" "[" Attr "]")]
    pub struct InnerAttribute;

    /// `OuterAttribute`.
    #[parse("#" "[" Attr "]")]
    pub struct OuterAttribute;

    /// `Attr`.
    pub enum Attr {
        #[parse(SimplePath (AttrInput ; skip)?)]
        Simple,
        #[parse(r"unsafe(?-u:\b)" "(" SimplePath (AttrInput ; skip)? ")")]
        Unsafe,
    }

    /// `AttrInput`.
    pub enum AttrInput {
        #[parse(DelimTokenTree)]
        Tokens,
        #[parse("=" Expression)]
        Equals,
    }
}

/// `Crate`, after a byte order mark and a `SHEBANG`, each if there.
#[peggen(
    space = r"(?x)(?:\p{Pattern_White_Space}|//[^\n]*
            |/\*(?:[^/*]|/+[^/*]|\*+[^/*]|/*/\*(?:[^/*]|/+[^/*]|\*+[^/*])*\*+/)*\*+/)*",
    trim = true,
)]
#[parse(
    (r"\x{FEFF}" ; skip)? (Shebang ; skip)? (InnerAttribute ; () ; skipone)* (Item ; () ; skipone)*
)]
pub struct Crate;

spaced! {
    /// `Item`.
    pub enum Item {
        #[parse((OuterAttribute ; () ; skipone)* VisItem)]
        Plain,
        #[parse((OuterAttribute ; () ; skipone)* MacroItem)]
        Macro,
    }

    /// `VisItem`.
    pub enum VisItem {
        #[parse((Visibility ; skip)? Module)]
        Modules,
        #[parse((Visibility ; skip)? ExternCrate)]
        Linkage,
        #[parse((Visibility ; skip)? UseDeclaration)]
        Imports,
        #[parse((Visibility ; skip)? Function)]
        Routine,
        #[parse((Visibility ; skip)? TypeAlias)]
        Synonym,
        #[parse((Visibility ; skip)? Struct)]
        Records,
        #[parse((Visibility ; skip)? Enumeration)]
        Choices,
        #[parse((Visibility ; skip)? Union)]
        Overlap,
        #[parse((Visibility ; skip)? ConstantItem)]
        Formula,
        #[parse((Visibility ; skip)? StaticItem)]
        Globals,
        #[parse((Visibility ; skip)? Trait)]
        Ability,
        #[parse((Visibility ; skip)? Implementation)]
        Fulfill,
        #[parse((Visibility ; skip)? ExternBlock)]
        Foreign,
    }

    /// `MacroItem`.
    pub enum MacroItem {
        #[parse(MacroInvocationSemi)]
        Invoke,
        #[parse(MacroRulesDefinition)]
        Define,
    }

    /// `Visibility`, `pub` alone last, as it starts the others.
    pub enum Visibility {
        #[parse(r"pub(?-u:\b)" "(" r"crate(?-u:\b)" ")")]
        Crate,
        #[parse(r"pub(?-u:\b)" "(" r"self(?-u:\b)" ")")]
        Local,
        #[parse(r"pub(?-u:\b)" "(" r"super(?-u:\b)" ")")]
        Super,
        #[parse(r"pub(?-u:\b)" "(" r"in(?-u:\b)" SimplePath ")")]
        Scope,
        #[parse(r"pub(?-u:\b)")]
        Every,
    }

    /// `Module`.
    pub enum Module {
        #[parse((r"unsafe(?-u:\b)" ; skip)? r"mod(?-u:\b)" Identifier ";")]
        Outer,
        #[parse(
            (r"unsafe(?-u:\b)" ; skip)? r"mod(?-u:\b)" Identifier
            "{" (InnerAttribute ; () ; skipone)* (Item ; () ; skipone)* "}"
        )]
        Inner,
    }

    /// `ExternCrate`.
    #[parse(r"extern(?-u:\b)" r"crate(?-u:\b)" CrateRef (AsClause ; skip)? ";")]
    pub struct ExternCrate;

    /// `CrateRef`.
    pub enum CrateRef {
        #[parse(Identifier)]
        Named,
        #[parse(r"self(?-u:\b)")]
        Local,
    }

    /// `AsClause`.
    pub enum AsClause {
        #[parse(r"as(?-u:\b)" Identifier)]
        Named,
        #[parse(r"as(?-u:\b)" r"_(?-u:\b)")]
        Blank,
    }

    /// `UseDeclaration`.
    #[parse(r"use(?-u:\b)" UseTree ";")]
    pub struct UseDeclaration;

    /// `UseTree`, the path alone last, as it starts the renames.
    pub enum UseTree {
        #[parse(((SimplePath ; skip)? "::" ; skip)? "*")]
        Every,
        #[parse(
            ((SimplePath ; skip)? "::" ; skip)? "{" ((UseTree ; () ; skipone) "," + ("," ; skip)? ; skip)? "}"
        )]
        Group,
        #[parse(SimplePath r"as(?-u:\b)" Identifier)]
        Named,
        #[parse(SimplePath r"as(?-u:\b)" r"_(?-u:\b)")]
        Blank,
        #[parse(SimplePath)]
        Plain,
    }

    /// `Function`.
    #[parse(
        FunctionQualifiers r"fn(?-u:\b)" Identifier (GenericParams ; skip)? "(" (FunctionParameters ; skip)? ")"
        (FunctionReturnType ; skip)? (WhereClause ; skip)? FunctionBody
    )]
    pub struct Function;

    /// The body of `Function`: a block or `;`.
    pub enum FunctionBody {
        #[parse(BlockExpression)]
        Block,
        #[parse(";")]
        Empty,
    }

    /// `FunctionQualifiers`.
    #[parse(
        (r"const(?-u:\b)" ; skip)? (r"async(?-u:\b)" ; skip)? (ItemSafety ; skip)?
        (r"extern(?-u:\b)" (Abi ; skip)? ; skip)?
    )]
    pub struct FunctionQualifiers;
}

/// `ItemSafety`.
#[peggen]
pub enum ItemSafety {
    #[parse(r"safe(?-u:\b)")]
    Secure,
    #[parse(r"unsafe(?-u:\b)")]
    Unsafe,
}

/// `Abi`.
#[peggen]
pub enum Abi {
    #[parse(StringLiteral)]
    Normal,
    #[parse(RawStringLiteral)]
    Hashed,
}

spaced! {
    /// `FunctionParameters`, the receiver with others first, as the receiver alone starts it.
    pub enum FunctionParameters {
        #[parse(SelfParam "," (FunctionParam ; () ; skipone) "," + ("," ; skip)?)]
        Mixed,
        #[parse(SelfParam ("," ; skip)?)]
        Owner,
        #[parse((FunctionParam ; () ; skipone) "," + ("," ; skip)?)]
        Plain,
    }

    /// `SelfParam`, typed first, as `self` alone starts it.
    pub enum SelfParam {
        #[parse((OuterAttribute ; () ; skipone)* TypedSelf)]
        Typed,
        #[parse((OuterAttribute ; () ; skipone)* ShorthandSelf)]
        Short,
    }

    /// `ShorthandSelf`.
    #[parse(("&" (Lifetime ; skip)? ; skip)? (r"mut(?-u:\b)" ; skip)? r"self(?-u:\b)")]
    pub struct ShorthandSelf;

    /// `TypedSelf`.
    #[parse((r"mut(?-u:\b)" ; skip)? r"self(?-u:\b)" ":" Type)]
    pub struct TypedSelf;

    /// `FunctionParam`.
    pub enum FunctionParam {
        #[parse((OuterAttribute ; () ; skipone)* FunctionParamPattern)]
        Named,
        #[parse((OuterAttribute ; () ; skipone)* "...")]
        Rests,
        #[parse((OuterAttribute ; () ; skipone)* Type)]
        Typed,
    }

    /// `FunctionParamPattern`.
    pub enum FunctionParamPattern {
        #[parse(PatternNoTopAlt ":" Type)]
        Typed,
        #[parse(PatternNoTopAlt ":" "...")]
        Rests,
    }

    /// `FunctionReturnType`.
    #[parse("->" Type)]
    pub struct FunctionReturnType;

    /// `GenericParams`.
    #[parse("<" ((GenericParam ; () ; skipone) "," + ("," ; skip)? ; skip)? ">")]
    pub struct GenericParams;

    /// `GenericParam`.
    pub enum GenericParam {
        #[parse((OuterAttribute ; () ; skipone)* LifetimeParam)]
        Lives,
        #[parse((OuterAttribute ; () ; skipone)* ConstParam)]
        Value,
        #[parse((OuterAttribute ; () ; skipone)* TypeParam)]
        Typed,
    }

    /// `LifetimeParam`.
    #[parse(Lifetime (":" (LifetimeBounds ; skip)? ; skip)?)]
    pub struct LifetimeParam;

    /// `TypeParam`.
    #[parse(Identifier (":" (Bounds ; skip)? ; skip)? ("=" Type ; skip)?)]
    pub struct TypeParam;

    /// `ConstParam`.
    #[parse(r"const(?-u:\b)" Identifier ":" Type ("=" ConstParamDefault ; skip)?)]
    pub struct ConstParam;

    /// The default of `ConstParam`.
    pub enum ConstParamDefault {
        #[parse(BlockExpression)]
        Block,
        #[parse(Identifier)]
        Named,
        #[parse(("-" ; skip)? LiteralExpression)]
        Value,
    }

    /// `WhereClause`.
    #[parse(r"where(?-u:\b)" (WhereClauseItem "," ; () ; skipone)* (WhereClauseItem ; skip)?)]
    pub struct WhereClause;

    /// `WhereClauseItem`.
    pub enum WhereClauseItem {
        #[parse(LifetimeWhereClauseItem)]
        Lives,
        #[parse(TypeBoundWhereClauseItem)]
        Typed,
    }

    /// `LifetimeWhereClauseItem`.
    #[parse(Lifetime ":" (LifetimeBounds ; skip)?)]
    pub struct LifetimeWhereClauseItem;

    /// `TypeBoundWhereClauseItem`.
    #[parse((ForLifetimes ; skip)? Type ":" (Bounds ; skip)?)]
    pub struct TypeBoundWhereClauseItem;

    /// `Implementation`.
    pub enum Implementation {
        #[parse(InherentImpl)]
        Plain,
        #[parse(TraitImpl)]
        Trait,
    }

    /// `InherentImpl`.
    #[parse(
        r"impl(?-u:\b)" (GenericParams ; skip)? Type (WhereClause ; skip)?
        "{" (InnerAttribute ; () ; skipone)* (AssociatedItem ; () ; skipone)* "}"
    )]
    pub struct InherentImpl;

    /// `TraitImpl`.
    #[parse(
        (r"unsafe(?-u:\b)" ; skip)? r"impl(?-u:\b)" (GenericParams ; skip)? ("!" ; skip)? TypePath r"for(?-u:\b)" Type
        (WhereClause ; skip)? "{" (InnerAttribute ; () ; skipone)* (AssociatedItem ; () ; skipone)* "}"
    )]
    pub struct TraitImpl;

    /// `AssociatedItem`.
    pub enum AssociatedItem {
        #[parse((OuterAttribute ; () ; skipone)* MacroInvocationSemi)]
        Macro,
        #[parse((OuterAttribute ; () ; skipone)* (Visibility ; skip)? TypeAlias)]
        Alias,
        #[parse((OuterAttribute ; () ; skipone)* (Visibility ; skip)? ConstantItem)]
        Const,
        #[parse((OuterAttribute ; () ; skipone)* (Visibility ; skip)? Function)]
        Logic,
    }

    /// `Struct`.
    pub enum Struct {
        #[parse(StructStruct)]
        Fields,
        #[parse(TupleStruct)]
        Tuples,
    }

    /// `StructStruct`.
    pub enum StructStruct {
        #[parse(
            r"struct(?-u:\b)" Identifier (GenericParams ; skip)? (WhereClause ; skip)? "{" (StructFields ; skip)? "}"
        )]
        Body,
        #[parse(r"struct(?-u:\b)" Identifier (GenericParams ; skip)? (WhereClause ; skip)? ";")]
        Unit,
    }

    /// `TupleStruct`.
    #[parse(
        r"struct(?-u:\b)" Identifier (GenericParams ; skip)? "(" (TupleFields ; skip)? ")" (WhereClause ; skip)? ";"
    )]
    pub struct TupleStruct;

    /// `StructFields`.
    #[parse((StructField ; () ; skipone) "," + ("," ; skip)?)]
    pub struct StructFields;

    /// `StructField`.
    #[parse((OuterAttribute ; () ; skipone)* (Visibility ; skip)? Identifier ":" Type)]
    pub struct StructField;

    /// `TupleFields`.
    #[parse((TupleField ; () ; skipone) "," + ("," ; skip)?)]
    pub struct TupleFields;

    /// `TupleField`.
    #[parse((OuterAttribute ; () ; skipone)* (Visibility ; skip)? Type)]
    pub struct TupleField;

    /// `Enumeration`.
    #[parse(
        r"enum(?-u:\b)" Identifier (GenericParams ; skip)? (WhereClause ; skip)? "{" (EnumVariants ; skip)? "}"
    )]
    pub struct Enumeration;

    /// `EnumVariants`.
    #[parse((EnumVariant ; () ; skipone) "," + ("," ; skip)?)]
    pub struct EnumVariants;

    /// `EnumVariant`.
    #[parse(
        (OuterAttribute ; () ; skipone)* (Visibility ; skip)? Identifier
        (EnumVariantFields ; skip)? (EnumVariantDiscriminant ; skip)?
    )]
    pub struct EnumVariant;

    /// The fields of `EnumVariant`.
    pub enum EnumVariantFields {
        #[parse(EnumVariantTuple)]
        Tuples,
        #[parse(EnumVariantStruct)]
        Fields,
    }

    /// `EnumVariantTuple`.
    #[parse("(" (TupleFields ; skip)? ")")]
    pub struct EnumVariantTuple;

    /// `EnumVariantStruct`.
    #[parse("{" (StructFields ; skip)? "}")]
    pub struct EnumVariantStruct;

    /// `EnumVariantDiscriminant`.
    #[parse("=" Expression)]
    pub struct EnumVariantDiscriminant;

    /// `Union`.
    #[parse(
        r"union(?-u:\b)" Identifier (GenericParams ; skip)? (WhereClause ; skip)? "{" (StructFields ; skip)? "}"
    )]
    pub struct Union;

    /// `ConstantItem`.
    pub enum ConstantItem {
        #[parse(r"const(?-u:\b)" Identifier ":" Type ("=" Expression ; skip)? ";")]
        Named,
        #[parse(r"const(?-u:\b)" r"_(?-u:\b)" ":" Type ("=" Expression ; skip)? ";")]
        Blank,
    }

    /// `StaticItem`.
    #[parse(
        (ItemSafety ; skip)? r"static(?-u:\b)" (r"mut(?-u:\b)" ; skip)? Identifier ":" Type ("=" Expression ; skip)? ";"
    )]
    pub struct StaticItem;

    /// `Trait`.
    #[parse(
        (r"unsafe(?-u:\b)" ; skip)? r"trait(?-u:\b)" Identifier (GenericParams ; skip)? (":" (Bounds ; skip)? ; skip)?
        (WhereClause ; skip)? "{" (InnerAttribute ; () ; skipone)* (AssociatedItem ; () ; skipone)* "}"
    )]
    pub struct Trait;

    /// `TypeAlias`.
    #[parse(
        r"type(?-u:\b)" Identifier (GenericParams ; skip)? (":" (Bounds ; skip)? ; skip)? (WhereClause ; skip)?
        ("=" Type (WhereClause ; skip)? ; skip)? ";"
    )]
    pub struct TypeAlias;

    /// `ExternBlock`.
    #[parse(
        (r"unsafe(?-u:\b)" ; skip)? r"extern(?-u:\b)" (Abi ; skip)?
        "{" (InnerAttribute ; () ; skipone)* (ExternalItem ; () ; skipone)* "}"
    )]
    pub struct ExternBlock;

    /// `ExternalItem`.
    pub enum ExternalItem {
        #[parse((OuterAttribute ; () ; skipone)* MacroInvocationSemi)]
        Macro,
        #[parse((OuterAttribute ; () ; skipone)* (Visibility ; skip)? StaticItem)]
        Store,
        #[parse((OuterAttribute ; () ; skipone)* (Visibility ; skip)? Function)]
        Logic,
    }

    /// `Statement`, `ExpressionStatement` before `Item`, so a braced macro with `.` or `?` after it goes on as an
    /// expression, as in rustc.
    pub enum Statement {
        #[parse(";")]
        Empty,
        #[parse(ExpressionStatement)]
        Evals,
        #[parse(Item)]
        Items,
        #[parse(LetStatement)]
        Local,
        #[parse((OuterAttribute ; () ; skipone)* MacroInvocationSemi)]
        Macro,
    }

    /// `LetStatement`.
    #[parse(
        (OuterAttribute ; () ; skipone)* r"let(?-u:\b)" PatternNoTopAlt (":" Type ; skip)?
        ("=" Expression (r"else(?-u:\b)" BlockExpression ; skip)? ; skip)? ";"
    )]
    pub struct LetStatement;

    /// `ExpressionStatement`: a `StatementExpression` starts with a block only before `.` or `?`, so the block form
    /// comes second.
    pub enum ExpressionStatement {
        #[parse(StatementExpression ";")]
        Semis,
        #[parse(ExpressionWithBlock (";" ; skip)?)]
        Block,
    }

    /// `Statements`, then the `}` that closes them; the tail expression last.
    pub enum Statements {
        #[parse("}")]
        Close,
        #[parse(Statement Statements)]
        Chain,
        #[parse(StatementExpression "}")]
        Yield,
    }

    /// `Expression` as a statement or a match arm takes it: a block-like expression goes on only through `.` or
    /// `?` (`Chains`), as rustc reads it and the Reference says in prose; else it ends the statement or the arm.
    pub enum StatementExpression {
        /// `TryPropagationExpression`.
        #[parse(
            StatementExpression@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Chains, Tagged, Prefix
            } "?"
        )]
        Bubble,
        /// `AwaitExpression`.
        #[parse(
            StatementExpression@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Chains, Tagged, Prefix
            } "." r"await(?-u:\b)"
        )]
        Awaits,
        /// `MethodCallExpression`.
        #[parse(
            StatementExpression@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Chains, Tagged, Prefix
            } "." PathExprSegment "(" (CallParams ; skip)? ")"
        )]
        Method,
        /// `FieldExpression`.
        #[parse(
            StatementExpression@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Chains, Tagged, Prefix
            } "." Identifier
        )]
        Member,
        /// `TupleIndexingExpression`.
        #[parse(
            StatementExpression@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Chains, Tagged, Prefix
            } "." TupleIndex
        )]
        Select,
        /// `CallExpression`.
        #[parse(
            StatementExpression@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Chains, Tagged, Prefix
            } "(" (CallParams ; skip)? ")"
        )]
        Invoke,
        /// `IndexExpression`.
        #[parse(
            StatementExpression@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Chains, Tagged, Prefix
            } "[" Expression "]"
        )]
        Lookup,
        /// `TypeCastExpression`.
        #[parse(
            StatementExpression@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Chains, Tagged, Prefix
            } r"as(?-u:\b)" TypeNoBounds
        )]
        Coerce,
        /// `Binary` whose right operand ends with a `DotLiteral`.
        #[parse(
            StatementExpression@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Bindot, Binary, Dotted, Atomic, Chains,
                Tagdot, Tagged, Predot, Prefix
            } r"\|\||&&|<<|>>|==|!=|<=|>=|[-+*/%&|^<>]" Expression@{Dotted, Predot}
        )]
        Bindot,
        /// `ArithmeticOrLogicalExpression`, `ComparisonExpression` and `LazyBooleanExpression`.
        #[parse(
            StatementExpression@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Bindot, Binary, Dotted, Atomic, Chains,
                Tagdot, Tagged, Predot, Prefix
            } r"\|\||&&|<<|>>|==|!=|<=|>=|[-+*/%&|^<>]"
            Expression@{Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix}
        )]
        Binary,
        /// `AssignmentExpression` and `CompoundAssignmentExpression`.
        #[parse(StatementExpression AssignmentOperator Expression)]
        Assign,
        /// `FLOAT_LITERAL` as `1.`, by `DotLiteral`.
        #[parse(DotLiteral)]
        Dotted,
        /// The forms in `ExpressionPrimary`.
        #[parse(ExpressionPrimary)]
        Atomic,
        /// `ExpressionWithBlock` without its attributes, then a postfix form led by `.` or `?`.
        #[parse(ExpressionWithBlockNoAttrs ExpressionPostfix)]
        Chains,
        /// `Tagged` whose operand ends with a `DotLiteral`.
        #[parse((OuterAttribute ; () ; skipone)+ Expression@{Dotted, Predot})]
        Tagdot,
        /// Outer attributes before an operand, as `ExpressionWithoutBlock` takes them.
        #[parse(
            (OuterAttribute ; () ; skipone)+
            StatementExpression@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Chains, Tagged, Prefix
            }
        )]
        Tagged,
        /// `Prefix` whose operand ends with a `DotLiteral`.
        #[parse(UnaryOperator Expression@{Dotted, Predot})]
        Predot,
        /// `BorrowExpression`, `DereferenceExpression` and `NegationExpression`.
        #[parse(
            UnaryOperator
            Expression@{Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix}
        )]
        Prefix,
        /// `RangeToExpr` and `RangeToInclusiveExpr`.
        #[parse(
            RangeOperator
            Expression@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Bindot, Binary, Dotted, Atomic, Braced,
                Tagdot, Tagged, Predot, Prefix
            }
        )]
        Before,
        /// `RangeFullExpr`.
        #[parse(RangeOperator)]
        Entire,
        /// `RangeExpr` and `RangeInclusiveExpr`.
        #[parse(
            StatementExpression@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Binary, Atomic, Chains, Tagged, Prefix
            } RangeOperator
            Expression@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Bindot, Binary, Dotted, Atomic, Braced,
                Tagdot, Tagged, Predot, Prefix
            }
        )]
        Ranged,
        /// `RangeFromExpr`.
        #[parse(
            StatementExpression@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Binary, Atomic, Chains, Tagged, Prefix
            } RangeOperator
        )]
        Onward,
        /// `RangeExpr` and `RangeInclusiveExpr` after a `DotLiteral`, whose `.` starts the operator.
        #[parse(
            StatementExpression@{Bindot, Dotted, Tagdot, Predot} _ RangeHalf
            Expression@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Bindot, Binary, Dotted, Atomic, Braced,
                Tagdot, Tagged, Predot, Prefix
            }
        )]
        Halved,
        /// `RangeFromExpr` after a `DotLiteral`, whose `.` starts the operator.
        #[parse(StatementExpression@{Bindot, Dotted, Tagdot, Predot} _ RangeHalf)]
        Halfon,
    }

    /// `Expression`, its operator and postfix forms as variants, as peggen grows a left-recursive call within one
    /// type. A left operand is a group of the variants that bind tighter, so ranges and assignments nest as in pest.
    /// `Halved` and `Halfon` read `1..` as `1.` and a glued `.`; no range starts with `1.`, so `1...2` fails as in
    /// rustc.
    pub enum Expression {
        /// `TryPropagationExpression`.
        #[parse(
            Expression@{Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix}
            "?"
        )]
        Bubble,
        /// `AwaitExpression`.
        #[parse(
            Expression@{Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix}
            "." r"await(?-u:\b)"
        )]
        Awaits,
        /// `MethodCallExpression`.
        #[parse(
            Expression@{Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix}
            "." PathExprSegment "(" (CallParams ; skip)? ")"
        )]
        Method,
        /// `FieldExpression`.
        #[parse(
            Expression@{Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix}
            "." Identifier
        )]
        Member,
        /// `TupleIndexingExpression`.
        #[parse(
            Expression@{Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix}
            "." TupleIndex
        )]
        Select,
        /// `CallExpression`.
        #[parse(
            Expression@{Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix}
            "(" (CallParams ; skip)? ")"
        )]
        Invoke,
        /// `IndexExpression`.
        #[parse(
            Expression@{Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix}
            "[" Expression "]"
        )]
        Lookup,
        /// `TypeCastExpression`.
        #[parse(
            Expression@{Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix}
            r"as(?-u:\b)" TypeNoBounds
        )]
        Coerce,
        /// `Binary` whose right operand ends with a `DotLiteral`.
        #[parse(
            Expression@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Bindot, Binary, Dotted, Atomic, Braced,
                Tagdot, Tagged, Predot, Prefix
            } r"\|\||&&|<<|>>|==|!=|<=|>=|[-+*/%&|^<>]" Expression@{Dotted, Predot}
        )]
        Bindot,
        /// `ArithmeticOrLogicalExpression`, `ComparisonExpression` and `LazyBooleanExpression`.
        #[parse(
            Expression@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Bindot, Binary, Dotted, Atomic, Braced,
                Tagdot, Tagged, Predot, Prefix
            } r"\|\||&&|<<|>>|==|!=|<=|>=|[-+*/%&|^<>]"
            Expression@{Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix}
        )]
        Binary,
        /// `AssignmentExpression` and `CompoundAssignmentExpression`.
        #[parse(Expression AssignmentOperator Expression)]
        Assign,
        /// `FLOAT_LITERAL` as `1.`, by `DotLiteral`.
        #[parse(DotLiteral)]
        Dotted,
        /// The forms in `ExpressionPrimary`.
        #[parse(ExpressionPrimary)]
        Atomic,
        /// `ExpressionWithBlock` without its attributes.
        #[parse(ExpressionWithBlockNoAttrs)]
        Braced,
        /// `Tagged` whose operand ends with a `DotLiteral`.
        #[parse((OuterAttribute ; () ; skipone)+ Expression@{Dotted, Predot})]
        Tagdot,
        /// Outer attributes before an operand, as `ExpressionWithoutBlock` takes them.
        #[parse(
            (OuterAttribute ; () ; skipone)+
            Expression@{Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix}
        )]
        Tagged,
        /// `Prefix` whose operand ends with a `DotLiteral`.
        #[parse(UnaryOperator Expression@{Dotted, Predot})]
        Predot,
        /// `BorrowExpression`, `DereferenceExpression` and `NegationExpression`.
        #[parse(
            UnaryOperator
            Expression@{Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix}
        )]
        Prefix,
        /// `RangeToExpr` and `RangeToInclusiveExpr`.
        #[parse(
            RangeOperator
            Expression@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Bindot, Binary, Dotted, Atomic, Braced,
                Tagdot, Tagged, Predot, Prefix
            }
        )]
        Before,
        /// `RangeFullExpr`.
        #[parse(RangeOperator)]
        Entire,
        /// `RangeExpr` and `RangeInclusiveExpr`.
        #[parse(
            Expression@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Binary, Atomic, Braced, Tagged, Prefix
            } RangeOperator
            Expression@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Bindot, Binary, Dotted, Atomic, Braced,
                Tagdot, Tagged, Predot, Prefix
            }
        )]
        Ranged,
        /// `RangeFromExpr`.
        #[parse(
            Expression@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Binary, Atomic, Braced, Tagged, Prefix
            } RangeOperator
        )]
        Onward,
        /// `RangeExpr` and `RangeInclusiveExpr` after a `DotLiteral`, whose `.` starts the operator.
        #[parse(
            Expression@{Bindot, Dotted, Tagdot, Predot} _ RangeHalf
            Expression@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Bindot, Binary, Dotted, Atomic, Braced,
                Tagdot, Tagged, Predot, Prefix
            }
        )]
        Halved,
        /// `RangeFromExpr` after a `DotLiteral`, whose `.` starts the operator.
        #[parse(Expression@{Bindot, Dotted, Tagdot, Predot} _ RangeHalf)]
        Halfon,
    }

    /// `Expression` except `StructExpression`, as `Expression`; a range ends with `RangeEndExceptStruct`, so
    /// `for i in 0.. {}` loops over `0..`.
    pub enum ExpressionExceptStruct {
        /// `TryPropagationExpression`.
        #[parse(
            ExpressionExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix
            } "?"
        )]
        Bubble,
        /// `AwaitExpression`.
        #[parse(
            ExpressionExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix
            } "." r"await(?-u:\b)"
        )]
        Awaits,
        /// `MethodCallExpression`.
        #[parse(
            ExpressionExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix
            } "." PathExprSegment "(" (CallParams ; skip)? ")"
        )]
        Method,
        /// `FieldExpression`.
        #[parse(
            ExpressionExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix
            } "." Identifier
        )]
        Member,
        /// `TupleIndexingExpression`.
        #[parse(
            ExpressionExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix
            } "." TupleIndex
        )]
        Select,
        /// `CallExpression`.
        #[parse(
            ExpressionExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix
            } "(" (CallParams ; skip)? ")"
        )]
        Invoke,
        /// `IndexExpression`.
        #[parse(
            ExpressionExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix
            } "[" Expression "]"
        )]
        Lookup,
        /// `TypeCastExpression`.
        #[parse(
            ExpressionExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix
            } r"as(?-u:\b)" TypeNoBounds
        )]
        Coerce,
        /// `Binary` whose right operand ends with a `DotLiteral`.
        #[parse(
            ExpressionExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Bindot, Binary, Dotted, Atomic, Braced,
                Tagdot, Tagged, Predot, Prefix
            } r"\|\||&&|<<|>>|==|!=|<=|>=|[-+*/%&|^<>]" ExpressionExceptStruct@{Dotted, Predot}
        )]
        Bindot,
        /// `ArithmeticOrLogicalExpression`, `ComparisonExpression` and `LazyBooleanExpression`.
        #[parse(
            ExpressionExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Bindot, Binary, Dotted, Atomic, Braced,
                Tagdot, Tagged, Predot, Prefix
            } r"\|\||&&|<<|>>|==|!=|<=|>=|[-+*/%&|^<>]"
            ExpressionExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix
            }
        )]
        Binary,
        /// `AssignmentExpression` and `CompoundAssignmentExpression`.
        #[parse(ExpressionExceptStruct AssignmentOperator ExpressionExceptStruct)]
        Assign,
        /// `FLOAT_LITERAL` as `1.`, by `DotLiteral`.
        #[parse(DotLiteral)]
        Dotted,
        /// The forms in `ExpressionPrimaryExceptStruct`.
        #[parse(ExpressionPrimaryExceptStruct)]
        Atomic,
        /// `ExpressionWithBlock` without its attributes.
        #[parse(ExpressionWithBlockNoAttrs)]
        Braced,
        /// `Tagged` whose operand ends with a `DotLiteral`.
        #[parse((OuterAttribute ; () ; skipone)+ ExpressionExceptStruct@{Dotted, Predot})]
        Tagdot,
        /// Outer attributes before an operand, as `ExpressionWithoutBlock` takes them.
        #[parse(
            (OuterAttribute ; () ; skipone)+
            ExpressionExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix
            }
        )]
        Tagged,
        /// `Prefix` whose operand ends with a `DotLiteral`.
        #[parse(UnaryOperator ExpressionExceptStruct@{Dotted, Predot})]
        Predot,
        /// `BorrowExpression`, `DereferenceExpression` and `NegationExpression`.
        #[parse(
            UnaryOperator
            ExpressionExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix
            }
        )]
        Prefix,
        /// `RangeToExpr` and `RangeToInclusiveExpr`.
        #[parse(RangeOperator RangeEndExceptStruct)]
        Before,
        /// `RangeFullExpr`.
        #[parse(RangeOperator)]
        Entire,
        /// `RangeExpr` and `RangeInclusiveExpr`.
        #[parse(
            ExpressionExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Binary, Atomic, Braced, Tagged, Prefix
            } RangeOperator RangeEndExceptStruct
        )]
        Ranged,
        /// `RangeFromExpr`.
        #[parse(
            ExpressionExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Binary, Atomic, Braced, Tagged, Prefix
            } RangeOperator
        )]
        Onward,
        /// `RangeExpr` and `RangeInclusiveExpr` after a `DotLiteral`, whose `.` starts the operator.
        #[parse(ExpressionExceptStruct@{Bindot, Dotted, Tagdot, Predot} _ RangeHalf RangeEndExceptStruct)]
        Halved,
        /// `RangeFromExpr` after a `DotLiteral`, whose `.` starts the operator.
        #[parse(ExpressionExceptStruct@{Bindot, Dotted, Tagdot, Predot} _ RangeHalf)]
        Halfon,
    }

    /// The end of a range in `ExpressionExceptStruct`, which starts with no `{`: `Worded` reads the block
    /// expressions led by a keyword or a label.
    pub enum RangeEndExceptStruct {
        /// `TryPropagationExpression`.
        #[parse(
            RangeEndExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Worded, Tagged, Prefix
            } "?"
        )]
        Bubble,
        /// `AwaitExpression`.
        #[parse(
            RangeEndExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Worded, Tagged, Prefix
            } "." r"await(?-u:\b)"
        )]
        Awaits,
        /// `MethodCallExpression`.
        #[parse(
            RangeEndExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Worded, Tagged, Prefix
            } "." PathExprSegment "(" (CallParams ; skip)? ")"
        )]
        Method,
        /// `FieldExpression`.
        #[parse(
            RangeEndExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Worded, Tagged, Prefix
            } "." Identifier
        )]
        Member,
        /// `TupleIndexingExpression`.
        #[parse(
            RangeEndExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Worded, Tagged, Prefix
            } "." TupleIndex
        )]
        Select,
        /// `CallExpression`.
        #[parse(
            RangeEndExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Worded, Tagged, Prefix
            } "(" (CallParams ; skip)? ")"
        )]
        Invoke,
        /// `IndexExpression`.
        #[parse(
            RangeEndExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Worded, Tagged, Prefix
            } "[" Expression "]"
        )]
        Lookup,
        /// `TypeCastExpression`.
        #[parse(
            RangeEndExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Worded, Tagged, Prefix
            } r"as(?-u:\b)" TypeNoBounds
        )]
        Coerce,
        /// `Binary` whose right operand ends with a `DotLiteral`.
        #[parse(RangeEndExceptStruct r"\|\||&&|<<|>>|==|!=|<=|>=|[-+*/%&|^<>]" ExpressionExceptStruct@{Dotted, Predot})]
        Bindot,
        /// `ArithmeticOrLogicalExpression`, `ComparisonExpression` and `LazyBooleanExpression`.
        #[parse(
            RangeEndExceptStruct r"\|\||&&|<<|>>|==|!=|<=|>=|[-+*/%&|^<>]"
            ExpressionExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix
            }
        )]
        Binary,
        /// `FLOAT_LITERAL` as `1.`, by `DotLiteral`.
        #[parse(DotLiteral)]
        Dotted,
        /// The forms in `ExpressionPrimaryExceptStruct`.
        #[parse(ExpressionPrimaryExceptStruct)]
        Atomic,
        /// The forms of `ExpressionWithBlock` led by a keyword or a label.
        #[parse(ExpressionWithBlockNoAttrs@{Const, Risky, Loops, Check, Cases})]
        Worded,
        /// `Tagged` whose operand ends with a `DotLiteral`.
        #[parse((OuterAttribute ; () ; skipone)+ ExpressionExceptStruct@{Dotted, Predot})]
        Tagdot,
        /// Outer attributes before an operand, as `ExpressionWithoutBlock` takes them.
        #[parse(
            (OuterAttribute ; () ; skipone)+
            ExpressionExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix
            }
        )]
        Tagged,
        /// `Prefix` whose operand ends with a `DotLiteral`.
        #[parse(UnaryOperator ExpressionExceptStruct@{Dotted, Predot})]
        Predot,
        /// `BorrowExpression`, `DereferenceExpression` and `NegationExpression`.
        #[parse(
            UnaryOperator
            ExpressionExceptStruct@{
                Bubble, Awaits, Method, Member, Select, Invoke, Lookup, Coerce, Atomic, Braced, Tagged, Prefix
            }
        )]
        Prefix,
    }

    /// The primary expressions of `ExpressionWithoutBlockNoAttrs`: struct and macro before path, which starts them.
    pub enum ExpressionPrimary {
        #[parse(LiteralExpression)]
        Lexeme,
        #[parse(AsyncBlockExpression)]
        Future,
        #[parse(ClosureExpression)]
        Lambda,
        #[parse(GroupedExpression)]
        Nested,
        #[parse(TupleExpression)]
        Tuples,
        #[parse(ArrayExpression)]
        Arrays,
        #[parse(StructExpression)]
        Record,
        #[parse(MacroInvocation)]
        Expand,
        #[parse(PathExpression)]
        Symbol,
        #[parse(ContinueExpression)]
        Resume,
        #[parse(BreakExpression)]
        Escape,
        #[parse(ReturnExpression)]
        Return,
        #[parse(UnderscoreExpression)]
        Ignore,
    }

    /// `ExpressionPrimary` except `StructExpression`.
    pub enum ExpressionPrimaryExceptStruct {
        #[parse(LiteralExpression)]
        Lexeme,
        #[parse(AsyncBlockExpression)]
        Future,
        #[parse(ClosureExpression)]
        Lambda,
        #[parse(GroupedExpression)]
        Nested,
        #[parse(TupleExpression)]
        Tuples,
        #[parse(ArrayExpression)]
        Arrays,
        #[parse(MacroInvocation)]
        Expand,
        #[parse(PathExpression)]
        Symbol,
        #[parse(ContinueExpression)]
        Resume,
        #[parse(BreakExpression)]
        Escape,
        #[parse(ReturnExpression)]
        Return,
        #[parse(UnderscoreExpression)]
        Ignore,
    }

    /// The postfix forms of `TryPropagationExpression` to `FieldExpression` without their `Expression`, after a
    /// block-like expression in `StatementExpression`.
    pub enum ExpressionPostfix {
        /// `TryPropagationExpression`.
        #[parse("?")]
        Bubble,
        /// `AwaitExpression`.
        #[parse("." r"await(?-u:\b)")]
        Awaits,
        /// `MethodCallExpression`.
        #[parse("." PathExprSegment "(" (CallParams ; skip)? ")")]
        Method,
        /// `FieldExpression`.
        #[parse("." Identifier)]
        Member,
        /// `TupleIndexingExpression`.
        #[parse("." TupleIndex)]
        Select,
    }

    /// `ExpressionWithBlock`.
    #[parse((OuterAttribute ; () ; skipone)* ExpressionWithBlockNoAttrs)]
    pub struct ExpressionWithBlock;

    /// `ExpressionWithBlockNoAttrs`.
    pub enum ExpressionWithBlockNoAttrs {
        #[parse(BlockExpression)]
        Block,
        #[parse(ConstBlockExpression)]
        Const,
        #[parse(UnsafeBlockExpression)]
        Risky,
        #[parse(LoopExpression)]
        Loops,
        #[parse(IfExpression)]
        Check,
        #[parse(MatchExpression)]
        Cases,
    }

    /// The prefix operators: `BorrowExpression`, `DereferenceExpression`, `NegationExpression` without their
    /// `Expression`.
    pub enum UnaryOperator {
        #[parse(BorrowExpression)]
        Borrow,
        #[parse(DereferenceExpression)]
        Follow,
        #[parse(NegationExpression)]
        Negate,
    }

    /// `BorrowExpression` without its `Expression`; `&&` is two of it.
    #[parse("&" (BorrowModifier ; skip)?)]
    pub struct BorrowExpression;

    /// What may follow `&` in `BorrowExpression`.
    pub enum BorrowModifier {
        #[parse(r"raw(?-u:\b)" r"(?:const|mut)(?-u:\b)")]
        RawPtr,
        #[parse(r"mut(?-u:\b)")]
        Unique,
    }
}

/// `DereferenceExpression` without its `Expression`.
#[peggen]
#[parse("*")]
pub struct DereferenceExpression;

/// `NegationExpression` without its `Expression`.
#[peggen]
#[parse(r"[-!]")]
pub struct NegationExpression;

/// The operators of `AssignmentExpression` and `CompoundAssignmentExpression`.
#[peggen]
#[parse(r"<<=|>>=|\+=|-=|\*=|/=|%=|&=|\|=|\^=|=")]
pub struct AssignmentOperator;

/// The operators of `RangeExpression`.
#[peggen]
#[parse(r"\.\.=|\.\.")]
pub struct RangeOperator;

/// The second `.` of `..` or `..=`, after a `DotLiteral`.
#[peggen]
#[parse(r"\.=|\.")]
pub struct RangeHalf;

spaced! {
    /// `CallParams`.
    #[parse((Expression ; () ; skipone) "," + ("," ; skip)?)]
    pub struct CallParams;
}

/// `LiteralExpression`, `FLOAT_LITERAL` before `INTEGER_LITERAL`, which starts it.
#[peggen]
pub enum LiteralExpression {
    #[parse(CharLiteral)]
    OneChar,
    #[parse(StringLiteral)]
    Strings,
    #[parse(RawStringLiteral)]
    RawText,
    #[parse(ByteLiteral)]
    OneByte,
    #[parse(ByteStringLiteral)]
    ByteRun,
    #[parse(RawByteStringLiteral)]
    RawByte,
    #[parse(CStringLiteral)]
    CString,
    #[parse(RawCStringLiteral)]
    RawCStr,
    #[parse(FloatLiteral)]
    Floated,
    #[parse(IntegerLiteral)]
    Integer,
    #[parse(r"true(?-u:\b)")]
    Affirms,
    #[parse(r"false(?-u:\b)")]
    Denials,
}

spaced! {
    /// `PathExpression`.
    pub enum PathExpression {
        #[parse(PathInExpression)]
        Normal,
        #[parse(QualifiedPathInExpression)]
        Scoped,
    }

    /// `BlockExpression`; `Statements` takes its `}`.
    #[parse("{" (InnerAttribute ; () ; skipone)* Statements)]
    pub struct BlockExpression;

    /// `AsyncBlockExpression`.
    #[parse(r"async(?-u:\b)" (r"move(?-u:\b)" ; skip)? BlockExpression)]
    pub struct AsyncBlockExpression;

    /// `ConstBlockExpression`.
    #[parse(r"const(?-u:\b)" BlockExpression)]
    pub struct ConstBlockExpression;

    /// `UnsafeBlockExpression`.
    #[parse(r"unsafe(?-u:\b)" BlockExpression)]
    pub struct UnsafeBlockExpression;

    /// `ArrayExpression`.
    #[parse("[" (ArrayElements ; skip)? "]")]
    pub struct ArrayExpression;

    /// `ArrayElements`, the repeated form first, as a list starts it.
    pub enum ArrayElements {
        #[parse(Expression ";" Expression)]
        Repeat,
        #[parse((Expression ; () ; skipone) "," + ("," ; skip)?)]
        Listed,
    }

    /// `GroupedExpression`.
    #[parse("(" Expression ")")]
    pub struct GroupedExpression;

    /// `TupleExpression`.
    #[parse("(" (TupleElements ; skip)? ")")]
    pub struct TupleExpression;

    /// `TupleElements`.
    #[parse((Expression "," ; () ; skipone)+ (Expression ; skip)?)]
    pub struct TupleElements;

    /// `StructExpression`.
    #[parse(PathInExpression "{" (StructExpressionBody ; skip)? "}")]
    pub struct StructExpression;

    /// What `StructExpression` holds between its braces.
    pub enum StructExpressionBody {
        #[parse(StructExprFields)]
        List,
        #[parse(StructBase)]
        Base,
    }

    /// `StructExprFields`.
    #[parse((StructExprField ; () ; skipone) "," + ("," (StructBase ; skip)? ; skip)?)]
    pub struct StructExprFields;

    /// `StructExprField`, the shorthand last, as it starts the others.
    pub enum StructExprField {
        #[parse((OuterAttribute ; () ; skipone)* Identifier ":" Expression)]
        Named,
        #[parse((OuterAttribute ; () ; skipone)* TupleIndex ":" Expression)]
        Index,
        #[parse((OuterAttribute ; () ; skipone)* Identifier)]
        Short,
    }

    /// `StructBase`.
    #[parse(".." Expression)]
    pub struct StructBase;

    /// `ClosureExpression`, its parameters inline, so a call of it eats `|` before it can call `Expression`.
    pub enum ClosureExpression {
        #[parse((r"async(?-u:\b)" ; skip)? (r"move(?-u:\b)" ; skip)? "||" ClosureBody)]
        Empty,
        #[parse((r"async(?-u:\b)" ; skip)? (r"move(?-u:\b)" ; skip)? "|" (ClosureParameters ; skip)? "|" ClosureBody)]
        Lists,
    }

    /// The body of `ClosureExpression`, the typed form first, as `->` starts no expression.
    pub enum ClosureBody {
        #[parse("->" TypeNoBounds BlockExpression)]
        Typed,
        #[parse(Expression)]
        Plain,
    }

    /// `ClosureParameters`.
    #[parse((ClosureParam ; () ; skipone) "," + ("," ; skip)?)]
    pub struct ClosureParameters;

    /// `ClosureParam`.
    #[parse((OuterAttribute ; () ; skipone)* PatternNoTopAlt (":" Type ; skip)?)]
    pub struct ClosureParam;

    /// `LoopExpression`.
    pub enum LoopExpression {
        #[parse((LoopLabel ; skip)? InfiniteLoopExpression)]
        Endless,
        #[parse((LoopLabel ; skip)? PredicateLoopExpression)]
        Guarded,
        #[parse((LoopLabel ; skip)? IteratorLoopExpression)]
        Iterate,
        #[parse(LoopLabel LabelBlockExpression)]
        Labeled,
    }

    /// `InfiniteLoopExpression`.
    #[parse(r"loop(?-u:\b)" BlockExpression)]
    pub struct InfiniteLoopExpression;

    /// `PredicateLoopExpression`.
    #[parse(r"while(?-u:\b)" Conditions BlockExpression)]
    pub struct PredicateLoopExpression;

    /// `IteratorLoopExpression`.
    #[parse(r"for(?-u:\b)" Pattern r"in(?-u:\b)" ExpressionExceptStruct BlockExpression)]
    pub struct IteratorLoopExpression;

    /// `LoopLabel`.
    #[parse(LifetimeOrLabel ":")]
    pub struct LoopLabel;

    /// `LabelBlockExpression`.
    #[parse(BlockExpression)]
    pub struct LabelBlockExpression;

    /// `BreakExpression`.
    #[parse(r"break(?-u:\b)" (LifetimeOrLabel ; skip)? (Expression ; skip)?)]
    pub struct BreakExpression;

    /// `ContinueExpression`.
    #[parse(r"continue(?-u:\b)" (LifetimeOrLabel ; skip)?)]
    pub struct ContinueExpression;

    /// `ReturnExpression`.
    #[parse(r"return(?-u:\b)" (Expression ; skip)?)]
    pub struct ReturnExpression;
}

/// `UnderscoreExpression`.
#[peggen]
#[parse(r"_(?-u:\b)")]
pub struct UnderscoreExpression;

spaced! {
    /// `IfExpression`.
    #[parse(r"if(?-u:\b)" Conditions BlockExpression (r"else(?-u:\b)" ElseBranch ; skip)?)]
    pub struct IfExpression;

    /// What follows `else` in `IfExpression`.
    pub enum ElseBranch {
        #[parse(BlockExpression)]
        Block,
        #[parse(IfExpression)]
        Again,
    }

    /// `Conditions` as `LetChain` alone, which holds a lone expression too: the expression first would leave `&&`.
    #[parse(LetChain)]
    pub struct Conditions;

    /// `LetChain`.
    #[parse((LetChainCondition ; () ; skipone) "&&" +)]
    pub struct LetChain;

    /// `LetChainCondition`, `let` first, as no expression starts with it.
    pub enum LetChainCondition {
        #[parse((OuterAttribute ; () ; skipone)* r"let(?-u:\b)" Pattern "=" Scrutinee)]
        Bind,
        #[parse(ExpressionExceptStruct)]
        Test,
    }

    /// `MatchExpression`; `MatchArms` takes its `}`.
    #[parse(r"match(?-u:\b)" Scrutinee "{" (InnerAttribute ; () ; skipone)* MatchArms)]
    pub struct MatchExpression;

    /// `Scrutinee`.
    #[parse(ExpressionExceptStruct)]
    pub struct Scrutinee;

    /// `MatchArms`, then the `}` that closes them: a block-like arm first, so `StatementExpression` ends the others.
    pub enum MatchArms {
        #[parse("}")]
        Close,
        #[parse(MatchArm "=>" ExpressionWithBlock ("," ; skip)? MatchArms)]
        Block,
        #[parse(MatchArm "=>" StatementExpression "," MatchArms)]
        Comma,
        #[parse(MatchArm "=>" StatementExpression "}")]
        Final,
    }

    /// `MatchArm`.
    #[parse((OuterAttribute ; () ; skipone)* Pattern (MatchArmGuard ; skip)?)]
    pub struct MatchArm;

    /// `MatchArmGuard`.
    #[parse(r"if(?-u:\b)" MatchConditions)]
    pub struct MatchArmGuard;

    /// `MatchConditions` as `MatchGuardChain` alone, as `Conditions`.
    #[parse(MatchGuardChain)]
    pub struct MatchConditions;

    /// `MatchGuardChain`.
    #[parse((MatchGuardCondition ; () ; skipone) "&&" +)]
    pub struct MatchGuardChain;

    /// `MatchGuardCondition`, `let` first.
    pub enum MatchGuardCondition {
        #[parse((OuterAttribute ; () ; skipone)* r"let(?-u:\b)" Pattern "=" MatchGuardScrutinee)]
        Bind,
        #[parse(Expression)]
        Test,
    }

    /// `MatchGuardScrutinee`.
    #[parse(Expression)]
    pub struct MatchGuardScrutinee;

    /// `SimplePath`.
    #[parse(("::" ; skip)? (SimplePathSegment ; () ; skipone) "::" +)]
    pub struct SimplePath;
}

/// `SimplePathSegment`.
#[peggen]
pub enum SimplePathSegment {
    #[parse(Identifier)]
    Ordinary,
    #[parse(r"super(?-u:\b)")]
    Ancestor,
    #[parse(r"self(?-u:\b)")]
    Instance,
    #[parse(r"crate(?-u:\b)")]
    RootPath,
    #[parse(r"\$crate(?-u:\b)")]
    Hygienic,
}

spaced! {
    /// `PathInExpression`.
    #[parse(("::" ; skip)? (PathExprSegment ; () ; skipone) "::" +)]
    pub struct PathInExpression;

    /// `PathExprSegment`.
    #[parse(PathIdentSegment ("::" GenericArgs ; skip)?)]
    pub struct PathExprSegment;
}

/// `PathIdentSegment`.
#[peggen]
pub enum PathIdentSegment {
    #[parse(Identifier)]
    Ordinary,
    #[parse(r"super(?-u:\b)")]
    Ancestor,
    #[parse(r"self(?-u:\b)")]
    Instance,
    #[parse(r"Self(?-u:\b)")]
    SelfType,
    #[parse(r"crate(?-u:\b)")]
    RootPath,
    #[parse(r"\$crate(?-u:\b)")]
    Hygienic,
}

spaced! {
    /// `GenericArgs`.
    pub enum GenericArgs {
        #[parse("<" (GenericArgList ; skip)? ">")]
        Angled,
        #[parse("(" (TypeList ; skip)? ")" ("->" TypeNoBounds ; skip)?)]
        Parens,
    }

    /// `GenericArgList`.
    #[parse((GenericArg ; () ; skipone) "," + ("," ; skip)?)]
    pub struct GenericArgList;

    /// `TypeList`.
    #[parse((Type ; () ; skipone) "," + ("," ; skip)?)]
    pub struct TypeList;

    /// `GenericArg`: binding and bounds before `Type`, which takes their `TypePathSegment`.
    pub enum GenericArg {
        #[parse(Lifetime)]
        Region,
        #[parse(GenericArgsConst)]
        Valued,
        #[parse(GenericArgsBinding)]
        Equals,
        #[parse(GenericArgsBounds)]
        Bounds,
        #[parse(Type)]
        Typing,
    }

    /// `GenericArgsConst`, its path form read as a type.
    pub enum GenericArgsConst {
        #[parse(BlockExpression)]
        Block,
        #[parse(LiteralExpression)]
        Value,
        #[parse("-" LiteralExpression)]
        Minus,
    }

    /// `GenericArgsBinding`.
    #[parse(TypePathSegment "=" Type)]
    pub struct GenericArgsBinding;

    /// `GenericArgsBounds` with at least one bound, so `S::Ok` stays a type: a bound never starts with `:` alone.
    #[parse(TypePathSegment ":" Bounds)]
    pub struct GenericArgsBounds;

    /// `QualifiedPathInExpression`.
    #[parse(QualifiedPathType ("::" PathExprSegment ; () ; skipone)+)]
    pub struct QualifiedPathInExpression;

    /// `QualifiedPathType`.
    #[parse("<" Type (r"as(?-u:\b)" TypePath ; skip)? ">")]
    pub struct QualifiedPathType;

    /// `QualifiedPathInType`.
    #[parse(QualifiedPathType ("::" TypePathSegment ; () ; skipone)+)]
    pub struct QualifiedPathInType;

    /// `TypePath`.
    #[parse(("::" ; skip)? (TypePathSegment ; () ; skipone) "::" +)]
    pub struct TypePath;

    /// `TypePathSegment`.
    #[parse(PathIdentSegment (("::" ; skip)? GenericArgs ; skip)?)]
    pub struct TypePathSegment;

    /// `Pattern`.
    #[parse(("|" ; skip)? (PatternNoTopAlt ; () ; skipone) "|" +)]
    pub struct Pattern;

    /// `PatternNoTopAlt`, ranges first, as a bound starts them.
    pub enum PatternNoTopAlt {
        #[parse(ObsoleteRangePattern)]
        Legacy,
        #[parse(ModernRangePattern)]
        Ranged,
        #[parse(PatternWithoutModernRange)]
        Single,
    }

    /// `PatternWithoutModernRange`, struct, tuple struct, macro and longer paths before `IdentifierPattern`, which
    /// starts them; `ObsoleteRangePattern` is in `PatternNoTopAlt`.
    pub enum PatternWithoutModernRange {
        #[parse(LiteralPattern)]
        Literal,
        #[parse(StructPattern)]
        Records,
        #[parse(TupleStructPattern)]
        Ordered,
        #[parse(MacroInvocation)]
        Expands,
        #[parse(PathPattern)]
        Pathway,
        #[parse(IdentifierPattern)]
        Binding,
        #[parse(WildcardPattern)]
        Ignored,
        #[parse(RestPattern)]
        Remains,
        #[parse(ReferencePattern)]
        Pointer,
        #[parse(TuplePattern)]
        Product,
        #[parse(GroupedPattern)]
        Grouped,
        #[parse(SlicePattern)]
        Slicing,
    }

    /// `LiteralPattern`.
    #[parse(("-" ; skip)? LiteralExpression)]
    pub struct LiteralPattern;

    /// `IdentifierPattern`.
    #[parse((r"ref(?-u:\b)" ; skip)? (r"mut(?-u:\b)" ; skip)? Identifier ("@" PatternNoTopAlt ; skip)?)]
    pub struct IdentifierPattern;
}

/// `WildcardPattern`.
#[peggen]
#[parse(r"_(?-u:\b)")]
pub struct WildcardPattern;

/// `RestPattern`.
#[peggen]
#[parse("..")]
pub struct RestPattern;

spaced! {
    /// `ModernRangePattern`, inclusive first, as `..` starts `..=`.
    pub enum ModernRangePattern {
        #[parse(RangeInclusivePattern)]
        Closed,
        #[parse(RangeExclusivePattern)]
        HalfUp,
        #[parse(RangeFromPattern)]
        Onward,
        #[parse(RangeToInclusivePattern)]
        UpThru,
        #[parse(RangeToExclusivePattern)]
        UpOpen,
    }

    /// `RangeInclusivePattern`.
    #[parse(RangePatternBound "..=" RangePatternBound)]
    pub struct RangeInclusivePattern;

    /// `RangeExclusivePattern`.
    #[parse(RangePatternBound ".." RangePatternBound)]
    pub struct RangeExclusivePattern;

    /// `RangeFromPattern`.
    #[parse(RangePatternBound "..")]
    pub struct RangeFromPattern;

    /// `RangeToInclusivePattern`.
    #[parse("..=" RangePatternBound)]
    pub struct RangeToInclusivePattern;

    /// `RangeToExclusivePattern`.
    #[parse(".." RangePatternBound)]
    pub struct RangeToExclusivePattern;

    /// `ObsoleteRangePattern`.
    #[parse(RangePatternBound "..." RangePatternBound)]
    pub struct ObsoleteRangePattern;

    /// `RangePatternBound`.
    pub enum RangePatternBound {
        #[parse(LiteralPattern)]
        Value,
        #[parse(PathExpression)]
        Named,
    }

    /// `ReferencePattern`; `&&` is two of it.
    #[parse("&" (r"mut(?-u:\b)" ; skip)? PatternWithoutModernRange)]
    pub struct ReferencePattern;

    /// `StructPattern`.
    #[parse(PathInExpression "{" (StructPatternElements ; skip)? "}")]
    pub struct StructPattern;

    /// `StructPatternElements`.
    pub enum StructPatternElements {
        #[parse(StructPatternFields ("," (StructPatternEtCetera ; skip)? ; skip)?)]
        Fields,
        #[parse(StructPatternEtCetera)]
        Others,
    }

    /// `StructPatternFields`.
    #[parse((StructPatternField ; () ; skipone) "," +)]
    pub struct StructPatternFields;

    /// `StructPatternField`.
    pub enum StructPatternField {
        #[parse((OuterAttribute ; () ; skipone)* TupleIndex ":" Pattern)]
        Index,
        #[parse((OuterAttribute ; () ; skipone)* Identifier ":" Pattern)]
        Named,
        #[parse((OuterAttribute ; () ; skipone)* (r"ref(?-u:\b)" ; skip)? (r"mut(?-u:\b)" ; skip)? Identifier)]
        Short,
    }
}

/// `StructPatternEtCetera`.
#[peggen]
#[parse("..")]
pub struct StructPatternEtCetera;

spaced! {
    /// `TupleStructPattern`.
    #[parse(PathInExpression "(" (TupleStructItems ; skip)? ")")]
    pub struct TupleStructPattern;

    /// `TupleStructItems`.
    #[parse((Pattern ; () ; skipone) "," + ("," ; skip)?)]
    pub struct TupleStructItems;

    /// `TuplePattern`.
    #[parse("(" (TuplePatternItems ; skip)? ")")]
    pub struct TuplePattern;

    /// `TuplePatternItems`, longest first.
    pub enum TuplePatternItems {
        #[parse(Pattern "," (Pattern ; () ; skipone) "," + ("," ; skip)?)]
        Many,
        #[parse(Pattern ",")]
        Once,
        #[parse(RestPattern)]
        Rest,
    }

    /// `GroupedPattern`.
    #[parse("(" Pattern ")")]
    pub struct GroupedPattern;

    /// `SlicePattern`.
    #[parse("[" (SlicePatternItems ; skip)? "]")]
    pub struct SlicePattern;

    /// `SlicePatternItems`.
    #[parse((Pattern ; () ; skipone) "," + ("," ; skip)?)]
    pub struct SlicePatternItems;

    /// `PathPattern`, but one bare segment, which `IdentifierPattern` reads.
    pub enum PathPattern {
        #[parse(QualifiedPathInExpression)]
        Scoped,
        #[parse("::" (PathExprSegment ; () ; skipone) "::" +)]
        Global,
        #[parse(PathExprSegment ("::" PathExprSegment ; () ; skipone)+)]
        Nested,
    }

    /// `Type`: impl first, macros before bare bounds, which take their path, and bounds before `TypeNoBounds`, so a `+`
    /// after a path goes on as a bound.
    pub enum Type {
        #[parse(ImplTraitType)]
        Opaque,
        #[parse(TypeNoBounds@{Expand})]
        Expand,
        #[parse(TraitObjectType)]
        Object,
        #[parse(TypeNoBounds)]
        Simple,
    }

    /// `TypeNoBounds`, `MacroInvocation` before the paths, which start it.
    pub enum TypeNoBounds {
        #[parse(ParenthesizedType)]
        Nested,
        #[parse(ImplTraitTypeOneBound)]
        Opaque,
        #[parse(MacroInvocation)]
        Expand,
        #[parse(TraitObjectTypeOneBound)]
        Object,
        #[parse(TypePath)]
        Naming,
        #[parse(TupleType)]
        Tuples,
        #[parse(NeverType)]
        Bottom,
        #[parse(RawPointerType)]
        Hazard,
        #[parse(ReferenceType)]
        Borrow,
        #[parse(ArrayType)]
        Arrays,
        #[parse(SliceType)]
        Slices,
        #[parse(InferredType)]
        Infers,
        #[parse(QualifiedPathInType)]
        Scoped,
        #[parse(BareFunctionType)]
        FnType,
    }

    /// `ParenthesizedType`.
    #[parse("(" Type ")")]
    pub struct ParenthesizedType;

    /// `ImplTraitType`.
    #[parse(r"impl(?-u:\b)" Bounds)]
    pub struct ImplTraitType;

    /// `ImplTraitTypeOneBound`.
    #[parse(r"impl(?-u:\b)" TraitBound)]
    pub struct ImplTraitTypeOneBound;

    /// `TraitObjectType`.
    pub enum TraitObjectType {
        #[parse(r"dyn(?-u:\b)" Bounds)]
        Keyed,
        #[parse(Bounds)]
        Plain,
    }

    /// `TraitObjectTypeOneBound`.
    pub enum TraitObjectTypeOneBound {
        #[parse(r"dyn(?-u:\b)" TraitBound)]
        Keyed,
        #[parse(TraitBound)]
        Plain,
    }

    /// `TupleType`.
    pub enum TupleType {
        #[parse("(" ")")]
        Unit,
        #[parse("(" (Type "," ; () ; skipone)+ (Type ; skip)? ")")]
        List,
    }
}

/// `NeverType`.
#[peggen]
#[parse("!")]
pub struct NeverType;

spaced! {
    /// `RawPointerType`.
    #[parse("*" r"(?:mut|const)(?-u:\b)" TypeNoBounds)]
    pub struct RawPointerType;

    /// `ReferenceType`; `&&` is two of it.
    #[parse("&" (Lifetime ; skip)? (r"mut(?-u:\b)" ; skip)? TypeNoBounds)]
    pub struct ReferenceType;

    /// `ArrayType`.
    #[parse("[" Type ";" Expression "]")]
    pub struct ArrayType;

    /// `SliceType`.
    #[parse("[" Type "]")]
    pub struct SliceType;
}

/// `InferredType`.
#[peggen]
#[parse(r"_(?-u:\b)")]
pub struct InferredType;

spaced! {
    /// `BareFunctionType`.
    #[parse(
        (ForLifetimes ; skip)? FunctionTypeQualifiers r"fn(?-u:\b)"
        "(" (FunctionParametersMaybeNamedVariadic ; skip)? ")" (BareFunctionReturnType ; skip)?
    )]
    pub struct BareFunctionType;

    /// `FunctionTypeQualifiers`.
    #[parse((r"unsafe(?-u:\b)" ; skip)? (r"extern(?-u:\b)" (Abi ; skip)? ; skip)?)]
    pub struct FunctionTypeQualifiers;

    /// `BareFunctionReturnType`.
    #[parse("->" TypeNoBounds)]
    pub struct BareFunctionReturnType;

    /// `FunctionParametersMaybeNamedVariadic`, variadic first, as the plain list starts it.
    pub enum FunctionParametersMaybeNamedVariadic {
        #[parse(MaybeNamedFunctionParametersVariadic)]
        Spread,
        #[parse(MaybeNamedFunctionParameters)]
        Normal,
    }

    /// `MaybeNamedFunctionParameters`.
    #[parse((MaybeNamedParam ; () ; skipone) "," + ("," ; skip)?)]
    pub struct MaybeNamedFunctionParameters;

    /// `MaybeNamedParam`, the name as a variant of its own, so `libc::size_t` falls back to a type.
    pub enum MaybeNamedParam {
        #[parse((OuterAttribute ; () ; skipone)* MaybeNamedParamName ":" Type)]
        Named,
        #[parse((OuterAttribute ; () ; skipone)* Type)]
        Plain,
    }
}

/// The name of `MaybeNamedParam`.
#[peggen]
pub enum MaybeNamedParamName {
    #[parse(Identifier)]
    Named,
    #[parse(r"_(?-u:\b)")]
    Blank,
}

spaced! {
    /// `MaybeNamedFunctionParametersVariadic`.
    #[parse((MaybeNamedParam "," ; () ; skipone)+ (OuterAttribute ; () ; skipone)* "...")]
    pub struct MaybeNamedFunctionParametersVariadic;

    /// `Bounds`.
    #[parse((Bound ; () ; skipone) "+" + ("+" ; skip)?)]
    pub struct Bounds;

    /// `Bound`.
    pub enum Bound {
        #[parse(Lifetime)]
        Lives,
        #[parse(TraitBound)]
        Trait,
        #[parse(UseBound)]
        Using,
    }

    /// `TraitBound`.
    pub enum TraitBound {
        #[parse((TraitBoundModifier ; skip)? TypePath)]
        Plain,
        #[parse("(" (TraitBoundModifier ; skip)? TypePath ")")]
        Paren,
    }

    /// The modifier of `TraitBound`.
    pub enum TraitBoundModifier {
        #[parse("?")]
        Maybe,
        #[parse(ForLifetimes)]
        Every,
    }

    /// `LifetimeBounds`.
    #[parse((Lifetime "+" ; () ; skipone)* (Lifetime ; skip)?)]
    pub struct LifetimeBounds;
}

/// `Lifetime`.
#[peggen]
pub enum Lifetime {
    #[parse(LifetimeOrLabel)]
    Label,
    #[parse(r"'static(?-u:\b)")]
    Whole,
    #[parse(r"'_(?-u:\b)")]
    Elide,
}

spaced! {
    /// `UseBound`.
    #[parse(r"use(?-u:\b)" UseBoundGenericArgs)]
    pub struct UseBound;

    /// `UseBoundGenericArgs`.
    pub enum UseBoundGenericArgs {
        #[parse("<" ">")]
        Empty,
        #[parse("<" (UseBoundGenericArg ; () ; skipone) "," + ("," ; skip)? ">")]
        Lists,
    }
}

/// `UseBoundGenericArg`.
#[peggen]
pub enum UseBoundGenericArg {
    #[parse(Lifetime)]
    Lives,
    #[parse(Identifier)]
    Named,
    #[parse(r"Self(?-u:\b)")]
    Typed,
}

spaced! {
    /// `ForLifetimes`.
    #[parse(r"for(?-u:\b)" GenericParams)]
    pub struct ForLifetimes;

}

#[cfg(test)]
mod correct {
    use super::*;
    use super::fixture::{edit, pestok, sample, spread, unstable};

    /// A differential test against syn and pest, over 3 MB of `.rs` files from the cargo registry picked by a fixed
    /// seed: each parses here iff it parses with `rust.pest`, and each that syn reads parses here unless it holds an
    /// unstable feature. Passes when the registry holds no sources.
    #[test]
    fn registry() {
        let failed = spread(&sample(0x9E37_79B9_7F4A_7C15, 3 << 20), |(path, text)| {
            let ours = peggen::parse::<Crate, ()>(text, &mut ()).is_ok();
            let agree = ours == pestok(text);
            let reads = ours || unstable(text) || syn::parse_file(text).is_err();
            (!agree || !reads).then(|| path.display().to_string())
        });
        assert!(failed.is_empty(), "{failed:#?}");
    }

    /// Three random edits of each of 1 MB of registry files, which drop a punctuation, drop a word, or double a
    /// punctuation: each parses here iff it parses with `rust.pest`, unless it holds `:::`, which peggen reads as
    /// `:` and `::`, as it has no token for a lone `:`.
    #[test]
    fn mutants() {
        let mut seed = 0x2545_F491_4F6C_DD1D;
        let mut edits = Vec::new();
        for (path, text) in sample(seed, 1 << 20) {
            for kind in 0..3 {
                if let Some((mutant, spot)) = edit(&text, kind, &mut seed) {
                    let line = mutant[..spot].matches('\n').count() + 1;
                    edits.push((format!("{}:{line}", path.display()), mutant));
                }
            }
        }
        let failed = spread(&edits, |(place, mutant)| {
            let ours = peggen::parse::<Crate, ()>(mutant, &mut ()).is_ok();
            (ours != pestok(mutant) && !mutant.contains(":::")).then(|| place.clone())
        });
        assert!(failed.is_empty(), "{failed:#?}");
    }
}

#[cfg(test)]
mod profile {
    use super::*;
    use super::fixture::{pestok, sample, unstable};
    use std::time::Instant;

    /// As `correct::registry` over every registry file; prints both parsers' throughput in MB/s over the files
    /// that parse, each file's best of 3 runs, on one thread. Run with `taskset -c 2 cargo test --release -p
    /// peggen-examples rust::profile -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn benchmark() {
        let files = sample(0x9E37_79B9_7F4A_7C15, usize::MAX);
        let best = |run: &dyn Fn() -> bool| {
            (0..3).map(|_| {
                let start = Instant::now();
                std::hint::black_box(run());
                start.elapsed().as_secs_f64()
            }).fold(f64::INFINITY, f64::min)
        };
        let task = move || {
            let (mut count, mut size, mut ours, mut theirs, mut failed) = (0, 0, 0.0, 0.0, Vec::new());
            for (path, text) in &files {
                let parsed = peggen::parse::<Crate, ()>(text, &mut ()).is_ok();
                if parsed != pestok(text) || !(parsed || unstable(text) || syn::parse_file(text).is_err()) {
                    failed.push(path.display().to_string());
                }
                if parsed {
                    (count, size) = (count + 1, size + text.len());
                    ours += best(&|| peggen::parse::<Crate, ()>(text, &mut ()).is_ok());
                    theirs += best(&|| pestok(text));
                }
            }
            assert!(failed.is_empty(), "{failed:#?}");
            let size = size as f64 / 1e6;
            println!("{:<8} {:>8} {:>12} {:>10} {:>8}", "files", "MB", "peggen MB/s", "pest MB/s", "ratio");
            println!("{count:<8} {size:>8.1} {:>12.1} {:>10.1} {:>8.2}", size / ours, size / theirs, theirs / ours);
        };
        let thread = std::thread::Builder::new().stack_size(1 << 30).spawn(task);
        let thread = thread.expect("peggen: the system starts a thread");
        thread.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic));
    }
}

#[cfg(test)]
mod fixture {
    use crate::rustpest::{Rule, RustParser};
    use pest::Parser;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// The bytes an edit drops or doubles as a punctuation.
    const PUNCT: &[u8] = b";,(){}[]<>:=.&|+-*!?#'\"/@$%^~";

    /// A xorshift step, so the tests need no crate for randomness.
    fn random(seed: &mut u64) -> u64 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        *seed
    }

    /// Pushes the `.rs` files under `dir`, at any depth, onto `out`.
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(read) = std::fs::read_dir(dir) else { return };
        for entry in read.flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => walk(&path, out),
                Ok(kind) if kind.is_file() && path.extension().is_some_and(|ext| ext == "rs") => out.push(path),
                _ => {}
            }
        }
    }

    /// UTF-8 `.rs` files under `$CARGO_HOME/registry/src`, or `$HOME/.cargo/registry/src` without `CARGO_HOME`, in
    /// an order shuffled by `seed`, until they hold `budget` bytes or run out; none if there is no such folder.
    pub fn sample(seed: u64, budget: usize) -> Vec<(PathBuf, String)> {
        let home = std::env::var_os("CARGO_HOME").map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cargo")));
        let mut files = Vec::new();
        if let Some(home) = home {
            walk(&home.join("registry").join("src"), &mut files);
        }
        files.sort();
        let mut seed = seed;
        for at in (1..files.len()).rev() {
            files.swap(at, random(&mut seed) as usize % (at + 1));
        }
        let (mut size, mut out) = (0, Vec::new());
        for path in files {
            if size >= budget {
                break;
            }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            size += text.len();
            out.push((path, text));
        }
        out
    }

    /// Whether `rust.pest` reads `text` as a `Crate`.
    pub fn pestok(text: &str) -> bool {
        RustParser::parse(Rule::Crate, text).is_ok()
    }

    /// Whether `text` holds an unstable feature, which syn reads and the Reference has no production for: `default
    /// fn` (specialization) or a `type` in an `extern "C"` block (extern types).
    pub fn unstable(text: &str) -> bool {
        let foreign = text.split("extern \"C\" {").skip(1).any(|rest| {
            rest.split('}').next().is_some_and(|block| block.lines().any(|line| line.trim().starts_with("type ")))
        });
        text.contains("default fn") || foreign
    }

    /// The spans of the ASCII words of `bytes`: a letter or `_`, then letters, digits and `_`.
    fn words(bytes: &[u8]) -> Vec<(usize, usize)> {
        let (mut spans, mut at) = (Vec::new(), 0);
        while at < bytes.len() {
            let start = at;
            at += 1;
            if bytes[start].is_ascii_alphabetic() || bytes[start] == b'_' {
                while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_') {
                    at += 1;
                }
                spans.push((start, at));
            }
        }
        spans
    }

    /// `text` with one edit at a spot picked by `seed`, and the spot: `kind` 0 drops a `PUNCT` byte, 1 drops a word,
    /// 2 doubles a `PUNCT` byte. `None` if `text` has no such spot.
    pub fn edit(text: &str, kind: u64, seed: &mut u64) -> Option<(String, usize)> {
        let bytes = text.as_bytes();
        let spans = match kind {
            1 => words(bytes),
            _ => (0..bytes.len()).filter(|&at| PUNCT.contains(&bytes[at])).map(|at| (at, at + 1)).collect(),
        };
        let &(start, end) = spans.get(random(seed) as usize % spans.len().max(1))?;
        Some(match kind {
            2 => (format!("{}{}", &text[..end], &text[start..]), start),
            _ => (format!("{}{}", &text[..start], &text[end..]), start),
        })
    }

    /// Runs `check` on each of `items` on as many threads as there are cores, each with a 1 GiB stack, as both
    /// parsers recurse once per nesting level; returns the messages `check` gives, sorted.
    pub fn spread<Ty: Sync>(items: &[Ty], check: impl Fn(&Ty) -> Option<String> + Sync) -> Vec<String> {
        let (next, failed) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
        let cores = std::thread::available_parallelism().map_or(1, |cores| cores.get());
        std::thread::scope(|scope| {
            for _ in 0..cores {
                let (next, failed, check) = (&next, &failed, &check);
                let task = move || {
                    while let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
                        if let Some(message) = check(item) {
                            failed.lock().expect("peggen: no check panics holding the list").push(message);
                        }
                    }
                };
                let thread = std::thread::Builder::new().stack_size(1 << 30).spawn_scoped(scope, task);
                thread.expect("peggen: the system starts a thread");
            }
        });
        let mut failed = failed.into_inner().expect("peggen: no check panics holding the list");
        failed.sort();
        failed
    }
}
