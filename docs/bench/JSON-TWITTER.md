# json twitter

`twitter.json` from serde-rs/json-benchmark, which `peggen-bench/fetch.sh` downloads. peggen reads it with `peggen_examples::json::parse`, pest with `peggen-bench/src/bin/jsonpest/json.pest`, building the same `Json` tree, serde with `serde_json::from_str` into a `serde_json::Value`, simd with `simd_json::to_owned_value` on a copy of the text, choosing AVX2 or SSE4.2 at runtime. Each implementation reads the file 10 times; the fastest run counts.

    taskset -c 2 target/release/peggen-bench json peggen:serde twitter
    taskset -c 2 target/release/peggen-bench json peggen:simd twitter
    taskset -c 2 target/release/peggen-bench json pest twitter

Machine: Intel Core i7-14700HX, Linux 7.2.6-arch2-1, rustc 1.102.0-nightly (5f4effd57 2026-11-13), 2026-12-12. The peggen row is from `taskset -c 2 target/release/peggen-bench json peggen` at commit `9073748`; the other rows are from the commands above.

| impl | files | accepted | MB | MB/s |
|---|---|---|---|---|
| peggen | 1 | 1 | 0.6 | 176.4 |
| pest | 1 | 1 | 0.6 | 56.8 |
| serde | 1 | 1 | 0.6 | 463.9 |
| simd | 1 | 1 | 0.6 | 555.0 |

peggen reads 3.11x as fast as pest, 0.38x as fast as serde and 0.32x as fast as simd; all four accept the file.
