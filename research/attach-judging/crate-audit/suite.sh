#!/usr/bin/env bash
# Step 1 of the crate audit: the crate at the repository root, built and tested from clean.
#
#   bash suite.sh            stable and nightly, debug and release tests, example, clippy,
#                            rustdoc, fmt; the transcripts are target/logs/suite-*.txt
#
# The crate is only read. Its own target directory is not used: every build here goes into
# ./target/crate-<toolchain>, which is removed first, so each run starts from nothing. (The
# crate's must_not_compile test rewrites tests/fixtures/Cargo.lock, as it does for everybody.)
set -u
cd "$(dirname "$0")"
CRATE=../../..
LOGS=target/logs
mkdir -p "$LOGS"
SUMMARY="$LOGS/suite-summary.txt"
: > "$SUMMARY"
say() { echo "$@" | tee -a "$SUMMARY"; }

counts() { # <log>: one line per test binary, and the totals
    grep -E '^(     Running|   Doc-tests|test result:)' "$1" | sed 's/^ *//' | paste - - | sed -E 's/ \(.*\)//; s/ 0 measured; 0 filtered out;//' | tee -a "$SUMMARY"
    say "TOTAL $(basename "$1"): $(grep -E '^test result:' "$1" | awk '{ passed += $4; failed += $6; ignored += $8 } END { printf "passed %d, failed %d, ignored %d in %d test binaries", passed, failed, ignored, NR }')"
}

for toolchain in stable nightly; do
    dir="target/crate-$toolchain"
    rm -rf "$dir"
    say "== $toolchain: $(cargo +$toolchain --version), $(rustc +$toolchain --version)"
    for profile in debug release; do
        flag=""
        [ "$profile" = release ] && flag="--release"
        log="$LOGS/suite-test-$toolchain-$profile.txt"
        start=$(date +%s)
        cargo +$toolchain test $flag --manifest-path "$CRATE/Cargo.toml" --target-dir "$dir" --color never > "$log" 2>&1
        say "TEST $toolchain $profile: exit $? after $(($(date +%s) - start)) s"
        counts "$log"
        grep -E '^warning' "$log" | sort | uniq -c | tee -a "$SUMMARY"
    done
    log="$LOGS/suite-example-$toolchain.txt"
    cargo +$toolchain run -q --example editor --manifest-path "$CRATE/Cargo.toml" --target-dir "$dir" > "$log" 2>&1
    say "EXAMPLE $toolchain: exit $?"
    tee -a "$SUMMARY" < "$log"
    log="$LOGS/suite-clippy-$toolchain.txt"
    cargo +$toolchain clippy --all-targets --manifest-path "$CRATE/Cargo.toml" --target-dir "$dir" --color never -- -D warnings > "$log" 2>&1
    say "CLIPPY $toolchain --all-targets -D warnings: exit $? ($(grep -cE '^(warning|error)' "$log") warnings or errors)"
    log="$LOGS/suite-doc-$toolchain.txt"
    RUSTDOCFLAGS="-D warnings" cargo +$toolchain doc --no-deps --manifest-path "$CRATE/Cargo.toml" --target-dir "$dir" --color never > "$log" 2>&1
    say "RUSTDOC $toolchain -D warnings: exit $? ($(grep -cE '^(warning|error)' "$log") warnings or errors)"
    log="$LOGS/suite-fmt-$toolchain.txt"
    cargo +$toolchain fmt --manifest-path "$CRATE/Cargo.toml" --check > "$log" 2>&1
    say "FMT $toolchain --check: exit $?"
done
# The fixtures crate is a workspace of its own: clippy and fmt of the root do not reach it.
log="$LOGS/suite-fixtures-clippy.txt"
cargo +stable clippy --all-targets --manifest-path "$CRATE/tests/fixtures/Cargo.toml" --target-dir target/crate-stable/fixtures-clippy --color never -- -D warnings > "$log" 2>&1
say "CLIPPY tests/fixtures (control forms) -D warnings: exit $?"
log="$LOGS/suite-fixtures-fmt.txt"
cargo +stable fmt --manifest-path "$CRATE/tests/fixtures/Cargo.toml" --all --check > "$log" 2>&1
say "FMT tests/fixtures --check: exit $?"
# What a package of the crate holds, and whether it builds on its own.
log="$LOGS/suite-package.txt"
cargo +stable package --list --allow-dirty --manifest-path "$CRATE/Cargo.toml" > "$log" 2>&1
say "PACKAGE --list: exit $?: $(tr '\n' ' ' < "$log")"
say "== done"
