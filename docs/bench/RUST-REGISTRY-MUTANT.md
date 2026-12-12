# rust registry:mutant

1 MB of the registry files of [rust registry](RUST-REGISTRY.md), picked by a fixed seed, each edited 3 times: a punctuation dropped, a word dropped, a punctuation doubled. Each mutant is named by its file, the line of its edit, and the edit. Each implementation reads each mutant 3 times; the fastest run counts, over the mutants it accepts.

    taskset -c 2 target/release/peggen-bench rust peggen:pest registry:mutant
    taskset -c 2 target/release/peggen-bench rust peggen:syn registry:mutant

Machine: Intel Core i7-14700HX, Linux 7.2.6-arch2-1, rustc 1.102.0-nightly (5f4effd57 2026-11-13), 2026-12-12. The peggen row is from the first command.

| impl | files | accepted | MB | MB/s |
|---|---|---|---|---|
| peggen | 138 | 71 | 2.0 | 9.6 |
| pest | 138 | 71 | 2.0 | 4.8 |
| syn | 138 | 69 | 1.9 | 31.0 |

peggen reads 2.00x as fast as pest and 0.31x as fast as syn.

## Agreement

- pest accepts the same mutants as peggen.
- peggen accepts 2 mutants that syn rejects. `<registry>` is `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f`.
  - `r-efi-5.3.0/src/protocols/platform_driver_override.rs:6 (punctuation doubled)`
  - `zerocopy-0.8.63/benches/ref_from_suffix_with_elems_dynamic_padding.rs:9 (word dropped)`
