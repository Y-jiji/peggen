#!/bin/sh
# Downloads into data/, next to this script, the serde-rs/json-benchmark files for the json workloads, and
# sqllogictest's select1-5.test and evidence/*.test, from its GitHub mirror at a pinned commit, for the sql ones.
set -eu
cd "$(dirname "$0")"
mkdir -p data
for file in canada.json citm_catalog.json twitter.json; do
    curl -fsSL -o "data/$file" "https://raw.githubusercontent.com/serde-rs/json-benchmark/master/data/$file"
done
SLT=https://raw.githubusercontent.com/gregrahn/sqllogictest/c93ac416f05635ff5cc490009add936d9753d01d/test
mkdir -p data/sqllogictest/evidence
for file in select1 select2 select3 select4 select5 evidence/in1 evidence/in2 evidence/slt_lang_aggfunc \
    evidence/slt_lang_createtrigger evidence/slt_lang_createview evidence/slt_lang_dropindex \
    evidence/slt_lang_droptable evidence/slt_lang_droptrigger evidence/slt_lang_dropview \
    evidence/slt_lang_reindex evidence/slt_lang_replace evidence/slt_lang_update; do
    curl -fsSL -o "data/sqllogictest/$file.test" "$SLT/$file.test"
done
