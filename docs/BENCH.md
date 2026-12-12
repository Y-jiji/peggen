# Benchmarks

`peggen-bench` measures throughput: MB/s over the files an implementation accepts, each file's fastest of N runs, on one thread. Each language and implementation is its own binary; given two implementations, `peggen-bench` runs both, then compares them file by file.

## Run

    sh peggen-bench/fetch.sh
    cargo build --release -p peggen-bench
    taskset -c 2 target/release/peggen-bench <lang> <impl>[:<impl>] [workload] [--runs N] [--data DIR]

## Reports

| item | implementations | report |
|---|---|---|
| rust registry | peggen, pest, syn | [RUST-REGISTRY](bench/RUST-REGISTRY.md) |
| rust registry:mutant | peggen, pest, syn | [RUST-REGISTRY-MUTANT](bench/RUST-REGISTRY-MUTANT.md) |
| json canada | peggen, pest, serde, simd | [JSON-CANADA](bench/JSON-CANADA.md) |
| json citm_catalog | peggen, pest, serde, simd | [JSON-CITM_CATALOG](bench/JSON-CITM_CATALOG.md) |
| json twitter | peggen, pest, serde, simd | [JSON-TWITTER](bench/JSON-TWITTER.md) |
| sql sqllogictest | peggen, sqlparser, sqlite | [SQL-SQLLOGICTEST](bench/SQL-SQLLOGICTEST.md) |
| sql sqllogictest:mutant | peggen, sqlparser, sqlite | [SQL-SQLLOGICTEST-MUTANT](bench/SQL-SQLLOGICTEST-MUTANT.md) |
