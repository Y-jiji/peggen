# json canada

`canada.json` comes from serde-rs/json-benchmark. peggen uses `peggen_examples::json::parse` and pest uses `peggen-bench/src/bin/jsonpest/json.pest`. Both build the same `Json` tree. serde builds a `serde_json::Value`. simd calls `simd_json::to_owned_value` on a copy of the input, including the copy in the timing. Each parser reads the file ten times.

## Results

Measured on 2026-12-24 with an Intel Core i7-14700HX, Linux 7.2.6-arch2-1 and rustc 1.102.0-nightly (5f4effd57 2026-11-13). The [benchmark method](./BENCH.md) uses the best time per input. The last two columns compare each parser with peggen on inputs both accepted.

| Parser | Files | Accepted | MB | MB/s | Both accepted | peggen / parser |
|---|---:|---:|---:|---:|---:|---:|
| peggen | 1 | 1 | 2.251 | 193.7 | — | — |
| pest | 1 | 1 | 2.251 | 73.5 | 1 | 2.64× |
| serde | 1 | 1 | 2.251 | 437.1 | 1 | 0.44× |
| simd | 1 | 1 | 2.251 | 344.9 | 1 | 0.56× |

## Reproduce

    taskset -c 2 target/release/peggen-bench json peggen:pest canada
    taskset -c 2 target/release/peggen-bench json peggen:serde canada
    taskset -c 2 target/release/peggen-bench json peggen:simd canada

## Agreement

All four parsers accept the file.
