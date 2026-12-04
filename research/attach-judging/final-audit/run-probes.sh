#!/usr/bin/env bash
# Runs everything of the final audit that is not a timing: the attack probes in both profiles,
# the must-not-compile fixtures, the dependency trees (check c1) and the static counts (code
# lines of di, occurrences of the keyword that di must not use, cold build time of di).
#
#   bash run-probes.sh            everything; the transcript is target/logs/probes.txt
#   bash run-probes.sh quick      without the 10,000-children probe (minutes to compile)
#
# The build under test (../../attach) is only read: all build output goes to ./target. The
# timings are a separate step, campaign.ps1.
set -u
cd "$(dirname "$0")"
ATTACH=../../attach
LOGS=target/logs
mkdir -p "$LOGS"
OUT="$LOGS/probes.txt"
: > "$OUT"
EXE=""
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) EXE=.exe ;; esac
QUICK="${1:-}"

say() { echo "$@" | tee -a "$OUT"; }
run() {
    say "\$ $*"
    "$@" >> "$OUT" 2>&1
    say "  -> exit $?"
}

say "== toolchain: $(cargo +stable --version), $(rustc +stable --version)"

for profile in debug release; do
    flag=""
    [ "$profile" = release ] && flag="--release"
    say "== probes, $profile"
    cargo +stable build $flag -p probes 2>&1 | tail -1 | tee -a "$OUT"
    run "target/$profile/probe$EXE"
    run "target/$profile/probe$EXE" double-bomb
    run "target/$profile/stack$EXE" limit
    run "target/$profile/stack$EXE" table
    run "target/$profile/stack$EXE" iterative-limit
    run "target/$profile/stack$EXE" bypass
    if [ "$QUICK" != quick ]; then
        start=$(date +%s)
        cargo +stable build $flag -p probes --features many --bin many 2>&1 | tail -1 | tee -a "$OUT"
        say "  (the 10,000 child types took $(($(date +%s) - start)) s to build)"
        run "target/$profile/many$EXE"
    fi
done

say "== fixtures: the control forms compile, each feature is rejected"
if cargo +stable check -p fixtures > "$LOGS/fixture-control.txt" 2>&1; then
    say "FIXTURE control: compiles"
else
    say "FIXTURE control: DOES NOT COMPILE (see $LOGS/fixture-control.txt)"
fi
expect() { # <feature> <text the compiler must print>
    local feature="$1" wanted="$2" log="$LOGS/fixture-$1.txt"
    if cargo +stable check -p fixtures --features "$feature" --color never > "$log" 2>&1; then
        say "FIXTURE $feature: COMPILED, but must not"
    elif grep -q -- "$wanted" "$log"; then
        say "FIXTURE $feature: rejected: $(grep -m1 '^error' "$log")"
    else
        say "FIXTURE $feature: rejected, but without \`$wanted\`: $(grep -m1 '^error' "$log")"
    fi
}
expect attached_kept_across_attach "E0499"
expect emit_in_constructor "E0599"
expect hook_keeps_cx "lifetime may not live long enough\|E0521"
expect constructor_keeps_cx "lifetime may not live long enough"
expect hook_keeps_args "lifetime may not live long enough\|E0521"
expect scope_by_hand "E0451"
expect registry_to_thread "E0277"

say "== c1: who depends on whom (cargo tree --edges normal --depth 1, in the build under test)"
for package in di editor-core mod-theme mod-logger mod-statusbar mod-clock app; do
    tree=$(cargo +stable tree --manifest-path "$ATTACH/Cargo.toml" --offline --edges normal --prefix none --depth 1 -p "$package" 2>&1 | sed 's/ (.*//' | tr '\n' ' ')
    say "TREE $tree"
done
say "TREE-FULL editor-core: $(cargo +stable tree --manifest-path "$ATTACH/Cargo.toml" --offline --edges normal --prefix none -p editor-core 2>&1 | sed 's/ (.*//' | tr '\n' ' ')"
say "NAMES of mod crates in the sources of each crate (identifiers mod_theme, mod_logger, mod_statusbar, mod_clock):"
for crate in di core mod-theme mod-logger mod-statusbar mod-clock app measure fixtures; do
    names=$(grep -rhoE '\bmod_(theme|logger|statusbar|clock)\b' "$ATTACH/$crate/src" 2> /dev/null | sort -u | tr '\n' ' ')
    say "NAMES $crate: ${names:-(none)}"
done

say "== static counts"
# Lines that are neither blank nor a comment, in the library sources without the unit tests.
code_lines() { grep -vE '^\s*(//.*)?$' "$@" | wc -l; }
say "CODE di (this build): $(code_lines "$ATTACH/di/src/lib.rs") code lines in di/src/lib.rs of $(wc -l < "$ATTACH/di/src/lib.rs") lines"
for candidate in attach-lean-erased attach-components attach-embedded-slot attach-static; do
    files=$(find "../../$candidate/di/src" -name '*.rs' ! -name 'tests.rs' | sort)
    # shellcheck disable=SC2086
    say "CODE di ($candidate): $(cat $files | grep -vcE '^\s*(//.*)?$') code lines in $(echo $files | wc -w) file(s)"
done
keyword="un""safe"
for crate in di core mod-theme mod-logger mod-statusbar mod-clock app fixtures measure; do
    hits=$(grep -rnw "$keyword" "$ATTACH/$crate/src" "$ATTACH/$crate/tests" 2> /dev/null | grep -vc "^\S*:\s*//")
    say "KEYWORD $crate: $hits line(s) with the word $keyword outside comments"
done
# A cold release build of the di crate alone, into an empty target directory: this build, and
# the four candidates for scale.
for build in attach attach-lean-erased attach-components attach-embedded-slot attach-static; do
    times=""
    for round in 1 2 3; do
        dir="target/cold-di"
        rm -rf "$dir"
        start=$(date +%s%N)
        cargo +stable build --release --manifest-path "../../$build/Cargo.toml" -p di --target-dir "$dir" > /dev/null 2>&1
        times="$times $((($(date +%s%N) - start) / 1000000))"
        rm -rf "$dir"
    done
    say "COLD release build of di ($build), three rounds, ms:$times"
done
say "== done"
