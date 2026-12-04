#!/usr/bin/env bash
# Re-runs the own checks of the build under test (../../attach) from clean, without writing into
# it: every cargo call gets CARGO_TARGET_DIR below ./target, which the child processes of the
# app's checks inherit. Logs go to ./target/logs/build.
#
#   bash build-checks.sh            tests, lints, app in debug and release, build of measure and versus
#   bash build-checks.sh quick      tests and lints only
#
# The timings are a separate step (timings.ps1, campaign.ps1): they want a quiet machine.
set -u
cd "$(dirname "$0")"
HERE="$(pwd)"
ATTACH="$HERE/../../attach"
LOGS="$HERE/target/logs/build"
mkdir -p "$LOGS"
export CARGO_TARGET_DIR="$HERE/target/attach"
QUICK="${1:-}"

step() { # <log name> <command...>
    local log="$LOGS/$1.txt"
    shift
    local start
    start=$(date +%s)
    echo "\$ $*" > "$log"
    (cd "$ATTACH" && "$@") >> "$log" 2>&1
    local status=$?
    echo "STEP $(basename "$log" .txt): exit $status, $(($(date +%s) - start)) s"
    echo "-> exit $status, $(($(date +%s) - start)) s" >> "$log"
}

echo "== toolchain: $(cargo +stable --version), $(rustc +stable --version)"
step 01-test-di-stable cargo +stable test -p di
step 02-test-di-nightly cargo +nightly test -p di
step 03-test-measure-lib cargo +stable test -p measure --lib
step 04-clippy cargo +stable clippy --workspace --all-targets -- -D warnings
step 05-rustdoc env RUSTDOCFLAGS="-D warnings" cargo +stable doc --workspace --no-deps
step 06-fmt cargo +stable fmt --all -- --check
step 07-tree cargo +stable tree -p editor-core --edges normal
[ "$QUICK" = quick ] && exit 0
step 10-app-debug cargo +stable run -p app
step 11-app-release cargo +stable run --release -p app
step 12-build-measure cargo +stable build --release -p measure
# The versus workspace: a target directory of its own, as in the build.
export CARGO_TARGET_DIR="$HERE/target/versus"
ATTACH="$ATTACH/versus"
step 13-build-versus cargo +stable build --release
step 14-versus-clippy cargo +stable clippy --all-targets -- -D warnings
step 15-versus-fmt cargo +stable fmt --all -- --check
echo "== done"
