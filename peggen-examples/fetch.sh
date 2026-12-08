#!/bin/sh
# Downloads test data into data/, next to this script: the serde-rs/json-benchmark files for
# `json::profile::benchmark`, and JSONTestSuite's test_parsing/ for `json::correct::suite`.
set -eu
cd "$(dirname "$0")"
mkdir -p data
for file in canada.json citm_catalog.json twitter.json; do
    curl -fsSL -o "data/$file" "https://raw.githubusercontent.com/serde-rs/json-benchmark/master/data/$file"
done
if [ ! -d data/JSONTestSuite ]; then
    git clone --quiet --depth 1 --filter=blob:none --sparse https://github.com/nst/JSONTestSuite.git data/JSONTestSuite
    git -C data/JSONTestSuite sparse-checkout set test_parsing
fi
