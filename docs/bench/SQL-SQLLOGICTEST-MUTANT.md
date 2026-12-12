# sql sqllogictest:mutant

64 KiB of the records of [sql sqllogictest](SQL-SQLLOGICTEST.md) are picked by a fixed seed, and each picked record is edited 3 times: a punctuation dropped, a word dropped, a punctuation doubled. Each mutant is named by its record, the line of its edit within the record, and the edit. Each implementation reads each mutant 10 times; the fastest run counts, over the mutants it accepts.

    taskset -c 2 target/release/peggen-bench sql peggen:sqlparser
    taskset -c 2 target/release/peggen-bench sql peggen:sqlite

Machine: Intel Core i7-14700HX, Linux 7.2.6-arch2-1, rustc 1.102.0-nightly (5f4effd57 2026-11-13), 2026-12-12. The peggen row is from `taskset -c 2 target/release/peggen-bench sql peggen` at commit `9073748`; the other rows are from the commands above.

| impl | files | accepted | MB | MB/s |
|---|---|---|---|---|
| peggen | 865 | 299 | 0.1 | 9.3 |
| sqlparser | 865 | 326 | 0.1 | 10.2 |
| sqlite | 865 | 299 | 0.1 | 44.0 |

peggen reads 0.91x as fast as sqlparser and 0.21x as fast as sqlite3-parser.

## Agreement

- sqlite3-parser accepts the same mutants as peggen.
- sqlparser accepts 27 mutants that peggen and sqlite3-parser reject, all with a word dropped:
  - 13 are `INSERT` without `INTO`: `select2.test:48:1`, `select4.test:223:1`, `select4.test:424:1`, `select4.test:1204:1`, `select4.test:1450:1`, `select4.test:1678:1`, `select4.test:1879:1`, `select4.test:1972:1`, `select4.test:2275:1`, `select4.test:2641:1`, `select5.test:85:1`, `select5.test:945:1`, `select5.test:973:1`.
  - 9 lost the column before `IN`, as in `WHERE in (301, 77, …)`: `select4.test:8457:4`, `select4.test:8663:6`, `select4.test:14680:16`, `select4.test:31562:3`, `select4.test:37459:6`, `select4.test:40253:4`, `select4.test:42392:4`, `select4.test:45952:3`, `select4.test:47124:3`.
  - 3 lost the right side of a binary operator before `OR` or `FROM`, as in `b>` then `OR (…)`: `select3.test:23750:6`, `select3.test:33444:7`, `select3.test:33625:3`.
  - 1 is `(*)`, from `count(*)`: `select3.test:11946:2`.
  - 1 is `CREATE INDEX ON t2(c2)`, an index with no name: `select4.test:3157:1`.
