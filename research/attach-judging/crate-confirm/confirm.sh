#!/usr/bin/env bash
# Confirmation of the fix round: re-runs everything, from this directory or from anywhere.
#
#   bash confirm.sh            the new probes of this directory (minutes)
#   bash confirm.sh suites     first the suites of the two verifiers where they are, unchanged
#                              (../crate-audit: suite.sh from clean, probes.sh with the 10,000
#                              children, code.sh, fixtures.sh on stable and nightly, legacy.sh,
#                              the islands tests; ../crate-review: run.sh, wrong_turns.sh on
#                              nightly, fixtures_on.py on four toolchains), then the new probes
#   bash confirm.sh profiles   the new probes, and all tests of the crate, not only
#                              tests/stack.rs, under the other profiles (a quarter of an hour)
#
# The thread timings and the pinned rows of the audit's harness are not run from here: they
# need a machine that does nothing else. `bash threads.sh <tag>` in ../crate-audit runs the
# first; the second is ../crate-audit/target/release/audit-crate.exe --pool <rows>, pinned to
# one processor.
#
# The crate at the repository root is only read: every build goes into ./target or into the
# target directory of the suite that runs. What is printed is kept below ./target/logs.
set -u
cd "$(dirname "$0")"
CRATE=../../..
LOGS=target/logs
mkdir -p "$LOGS"
SUMMARY="$LOGS/confirm-summary.txt"
: > "$SUMMARY"
say() { echo "$@" | tee -a "$SUMMARY"; }
results() { grep -E '^test result' "$1" | awk '{ passed += $4; failed += $6 } END { printf "passed %d, failed %d", passed, failed }'; }

SUITES=no
PROFILES=no
for argument in "$@"; do
    case "$argument" in
        suites) SUITES=yes ;;
        profiles) PROFILES=yes ;;
        *)
            echo "unknown argument: $argument (suites, profiles)"
            exit 2
            ;;
    esac
done

if [ "$SUITES" = yes ]; then
    say "== the suites of the verifiers, where they are"
    (
        cd ../crate-audit || exit 1
        bash suite.sh && bash probes.sh && bash code.sh && bash fixtures.sh stable && bash fixtures.sh nightly \
            && bash legacy.sh && bash threads.sh tests
    ) > "$LOGS/audit-console.txt" 2>&1
    say "crate-audit: exit $? (console: $LOGS/audit-console.txt)"
    grep -E '^(TOTAL|EXAMPLE|CLIPPY|RUSTDOC|FMT)' ../crate-audit/target/logs/suite-summary.txt | tee -a "$SUMMARY"
    grep -E '^== (debug|release|in both)|verdicts of the crate|same verdict|differ:' ../crate-audit/target/logs/probes-compare.txt | tee -a "$SUMMARY"
    (
        cd ../crate-review || exit 1
        ./run.sh && ./wrong_turns.sh nightly
        for toolchain in 1.88 1.98.1 stable nightly; do python fixtures_on.py "$toolchain" | tail -n 1; done
    ) > "$LOGS/review-console.txt" 2>&1
    say "crate-review: exit $? (console: $LOGS/review-console.txt)"
    say "  wrong turns: $(grep -c '^REJECTED' "$LOGS/review-console.txt") rejected, $(grep -c '^RUNS' "$LOGS/review-console.txt") run, $(grep -cE '^(COMPILES|FAILS)' "$LOGS/review-console.txt") not as expected (stable and nightly together)"
    grep -E 'fixtures, [0-9]+ without' "$LOGS/review-console.txt" | tee -a "$SUMMARY"
fi

say "== the sentences of the fix round against behaviour (probes/tests/statements.rs)"
for toolchain in stable nightly; do
    for flag in "" "--release"; do
        log="$LOGS/statements-$toolchain${flag:+-release}.txt"
        cargo +$toolchain test $flag -p confirm-probes --test statements --target-dir "target/$toolchain" --color never > "$log" 2>&1
        say "STATEMENTS $toolchain ${flag:-debug}: exit $?, $(results "$log"); $(grep -c '^test beyond_.* ok$' "$log") of them show what a sentence rules out"
    done
done

say "== uses the compiler rejects (rejected/)"
if cargo +stable check -q -p confirm-rejected --color never > "$LOGS/rejected-control.txt" 2>&1; then
    say "REJECTED control forms: compile"
else
    say "REJECTED control forms: DO NOT COMPILE"
fi
expect() { # <feature> <text>...
    local feature="$1" missing=""
    shift
    for toolchain in stable nightly; do
        local log="$LOGS/rejected-$feature-$toolchain.txt"
        if cargo +$toolchain check -q -p confirm-rejected --features "$feature" --target-dir "target/$toolchain" --color never > "$log" 2>&1; then
            say "REJECTED $feature ($toolchain): COMPILES"
            continue
        fi
        missing=""
        for wanted in "$@"; do grep -qF -- "$wanted" "$log" || missing="$missing [$wanted]"; done
        say "REJECTED $feature ($toolchain): ${missing:+WITHOUT$missing: }$(grep -m1 -E '^error' "$log")"
    done
}
expect clone_through_shared_ref 'error[E0308]' 'expected `Tally`, found `&Scope<Tally>`'
expect clone_through_shared_ref_lint 'call to `.clone()` on a reference in this situation does nothing' 'does not implement `Clone`, so calling `clone` on `&di::Scope<'
expect registry_under_catch_unwind 'error[E0277]' 'required because it appears within the type `Registry`'

say "== allocations of the scenario rows (probes/src/bin/allocs.rs)"
for toolchain in stable nightly; do
    for flag in "" "--release"; do
        log="$LOGS/allocs-$toolchain${flag:+-release}.txt"
        cargo +$toolchain run -q $flag -p confirm-probes --bin allocs --target-dir "target/$toolchain" > "$log" 2>&1
        say "ALLOCS $toolchain ${flag:-debug}: exit $?, $(grep -c '^ROW .* SAME: ' "$log") rows the same, $(grep -c '^ROW .* DIFFERS: ' "$log") differ"
    done
done
grep '^ROW' "$LOGS/allocs-stable-release.txt" | tee -a "$SUMMARY"

say "== stack per level of scopes that own each other, and of nested creates (probes/src/bin/stack.rs)"
for toolchain in stable nightly; do
    for flag in "--release" ""; do
        log="$LOGS/stack-$toolchain${flag:+-release}.txt"
        {
            cargo +$toolchain run -q $flag -p confirm-probes --bin stack --target-dir "target/$toolchain"
            cargo +$toolchain run -q $flag -p confirm-probes --bin stack --target-dir "target/$toolchain" -- nested
        } > "$log" 2>&1
        say "-- $toolchain ${flag:-unoptimized}"
        grep -E '^(STACK|NESTED)' "$log" | sed -E 's/^STACK (un)?optimized //; s/^NESTED (un)?optimized \| /creates inside each other | /' | tee -a "$SUMMARY"
    done
done
say "-- stable, release profile with codegen-units = 1 (a setting of the app, not of the crate)"
CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 cargo +stable run -q --release -p confirm-probes --bin stack --target-dir target/variants/cgu1 -- nested > "$LOGS/stack-cgu1-nested.txt" 2>&1
grep '^NESTED' "$LOGS/stack-cgu1-nested.txt" | sed -E 's/^NESTED optimized \| /creates inside each other | /' | tee -a "$SUMMARY"

say "== tests/stack.rs of the crate under other profiles than cargo's two defaults"
variant() { # <name> <cargo test flags> <VAR=value>...
    local name="$1" flags="$2" log which="--test stack" what="tests/stack.rs"
    shift 2
    log="$LOGS/crate-stack-$name.txt"
    if [ "$PROFILES" = yes ]; then
        which="--no-fail-fast"
        what="all tests"
    fi
    # shellcheck disable=SC2086
    env "$@" cargo +stable test $flags --manifest-path "$CRATE/Cargo.toml" --target-dir "target/crate-variants/$name" $which --color never > "$log" 2>&1
    say "CRATE $what, $name: $(results "$log")$(grep -oE 'takes [0-9]+ bytes of stack[^,]*, and the (crate )?docs( of Builder::max_depth)? say [0-9.=]+' "$log" | sed 's/^/; /' | tr -d '\n')"
    grep -E '^test .* FAILED$' "$log" | sed 's/^/    /' | tee -a "$SUMMARY"
}
variant default-debug "" CONFIRM=1
variant default-release "--release" CONFIRM=1
variant dev-opt-level-1 "" CARGO_PROFILE_DEV_OPT_LEVEL=1
variant release-debug-assertions "--release" CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true
variant release-codegen-units-1 "--release" CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
variant release-opt-level-z "--release" CARGO_PROFILE_RELEASE_OPT_LEVEL=z
variant release-lto-fat "--release" CARGO_PROFILE_RELEASE_LTO=fat

say "== a package of the crate: what it holds, and its tests on their own"
rm -rf target/package target/package-test
cargo +stable package --allow-dirty --manifest-path "$CRATE/Cargo.toml" --target-dir target/package > "$LOGS/package.txt" 2>&1
say "PACKAGE: exit $?: $(grep -E 'Packaged' "$LOGS/package.txt" | sed 's/^ *//')"
tar -tzf target/package/package/di-0.3.0.crate | sort > "$LOGS/package-files.txt"
say "PACKAGE files: $(wc -l < "$LOGS/package-files.txt"), outside src, examples, tests and the root files: $(grep -vcE '^di-0\.3\.0/((src|examples|tests)/|(\.cargo_vcs_info\.json|Cargo\.lock|Cargo\.toml|Cargo\.toml\.orig|LICENSE-APACHE|LICENSE-MIT|README\.md)$)' "$LOGS/package-files.txt")"
cargo +stable test --manifest-path target/package/package/di-0.3.0/Cargo.toml --target-dir target/package-test --color never > "$LOGS/package-test.txt" 2>&1
say "PACKAGE tests of the unpacked package: exit $?, $(results "$LOGS/package-test.txt")"
cargo +stable run -q --example editor --manifest-path target/package/package/di-0.3.0/Cargo.toml --target-dir target/package-test > "$LOGS/package-example.txt" 2>&1
say "PACKAGE example of the unpacked package: exit $?, $(wc -l < "$LOGS/package-example.txt") lines"

say "== copies of the crate with one thing changed, below target/mutants (the crate is not touched)"
mutant() { # <name>: a fresh copy of the crate's files
    local dir="target/mutants/$1"
    rm -rf "$dir"
    mkdir -p "$dir"
    cp -r "$CRATE/Cargo.toml" "$CRATE/README.md" "$CRATE/LICENSE-APACHE" "$CRATE/LICENSE-MIT" "$CRATE/src" "$CRATE/examples" "$CRATE/tests" "$dir/"
    rm -rf "$dir/tests/fixtures/target"
    # A workspace of its own, so that cargo does not look for one above it.
    printf '\n[workspace]\n' >> "$dir/Cargo.toml"
    echo "$dir"
}
# 1. Without the Debug impl of Children the library does not build.
dir="$(mutant no-debug)"
python - "$dir/src/lib.rs" <<'EOF'
import sys, pathlib
path = pathlib.Path(sys.argv[1])
source = path.read_text(encoding="utf-8")
start = source.index("impl fmt::Debug for Children<'_> {")
end = source.index("/// A link of the chain a scope keeps its children in.")
path.write_text(source[:start] + source[end:], encoding="utf-8", newline="\n")
EOF
cargo +stable check --manifest-path "$dir/Cargo.toml" --target-dir target/mutants-target --color never > "$LOGS/mutant-no-debug.txt" 2>&1
say "MUTANT no Debug for Children: cargo check exit $?: $(grep -m1 -E '^error' "$LOGS/mutant-no-debug.txt")"
# 2. Files that are not the crate next to it: the include list keeps them out, and the test of
#    the list passes; with the include list taken out, the test names them.
dir="$(mutant strays)"
mkdir -p "$dir/plans" "$dir/.idea"
echo "a plan" > "$dir/plans/plan.md"
echo "ide" > "$dir/.idea/workspace.xml"
echo "ci" > "$dir/.travis.yml"
cargo +stable test --manifest-path "$dir/Cargo.toml" --target-dir target/mutants-target --test package --color never > "$LOGS/mutant-strays-include.txt" 2>&1
say "MUTANT strays beside the crate, include list as it is: tests/package.rs $(results "$LOGS/mutant-strays-include.txt")"
python - "$dir/Cargo.toml" <<'EOF'
import sys, pathlib, re
path = pathlib.Path(sys.argv[1])
source = path.read_text(encoding="utf-8")
changed = re.sub(r"include = \[.*?\]\n", 'exclude = ["/tests/must_not_compile.rs", "/tests/package.rs"]\n', source, flags=re.S)
assert changed != source
path.write_text(changed, encoding="utf-8", newline="\n")
EOF
cargo +stable test --manifest-path "$dir/Cargo.toml" --target-dir target/mutants-target --test package --color never > "$LOGS/mutant-strays-exclude.txt" 2>&1
say "MUTANT strays beside the crate, an exclude list in its place: tests/package.rs $(results "$LOGS/mutant-strays-exclude.txt"): $(grep -m1 -oE 'files that are not the crate: .*' "$LOGS/mutant-strays-exclude.txt")"
# 3. Files that are not sources inside src, examples and tests are packaged, and the test of the
#    list does not notice: an include list is matched against the directory, not against git.
dir="$(mutant junk)"
echo "notes" > "$dir/src/notes.txt"
echo "log" > "$dir/tests/run.log"
echo "backup" > "$dir/examples/editor.rs.orig"
cargo +stable package --list --allow-dirty --offline --manifest-path "$dir/Cargo.toml" > "$LOGS/mutant-junk-list.txt" 2>&1
cargo +stable test --manifest-path "$dir/Cargo.toml" --target-dir target/mutants-target --test package --color never > "$LOGS/mutant-junk.txt" 2>&1
say "MUTANT junk inside src, tests and examples: packaged $(grep -cE 'notes\.txt|run\.log|editor\.rs\.orig' "$LOGS/mutant-junk-list.txt") of 3; tests/package.rs $(results "$LOGS/mutant-junk.txt")"
rm -rf target/mutants
say "== done; the summary is $SUMMARY, below the directory of this script"
