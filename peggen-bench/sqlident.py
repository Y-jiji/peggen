"""Prints the lines of a `(?x)` regex of `src/bin/sqlpeggen/grammar.rs`: `python3 sqlident.py word [EXTRA...]` for
`Name::Word`, or for a word that is no `EXTRA` either; `python3 sqlident.py join` for `JoinOperator::Join`.

A word is an `ID` when it leaves the trie of the keywords that are never `ID` there, case aside: SQLite's keywords
outside `parse.y`'s `%fallback ID`, the `JOIN_KW`s, `INDEXED`, `WINDOW`, the `LIKE_KW`s and `MATCH`. It leaves by an
ASCII word byte or `$` no keyword has there, by a non-ASCII character, or by ending at a node that ends no keyword.
A join is what `sqlite3JoinType` accepts.
"""
import re
import sys

RESERVED = ("add all alter and as autoincrement between case check collate commit constraint create default"
            " deferrable delete distinct drop else escape except exists foreign from group having in index insert"
            " intersect into is isnull join limit not nothing notnull null on or order primary references returning"
            " select set table then to transaction union unique update using values when where").split()
JOINED = "cross full inner left natural outer right".split()
OTHERS = "indexed window like glob regexp match".split()
WORD = set("$0123456789_abcdefghijklmnopqrstuvwxyz")
START = WORD - set("$0123456789")
WIDE = r"[\x{80}-\x{10FFFF}]"
REST = r"[$0-9A-Z_a-z\x{80}-\x{10FFFF}]*"
WIDTH = 110
SPACE = r"(?:[\t\n\x0C\r\x20]|--[^\n]*(?:\n|\z)|/\*(?:[^*]|\*+[^*/])*\*+/|/\*(?:[^*]|\*+[^*/])*\**\z)*"
TOKEN = re.compile(r"\[(?:\\.|[^\]\\])*\]|\\[px]\{[^}]*\}|\{[0-9,]*\}|\\.|\(\?[-a-z]*:|.")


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


def word(extra):
    """The regex of a word that is no keyword above and no word of `extra`, on one line; ASCII case aside."""
    root = trie(RESERVED + JOINED + OTHERS + [each.lower() for each in extra])
    return "|".join([
        "(?i-u:" + leave(root, START) + ")" + REST,
        "(?i-u:" + "|".join(key + prefix(root[key]) for key in kids(root)) + ")" + WIDE + REST,
        "(?i-u:" + "|".join(key + inner for key in kids(root) for inner in [ending(root[key])] if inner is not None)
        + r")(?-u:\b)",
        WIDE + REST,
    ])


def join():
    """The regex of up to three join words `sqlite3JoinType` accepts, separated by `SPACE`, then `JOIN`: any of
    `NATURAL`, `INNER`, `CROSS`; or `NATURAL`, `OUTER`, `LEFT`, `RIGHT`, `FULL` with at least one of the last three."""
    plain = r"(?i-u:natural|inner|cross)(?-u:\b)" + SPACE
    sided = r"(?i-u:left|right|full)(?-u:\b)" + SPACE
    other = r"(?i-u:natural|outer)(?-u:\b)" + SPACE
    outer = r"(?i-u:natural|outer|left|right|full)(?-u:\b)" + SPACE
    return ("(?:(?:" + plain + "){0,3}|" + sided + "(?:" + outer + "){0,2}|" + other + sided + "(?:" + outer + ")?|"
            + other + other + sided + r")(?i-u:join)(?-u:\b)")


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
    mode = sys.argv[1] if len(sys.argv) > 1 else ""
    if mode not in ("word", "join") or (mode == "join" and len(sys.argv) > 2):
        sys.exit("usage: python3 sqlident.py word [EXTRA...] | join")
    for line in lines(word(sys.argv[2:]) if mode == "word" else join()):
        print("    " + line)
