# json citm_catalog

`citm_catalog.json` comes from serde-rs/json-benchmark. peggen uses `peggen_examples::json::parse` and pest uses `peggen-bench/src/bin/jsonpest/json.pest`. Both build the same `Json` tree. serde builds a `serde_json::Value`. simd calls `simd_json::to_owned_value` on a copy of the input, including the copy in the timing. Each parser reads the file ten times.

## Results

Measured on 2026-12-24 with an Intel Core i7-14700HX, Linux 7.2.6-arch2-1 and rustc 1.102.0-nightly (5f4effd57 2026-11-13). Throughput uses the median of four [benchmark runs](./BENCH.md) for peggen and a single run for each other parser. The last two columns compare each parser with peggen on inputs both accepted.

| Parser | Files | Accepted | MB | MB/s | Both accepted | peggen / parser |
|---|---:|---:|---:|---:|---:|---:|
| peggen | 1 | 1 | 1.727 | 330.8 | — | — |
| pest | 1 | 1 | 1.727 | 74.0 | 1 | 4.47× |
| serde | 1 | 1 | 1.727 | 725.5 | 1 | 0.46× |
| simd | 1 | 1 | 1.727 | 673.2 | 1 | 0.49× |

## Reproduce

    taskset -c 2 target/release/peggen-bench json peggen:pest citm_catalog
    taskset -c 2 target/release/peggen-bench json peggen:serde citm_catalog
    taskset -c 2 target/release/peggen-bench json peggen:simd citm_catalog

## Agreement

All four parsers accept the file.
