#!/usr/bin/env bash
# The attack probes, on the crate and, in the same session, on the research build they were
# written for, in both profiles; then a comparison of what the two printed.
#
#   bash probes.sh            everything; transcripts target/logs/probes-crate.txt and
#                             target/logs/probes-research.txt, comparison target/logs/probes-compare.txt
#   bash probes.sh quick      without the 10,000-children probe (minutes to compile)
#
# The crate side is ./probes (ports of ../final-audit/probes, plus `decisions`). The research
# side is ../final-audit/probes itself, unchanged, built with --locked into ./target/research,
# so nothing is written outside this directory. The crate and research/attach are only read.
set -u
cd "$(dirname "$0")"
LOGS=target/logs
mkdir -p "$LOGS"
EXE=""
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) EXE=.exe ;; esac
QUICK="${1:-}"
RESEARCH="--locked --manifest-path ../final-audit/Cargo.toml --target-dir target/research"

OUT=/dev/null
say() { echo "$@" | tee -a "$OUT"; }
run() { # runs a probe; its output goes to the transcript only
    say "\$ $*"
    "$@" >> "$OUT" 2>&1
    say "  -> exit $?"
}

side() { # <crate|research> <directory of the binaries, with PROFILE in it> <cargo arguments>
    local side="$1" bins="$2" cargo_args="$3"
    OUT="$LOGS/probes-$side.txt"
    : > "$OUT"
    say "== $side: $(cargo +stable --version), $(rustc +stable --version)"
    for profile in debug release; do
        local flag="" dir="${bins/PROFILE/$profile}"
        [ "$profile" = release ] && flag="--release"
        say "== probes, $side, $profile"
        # shellcheck disable=SC2086
        cargo +stable build $flag $cargo_args -p probes 2>&1 | tail -1 | tee -a "$OUT"
        run "$dir/probe$EXE"
        run "$dir/probe$EXE" double-bomb
        [ "$side" = crate ] && run "$dir/decisions$EXE"
        [ "$side" = crate ] && run "$dir/example$EXE"
        run "$dir/stack$EXE" limit
        run "$dir/stack$EXE" table
        run "$dir/stack$EXE" iterative-limit
        run "$dir/stack$EXE" bypass
        [ "$side" = crate ] && run "$dir/stack$EXE" bypass-threads 300
        if [ "$QUICK" != quick ]; then
            local start
            start=$(date +%s)
            # shellcheck disable=SC2086
            cargo +stable build $flag $cargo_args -p probes --features many --bin many 2>&1 | tail -1 | tee -a "$OUT"
            say "  (the 10,000 child types took $(($(date +%s) - start)) s to build)"
            run "$dir/many$EXE"
        fi
    done
    say "== done"
}

side crate "target/PROFILE" ""
side research "target/research/PROFILE" "$RESEARCH"
OUT=/dev/null
python tools/compare_probes.py "$LOGS/probes-research.txt" "$LOGS/probes-crate.txt" | tee "$LOGS/probes-compare.txt" | tail -40
