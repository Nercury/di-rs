#!/usr/bin/env bash
# What a pointer from the scope to its registration tables would save per emit: the `LOOKUP`
# rows of the build's own lab (`measure --bin variants`), built into this directory's target/ and
# started directly, as the build's docs ask for timings. Takes about a minute and wants a quiet
# machine; the lab pins itself to one fast core.
#
#   bash lab.sh       prints the three LOOKUP rows; the full output is target/logs/variants.txt
set -eu
cd "$(dirname "$0")"
mkdir -p target/logs
EXE=""
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) EXE=.exe ;; esac
cargo +stable build --release --locked --manifest-path ../../attach/Cargo.toml -p measure \
    --target-dir target/attach-release > target/logs/attach-release-build.txt 2>&1
"target/attach-release/release/variants$EXE" > target/logs/variants.txt 2>&1
grep '^LOOKUP' target/logs/variants.txt
