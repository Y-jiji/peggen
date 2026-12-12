"""Prints the lines of the `(?x)` regex of `NonKeywordIdentifier` in `src/bin/rustpeggen/grammar.rs`: `python3 ident.py`.

An identifier is no keyword when it leaves the trie of the strict and reserved keywords: by an ASCII word byte no
keyword has there, by a non-ASCII `XID_Continue` (keywords are ASCII), or by ending at a node that ends no keyword.
`gen` and `try` stay identifiers.
"""
import re

STRICT = ("_ as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod"
          " move mut pub ref return self Self static struct super trait true type unsafe use where while").split()
RESERVED = "abstract become box do final macro override priv typeof unsized virtual yield".split()
WORD = set("0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ_abcdefghijklmnopqrstuvwxyz")
START = WORD - set("0123456789")
REST = r"\p{XID_Continue}*"
WIDTH = 110
TOKEN = re.compile(r"\[(?:\\.|[^\]\\])*\]|\\p\{[^}]*\}|\\.|\(\?[-a-z]*:|.")


def trie(words):
    """The trie of `words`; the key `""` marks a node that ends a word."""
    root = {}
    for word in words:
        node = root
        for char in word:
            node = node.setdefault(char, {})
        node[""] = {}
    return root


def kids(node):
    """The characters below `node`, sorted."""
    return sorted(key for key in node if key)


def cls(chars):
    """A character class of `chars`, with runs as ranges."""
    chars, out, at = sorted(chars), [], 0
    while at < len(chars):
        end = at
        while end + 1 < len(chars) and ord(chars[end + 1]) == ord(chars[end]) + 1:
            end += 1
        out.append(chars[at] if at == end else chars[at] + "-" + chars[end])
        at = end + 1
    return "[" + "".join(out) + "]"


def alt(parts):
    """The alternation of `parts`, or `None` if there are none."""
    if not parts:
        return None
    return parts[0] if len(parts) == 1 else "(?:" + "|".join(parts) + ")"


def leave(node, chars):
    """Paths from `node` that end with one of `chars` no keyword has there."""
    parts = [key + inner for key in kids(node) for inner in [leave(node[key], WORD)] if inner is not None]
    rest = chars - set(kids(node))
    if rest:
        parts.append(cls(rest))
    return alt(parts)


def prefix(node):
    """Paths from `node` to any node below it, the empty path among them."""
    parts = [key + prefix(node[key]) for key in kids(node)]
    return "(?:" + "|".join(parts) + ")?" if parts else ""


def ending(node):
    """Paths from `node` to the nodes below it that end no keyword, or `None` if there are none."""
    parts = [key + inner for key in kids(node) for inner in [ending(node[key])] if inner is not None]
    if "" not in node:
        if not parts:
            return ""
        return "(?:" + "|".join(parts) + ")?"
    return "(?:" + "|".join(parts) + ")" if parts else None


def regex():
    """The regex, on one line."""
    root = trie(STRICT + RESERVED)
    return "|".join([
        leave(root, START) + REST,
        "(?:" + "|".join(key + prefix(root[key]) for key in kids(root)) + r")[\p{XID_Continue}--\x00-\x7F]" + REST,
        "(?:" + "|".join(key + inner for key in kids(root) for inner in [ending(root[key])] if inner is not None)
        + r")(?-u:\b)",
        r"[\p{XID_Start}--\x00-\x7F]" + REST,
    ])


def lines(text):
    """`text` cut between its tokens into lines of at most `WIDTH` characters."""
    tokens = TOKEN.findall(text)
    assert "".join(tokens) == text
    out, line = [], ""
    for token in tokens:
        if len(line) + len(token) > WIDTH:
            out.append(line)
            line = ""
        line += token
    return out + [line]


if __name__ == "__main__":
    for line in lines(regex()):
        print("    " + line)
