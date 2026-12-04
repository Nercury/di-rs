#!/usr/bin/env bash
# Re-runs the probe suites of the three verifiers against the build under test, each in its own
# directory and with its own script, unchanged. Those scripts write below their own target/
# (build output and logs, ignored by the repository) and overwrite their last transcripts, so
# the transcripts are copied here first: target/logs/suites/before/<suite>, and after the run
# target/logs/suites/after/<suite>.
#
#   bash suites.sh                 all three
#   bash suites.sh author audit    only these (names: author, audit, evolution)
#   AUDIT_QUICK=quick bash suites.sh audit    the audit without its 10,000-children probe
set -u
cd "$(dirname "$0")"
HERE="$(pwd)"
OUT="$HERE/target/logs/suites"
mkdir -p "$OUT/before" "$OUT/after"
WANTED="${*:-author audit evolution}"

keep() { # <before|after> <suite> <files...>
    local when="$1" suite="$2"
    shift 2
    mkdir -p "$OUT/$when/$suite"
    for file in "$@"; do
        [ -f "$file" ] && cp "$file" "$OUT/$when/$suite/"
    done
}

for suite in $WANTED; do
    start=$(date +%s)
    case "$suite" in
        author)
            dir=../final-author
            keep before author "$dir/target/logs/summary.txt"
            (cd "$dir" && bash run.sh) > "$OUT/after/author-console.txt" 2>&1
            status=$?
            keep after author "$dir"/target/logs/*.txt
            ;;
        audit)
            dir=../final-audit
            keep before audit "$dir/target/logs/probes.txt"
            (cd "$dir" && bash run-probes.sh ${AUDIT_QUICK:-}) > "$OUT/after/audit-console.txt" 2>&1
            status=$?
            keep after audit "$dir/target/logs/probes.txt" "$dir"/target/logs/fixture-*.txt
            ;;
        evolution)
            dir=../final-evolution
            keep before evolution "$dir/target/logs/summary.txt" "$dir/target/logs/tests.txt"
            (cd "$dir" && bash run-all.sh) > "$OUT/after/evolution-console.txt" 2>&1
            status=$?
            keep after evolution "$dir"/target/logs/*.txt
            ;;
        *)
            echo "unknown suite $suite"
            continue
            ;;
    esac
    echo "SUITE $suite: exit $status, $(($(date +%s) - start)) s"
done
