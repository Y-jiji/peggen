# rust registry:mutant

1 MB of the registry files of [rust registry](RUST-REGISTRY.md), picked by a fixed seed, each edited 3 times: a punctuation dropped, a word dropped, a punctuation doubled. Each mutant is named by its file, the line of its edit, and the edit. Each implementation reads each mutant 3 times; the fastest run counts, over the mutants it accepts.

    taskset -c 2 target/release/peggen-bench rust peggen:pest registry:mutant
    taskset -c 2 target/release/peggen-bench rust peggen:syn registry:mutant

Machine: Intel Core i7-14700HX, Linux 7.2.6-arch2-1, rustc 1.102.0-nightly (5f4effd57 2026-11-13), 2026-12-12.

| comparison | impl | files | accepted | MB | MB/s |
|---|---|---|---|---|---|
| peggen:pest | peggen | 225 | 110 | 1.3 | 8.6 |
| peggen:pest | pest | 225 | 110 | 1.3 | 4.3 |
| peggen:syn | peggen | 225 | 110 | 1.3 | 8.4 |
| peggen:syn | syn | 225 | 106 | 1.3 | 26.8 |

- peggen reads 2.01x as fast as pest on the 110 mutants both accept; they accept the same mutants.
- peggen reads 0.31x as fast as syn on the 106 mutants both accept; peggen accepts 4 that syn rejects. `<registry>` is `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f`.
  - `arrow-54.3.1/src/array/mod.rs:9 (punctuation doubled)`
  - `libc-0.2.191/src/new/linux_uapi/linux/types.rs:1 (punctuation doubled)`
  - `lz4_flex-0.11.7/src/lib.rs:58 (punctuation doubled)`
  - `stacker-0.1.25/build.rs:5 (word dropped)`
