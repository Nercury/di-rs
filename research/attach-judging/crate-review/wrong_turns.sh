#!/usr/bin/env bash
# Checks every example of wrong_turns on its own. Examples named ok_* have to compile and run;
# every other one is expected to be rejected, and what the compiler said about it is kept in
# target/logs/wrong_turns-<toolchain>/<name>.txt.
#
# Usage, from this directory: ./wrong_turns.sh [toolchain]     (toolchain defaults to stable)
set -u
cd "$(dirname "$0")"
toolchain="${1:-stable}"
logs="target/logs/wrong_turns-$toolchain"
mkdir -p "$logs"

for file in wrong_turns/examples/*.rs; do
    name="$(basename "$file" .rs)"
    case "$name" in
        ok_*)
            if cargo "+$toolchain" run -q -p wrong_turns --example "$name" --color never \
                > "$logs/$name.txt" 2>&1; then
                echo "RUNS      $name: $(tail -n 1 "$logs/$name.txt")"
            else
                echo "FAILS     $name (see $logs/$name.txt)"
            fi
            ;;
        *)
            if cargo "+$toolchain" check -q -p wrong_turns --example "$name" --color never \
                > "$logs/$name.txt" 2>&1; then
                echo "COMPILES  $name"
            else
                echo "REJECTED  $name: $(grep -m 1 -E '^error' "$logs/$name.txt")"
            fi
            ;;
    esac
done
