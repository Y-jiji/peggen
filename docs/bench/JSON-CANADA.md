# json canada

`canada.json` from serde-rs/json-benchmark, which `peggen-bench/fetch.sh` downloads. peggen reads it with `peggen_examples::json::parse`, serde with `serde_json::from_str` into a `serde_json::Value`, simd with `simd_json::to_owned_value` on a copy of the text, choosing AVX2 or SSE4.2 at runtime. Each implementation reads the file 10 times; the fastest run counts.

    taskset -c 2 target/release/peggen-bench json peggen:serde canada
    taskset -c 2 target/release/peggen-bench json peggen:simd canada

Machine: Intel Core i7-14700HX, Linux 7.2.6-arch2-1, rustc 1.102.0-nightly (5f4effd57 2026-11-13), 2026-12-12.

| comparison | impl | files | accepted | MB | MB/s |
|---|---|---|---|---|---|
| peggen:serde | peggen | 1 | 1 | 2.3 | 135.7 |
| peggen:serde | serde | 1 | 1 | 2.3 | 445.3 |
| peggen:simd | peggen | 1 | 1 | 2.3 | 129.8 |
| peggen:simd | simd | 1 | 1 | 2.3 | 311.7 |

- peggen reads 0.30x as fast as serde; both accept the file.
- peggen reads 0.42x as fast as simd; both accept the file.
