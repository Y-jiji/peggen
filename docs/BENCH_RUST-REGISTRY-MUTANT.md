# rust registry:mutant

A fixed seed selects [source files](./BENCH_RUST-REGISTRY.md) until their combined size reaches at least 1 MiB. Each input yields up to three mutants by dropping a punctuation mark, dropping a word or doubling a punctuation mark. The worker skips an edit when there is no eligible position. Each implementation parses each of the 171 mutants 3 times.

## Results

Measured on 2026-12-24 with an Intel Core i7-14700HX, Linux 7.2.6-arch2-1 and rustc 1.102.0-nightly (5f4effd57 2026-11-13). Throughput uses the median of four [benchmark runs](./BENCH.md) for peggen and a single run for each other parser. The last two columns compare each parser with peggen on inputs both accepted.

| Parser | Files | Accepted | MB | MB/s | Both accepted | peggen / parser |
|---|---:|---:|---:|---:|---:|---:|
| peggen | 171 | 71 | 1.194 | 30.8 | — | — |
| pest | 171 | 71 | 1.194 | 4.6 | 71 | 6.71× |
| syn | 171 | 69 | 1.148 | 29.8 | 69 | 1.04× |

## Reproduce

    taskset -c 2 target/release/peggen-bench rust peggen:pest registry:mutant
    taskset -c 2 target/release/peggen-bench rust peggen:syn registry:mutant

## Agreement

- pest and peggen accept the same inputs.
- peggen accepts 2 inputs that syn rejects.
  - `futures-core-0.3.34/src/future.rs:53 (punctuation doubled)`
  - `libc-0.2.191/src/unix/linux_like/linux/gnu/mod.rs:1038 (punctuation doubled)`
