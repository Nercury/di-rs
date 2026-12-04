#!/usr/bin/env bash
# Runs every check of this workspace: the scenario's apps of every candidate and stage, the probe,
# the fixtures (each must fail, its control must compile, on stable and nightly), the measurement,
# the table of changed lines and the size of each di patch. Logs go to target/logs; a summary is
# printed. Run from anywhere: bash tools/run-all.sh
set -u
cd "$(dirname "$0")/.."
logs=target/logs
mkdir -p "$logs"
status=0

note() { printf '%s\n' "$*"; }

python tools/manifests.py
if ! git diff --quiet -- '*/s*/*/Cargo.toml' 2>/dev/null; then
    note "manifests: regenerated files differ from the checked-in ones"
fi

for toolchain in stable nightly; do
    if cargo +$toolchain test --workspace --exclude measure >"$logs/test-$toolchain.txt" 2>&1; then
        passed=$(grep -Eo '[0-9]+ passed' "$logs/test-$toolchain.txt" | awk '{s+=$1} END {print s}')
        note "tests ($toolchain): ok, $passed passed"
    else
        note "tests ($toolchain): FAILED, see $logs/test-$toolchain.txt"
        status=1
    fi
done

features=$(sed -n '/^\[features\]/,$p' fixtures/Cargo.toml | grep -Eo '^[a-z_]+' )
for toolchain in stable nightly; do
    if cargo +$toolchain check -q -p fixtures >"$logs/fixtures-$toolchain-control.txt" 2>&1; then
        note "fixtures ($toolchain): controls compile"
    else
        note "fixtures ($toolchain): a control FAILED to compile"
        status=1
    fi
    for feature in $features; do
        out="$logs/fixtures-$toolchain-$feature.txt"
        if cargo +$toolchain check -q -p fixtures --features "$feature" >"$out" 2>&1; then
            note "  $feature: COMPILED, expected a rejection"
            status=1
        else
            note "  $feature: rejected: $(grep -m1 '^error' "$out")"
        fi
    done
done

if cargo +stable run -q -p measure --release >"$logs/measure.txt" 2>&1; then
    note "measure: ok, $logs/measure.txt"
else
    note "measure: FAILED"
    status=1
fi

python tools/changes.py --show >"$logs/changes.txt"
note "changes: $logs/changes.txt"

for pair in "a h1" "h1 b" "h1 c"; do
    set -- $pair
    note "patch $1 -> $2: $(git diff --no-index --numstat "$1/di/src/lib.rs" "$2/di/src/lib.rs" | awk '{print "+"$1" -"$2}')"
done
exit $status
