#!/bin/sh
# Downloads the serde-rs/json-benchmark files into data/, next to this script, for the json workloads.
set -eu
cd "$(dirname "$0")"
mkdir -p data
for file in canada.json citm_catalog.json twitter.json; do
    curl -fsSL -o "data/$file" "https://raw.githubusercontent.com/serde-rs/json-benchmark/master/data/$file"
done
