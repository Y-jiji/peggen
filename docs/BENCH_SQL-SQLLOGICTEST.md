# sql sqllogictest

`peggen-bench/src/bin/sqlpeggen/grammar.rs` (peggen) recognizes SQL after SQLite's `parse.y`, as SQLite's default build reads it. Each nonterminal is a type, and its rules are the type's variants. It also runs the checks that `parse.y`'s actions and the tree builders they call make while parsing: join keywords, `?N` ranges, frame bounds, `ORDER BY` and `LIMIT` placement, table options and the like. Operator precedence follows `parse.y`'s `%left` and `%right` lines through variant groups of `Expr`. `peggen-bench/sqlident.py` prints the regexes of `ID`, of a window's base name and of `joinop`.

The other two implementations:
- sqlparser (`sqlparser` 0.64, `SQLiteDialect`) is a hand-written recursive descent parser.
- sqlite3-parser (`sqlite3-parser` 0.17) is Lemon's output from its own fork of SQLite's `parse.y`: the kind of parser SQLite itself uses.

The workload is every `statement` and `query` record of sqllogictest's `select1.test` to `select5.test` and 12 `evidence/*.test` files, at commit `c93ac41`, as `peggen-bench/fetch.sh` downloads them: 11195 records. Records marked `skipif sqlite`, or `onlyif` another engine, are left out. A record is one file below, named by its test file and line. Each implementation reads each record 10 times; the fastest run counts, over the records it accepts.

## Results

    taskset -c 2 target/release/peggen-bench sql peggen:sqlparser
    taskset -c 2 target/release/peggen-bench sql peggen:sqlite

Machine: Intel Core i7-14700HX, Linux 7.2.6-arch2-1, rustc 1.102.0-nightly (5f4effd57 2026-11-13), 2026-12-12. The peggen row is from `taskset -c 2 target/release/peggen-bench sql peggen` at commit `9073748`; the other rows are from the commands above.

| impl | files | accepted | MB | MB/s |
|---|---|---|---|---|
| peggen | 11195 | 11194 | 2.5 | 9.5 |
| sqlparser | 11195 | 11193 | 2.5 | 10.0 |
| sqlite | 11195 | 11194 | 2.5 | 44.1 |

peggen reads 0.95x as fast as sqlparser and 0.22x as fast as sqlite3-parser.

## Agreement

- sqlite3-parser accepts the same records as peggen.
- sqlparser disagrees with peggen on 3 records:
  - `evidence/slt_lang_aggfunc.test:232`, `SELECT count(DISTINCT *) FROM t1 WHERE y='false'`: sqlparser accepts it. peggen and SQLite reject it.
  - `evidence/slt_lang_reindex.test:37` and `:40`, `REINDEX t1i1` and `REINDEX tXiX`: sqlparser has no `REINDEX` and rejects them. peggen accepts them, as SQLite's parser does.

## Departures from SQLite

None of these occurs in the workload.

### Lookahead

SQLite's tokenizer looks at the token after `WINDOW` and `OVER` to decide whether each is a keyword. It also reads a number or a word up to its last identifier character. peggen's regexes have no lookahead, and the bench grammar uses no predicates.
- `SELECT a window FROM t`: SQLite reads `window` as an alias. peggen rejects it.
- `SELECT 1 FROM (SELECT 1) over LEFT JOIN t`: SQLite reads `over` as the keyword and fails. peggen reads it as an alias and accepts.
- `select$a` and `SELECT 1é`: SQLite reads `select$a` and `1é` as one token each and fails. peggen reads two tokens and accepts.

### Ordered choice

Lemon picks a rule by the tokens to come, and peggen takes the first variant that matches.
- `SELECT 't'.x FROM t`: SQLite reads the string as a table name before `.`. peggen's `Expr` tries `Literal` first, which takes `'t'`, so it rejects.
- `RAISE(ABORT)` and `RAISE(IGNORE, 'x')`: SQLite has `RAISE(IGNORE)` and `RAISE(raisetype, expr)` as two rules and rejects these. peggen's `Raise` is one variant, a `ResolveType` with an optional message, and accepts them.
- A column named `current` in a frame: in `ROWS current PRECEDING`, SQLite shifts `CURRENT` as the keyword and fails. peggen reads `current` as a column and accepts. Columns named `unbounded` and `preceding` read the same in both.

### Postfix operators before a tighter operator

SQLite reduces a finished `ISNULL`, `NOTNULL`, `NOT NULL` or `IN` expression, then lets any operator take it as its left operand. peggen rejects that:
- `SELECT 1 ISNULL + 1`
- `SELECT 1 NOTNULL < 2`
- `SELECT 1 IN (1) * 2`
- `SELECT a FROM t WHERE a IN t + 1`

peggen grows a right operand's group only when one of the group's variants starts with that same group. So each level's left operand group is the right operand group of the level below it. Adding the postfix variants to the left groups would add them to the right groups too, and that would read `x = a ISNULL` as `x = (a ISNULL)`.

### Checks SQLite runs on the finished tree

peggen accepts these. SQLite rejects them in its schema builders (`build.c`, `trigger.c`, `alter.c`):
- A generated column that ends in a word other than `STORED` or `VIRTUAL`.
- `RETURNING` inside a trigger.
- A qualified name after `TEMP`.
- `NULLS FIRST` or `NULLS LAST` in an index.
- Constraints that `ADD COLUMN` forbids, such as `PRIMARY KEY`.
- A foreign key whose column counts differ.

peggen also checks no limit, count or name comparison: 500 compound terms, expression depth 1000, `IN` and `SET` vector sizes, duplicate names.
