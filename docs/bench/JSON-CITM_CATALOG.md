# json citm_catalog

`citm_catalog.json` from serde-rs/json-benchmark, which `peggen-bench/fetch.sh` downloads. peggen reads it with `peggen_examples::json::parse`, serde with `serde_json::from_str` into a `serde_json::Value`, simd with `simd_json::to_owned_value` on a copy of the text, choosing AVX2 or SSE4.2 at runtime. Each implementation reads the file 10 times; the fastest run counts.

    taskset -c 2 target/release/peggen-bench json peggen:serde citm_catalog
    taskset -c 2 target/release/peggen-bench json peggen:simd citm_catalog

Machine: Intel Core i7-14700HX, Linux 7.2.6-arch2-1, rustc 1.102.0-nightly (5f4effd57 2026-11-13), 2026-12-12. The peggen row is from the first command.

| impl | files | accepted | MB | MB/s |
|---|---|---|---|---|
| peggen | 1 | 1 | 1.7 | 224.1 |
| serde | 1 | 1 | 1.7 | 735.3 |
| simd | 1 | 1 | 1.7 | 644.0 |

peggen reads 0.30x as fast as serde and 0.35x as fast as simd; all three accept the file.
