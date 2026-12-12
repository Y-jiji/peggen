#!/bin/sh
# Downloads JSONTestSuite's test_parsing/ into data/, next to this script, for `json::correct::suite`.
set -eu
cd "$(dirname "$0")"
mkdir -p data
if [ ! -d data/JSONTestSuite ]; then
    git clone --quiet --depth 1 --filter=blob:none --sparse https://github.com/nst/JSONTestSuite.git data/JSONTestSuite
    git -C data/JSONTestSuite sparse-checkout set test_parsing
fi
