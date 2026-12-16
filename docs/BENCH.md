# Benchmarks

`peggen-bench` measures throughput: MB/s over the files an implementation accepts, each file's fastest of N runs, on one thread. Each language and implementation is its own binary; given two implementations, `peggen-bench` runs both, then compares them file by file.

## Run

    sh peggen-bench/fetch.sh
    cargo build --release -p peggen-bench
    taskset -c 2 target/release/peggen-bench <lang> <impl>[:<impl>] [workload] [--runs N] [--data DIR]

## Reports

| item | implementations | report |
|---|---|---|
| rust registry | peggen, pest, syn | [RUST-REGISTRY](./BENCH_RUST-REGISTRY.md) |
| rust registry:mutant | peggen, pest, syn | [RUST-REGISTRY-MUTANT](./BENCH_RUST-REGISTRY-MUTANT.md) |
| json canada | peggen, pest, serde, simd | [JSON-CANADA](./BENCH_JSON-CANADA.md) |
| json citm_catalog | peggen, pest, serde, simd | [JSON-CITM_CATALOG](./BENCH_JSON-CITM_CATALOG.md) |
| json twitter | peggen, pest, serde, simd | [JSON-TWITTER](./BENCH_JSON-TWITTER.md) |
| sql sqllogictest | peggen, sqlparser, sqlite | [SQL-SQLLOGICTEST](./BENCH_SQL-SQLLOGICTEST.md) |
| sql sqllogictest:mutant | peggen, sqlparser, sqlite | [SQL-SQLLOGICTEST-MUTANT](./BENCH_SQL-SQLLOGICTEST-MUTANT.md) |
