#!/usr/bin/env bash
# Step 6 of the audit: the research build of the 0.2 defects still runs, against its own copy
# of the old crate.
#
#   bash legacy.sh        the transcript is target/logs/legacy.txt
#
# It checks that the copy (research/legacy-0.2-defects/di-0.2) is the crate that the last
# commit has at the repository root, that the research build depends on the copy and on nothing
# at the root, and runs `cargo +stable run -q --bin defects` from the directory of that build,
# from clean, with the build output in ./target/legacy instead of there.
set -u
cd "$(dirname "$0")"
HERE="$(pwd)"
LEGACY=../../legacy-0.2-defects
LOGS=target/logs
mkdir -p "$LOGS"
OUT="$LOGS/legacy.txt"
: > "$OUT"
say() { echo "$@" | tee -a "$OUT"; }

say "== the copy against the last commit (git show HEAD:<file>, read only)"
for file in Cargo.toml src/lib.rs src/collection.rs src/constructed.rs src/deps.rs src/inceptor.rs src/scope.rs; do
    if git -C ../../.. show "HEAD:$file" 2> /dev/null | cmp -s - "$LEGACY/di-0.2/$file"; then
        say "COPY $file: identical to HEAD:$file"
    else
        say "COPY $file: DIFFERS from HEAD:$file (or HEAD no longer has it)"
    fi
done
say "DEPENDENCY: $(grep -E '^di *=' "$LEGACY/Cargo.toml")"
say "TREE: $(cd "$LEGACY" && cargo +stable tree --offline --edges normal --prefix none 2>&1 | tr '\n' ' ')"

say "== cargo +stable run -q --bin defects (from clean, in $LEGACY)"
rm -rf target/legacy
(cd "$LEGACY" && cargo +stable run -q --locked --bin defects --target-dir "$HERE/target/legacy") > "$LOGS/legacy-defects.txt" 2> "$LOGS/legacy-defects-stderr.txt"
say "EXIT $?"
say "RESULT lines: $(grep -c '^RESULT' "$LOGS/legacy-defects.txt")"
say "checks: $(grep -o '^RESULT check[0-9]*' "$LOGS/legacy-defects.txt" | sort | uniq -c | tr '\n' ' ')"
say "paths of the old crate named in the output: $(grep -o 'di-0.2[\\/]src[\\/][a-z_]*\.rs' "$LOGS/legacy-defects.txt" | sort | uniq -c | tr '\n' ' ')"
say "citations of the old sources: $(grep -oE '[a-z0-9.-]*[\/]?src[\/](deps|inceptor|scope|collection|constructed)\.rs' "$LOGS/legacy-defects.txt" | grep -vc '^di-0\.2') without the di-0.2 prefix"
say "== the tests of the old crate: cargo +stable test -p di (in $LEGACY)"
(cd "$LEGACY" && cargo +stable test -q --locked -p di --target-dir "$HERE/target/legacy") > "$LOGS/legacy-tests.txt" 2>&1
say "EXIT $?: $(grep -E '^test result' "$LOGS/legacy-tests.txt" | tr '\n' ' ')"
