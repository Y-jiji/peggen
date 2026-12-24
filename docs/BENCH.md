# Benchmarks

Each worker runs on one thread pinned to CPU 2. It times each input three times for Rust and ten times for JSON and SQL, retaining the fastest time for each input. Throughput is the total size of accepted inputs in decimal MB divided by the sum of their retained times. Each ratio uses only inputs both parsers accepted.

## Run

    sh peggen-bench/fetch.sh
    cargo build --release --locked -p peggen-bench
    taskset -c 2 target/release/peggen-bench <lang> <impl>[:<impl>] [workload] [--runs N] [--data DIR]

For example, `taskset -c 2 target/release/peggen-bench rust peggen:pest registry` prints both throughput rows, their ratio, and every file on which the parsers disagree.

## Results

Measured on 2026-12-24 with an Intel Core i7-14700HX, Linux 7.2.6-arch2-1 and rustc 1.102.0-nightly (5f4effd57 2026-11-13). The ten worker binaries ran one at a time. Each parser's results were reused for all comparisons on the same workload. The Rust inputs depend on the contents of the local Cargo registry.

| Workload | peggen accepted | peggen MB/s | Compared with |
|---|---:|---:|---|
| [rust registry](./BENCH_RUST-REGISTRY.md) | 6,186 / 6,193 | 22.1 | pest, syn |
| [rust registry:mutant](./BENCH_RUST-REGISTRY-MUTANT.md) | 71 / 171 | 30.3 | pest, syn |
| [json canada](./BENCH_JSON-CANADA.md) | 1 / 1 | 193.7 | pest, serde, simd |
| [json citm_catalog](./BENCH_JSON-CITM_CATALOG.md) | 1 / 1 | 316.4 | pest, serde, simd |
| [json twitter](./BENCH_JSON-TWITTER.md) | 1 / 1 | 237.2 | pest, serde, simd |
| [sql sqllogictest](./BENCH_SQL-SQLLOGICTEST.md) | 11,194 / 11,195 | 16.9 | sqlparser, sqlite |
| [sql sqllogictest:mutant](./BENCH_SQL-SQLLOGICTEST-MUTANT.md) | 299 / 865 | 16.6 | sqlparser, sqlite |
