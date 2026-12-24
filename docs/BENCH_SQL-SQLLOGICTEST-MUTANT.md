# sql sqllogictest:mutant

A fixed seed selects [source records](./BENCH_SQL-SQLLOGICTEST.md) until their combined size reaches at least 64 KiB. Each input yields up to three mutants by dropping a punctuation mark, dropping a word or doubling a punctuation mark. The worker skips an edit when there is no eligible position. Each implementation parses each of the 865 mutants 10 times.

## Results

Measured on 2026-12-24 with an Intel Core i7-14700HX, Linux 7.2.6-arch2-1 and rustc 1.102.0-nightly (5f4effd57 2026-11-13). Throughput uses the median of four [benchmark runs](./BENCH.md) for peggen and a single run for each other parser. The last two columns compare each parser with peggen on inputs both accepted.

| Parser | Records | Accepted | MB | MB/s | Both accepted | peggen / parser |
|---|---:|---:|---:|---:|---:|---:|
| peggen | 865 | 299 | 0.068 | 16.0 | — | — |
| sqlparser | 865 | 326 | 0.072 | 10.5 | 299 | 1.53× |
| sqlite | 865 | 299 | 0.068 | 46.4 | 299 | 0.35× |

## Reproduce

    taskset -c 2 target/release/peggen-bench sql peggen:sqlparser sqllogictest:mutant
    taskset -c 2 target/release/peggen-bench sql peggen:sqlite sqllogictest:mutant

## Agreement

- sqlite3-parser accepts the same mutants as peggen.
- sqlparser accepts 27 mutants that peggen and sqlite3-parser reject, all with a word dropped:
  - 13 are `INSERT` without `INTO`: `select2.test:48:1`, `select4.test:223:1`, `select4.test:424:1`, `select4.test:1204:1`, `select4.test:1450:1`, `select4.test:1678:1`, `select4.test:1879:1`, `select4.test:1972:1`, `select4.test:2275:1`, `select4.test:2641:1`, `select5.test:85:1`, `select5.test:945:1`, `select5.test:973:1`.
  - 9 lost the column before `IN`, as in `WHERE in (301, 77, …)`: `select4.test:8457:4`, `select4.test:8663:6`, `select4.test:14680:16`, `select4.test:31562:3`, `select4.test:37459:6`, `select4.test:40253:4`, `select4.test:42392:4`, `select4.test:45952:3`, `select4.test:47124:3`.
  - 3 lost the right side of a binary operator before `OR` or `FROM`, as in `b>` then `OR (…)`: `select3.test:23750:6`, `select3.test:33444:7`, `select3.test:33625:3`.
  - 1 is `(*)`, from `count(*)`: `select3.test:11946:2`.
  - 1 is `CREATE INDEX ON t2(c2)`, an index with no name: `select4.test:3157:1`.
