#!/usr/bin/env bash
# Counts the two extra mods the way the earlier author judge counted them for the four candidates
# (reference/attach-candidates.md, "The mod author's seat"):
#
# - code lines: lines that are neither blank nor a comment, without the crate attribute line;
# - Rc / Weak / Cell: occurrences as a word outside `use` lines, with `downgrade` and `upgrade`
#   counted as uses of Weak.
#
#   bash count.sh        prints one line per build: this one, its plain variant, the four candidates
set -u
cd "$(dirname "$0")"

code_lines() { cat "$@" | grep -vE '^\s*(//.*)?$' | grep -vcE '^\s*#!\['; }
word() { cat "${@:2}" | grep -vE '^\s*(pub )?use ' | grep -oE "\b($1)\b" | wc -l; }
row() { # <label> <autosave lib.rs> <backup lib.rs>
    printf 'COUNT %-28s lines=%-4s (autosave %s, backup %s)  Rc=%s Weak=%s Cell=%s\n' "$1" \
        "$(code_lines "$2" "$3")" "$(code_lines "$2")" "$(code_lines "$3")" \
        "$(word 'Rc' "$2" "$3")" "$(word 'Weak|downgrade|upgrade' "$2" "$3")" "$(word 'Cell|RefCell' "$2" "$3")"
}

row "attach (this build)" mod-autosave/src/lib.rs mod-backup/src/lib.rs
row "attach, exclusive variant" variant-exclusive/mod-autosave-plain/src/lib.rs variant-exclusive/mod-backup-plain/src/lib.rs
for candidate in components embedded-slot lean-erased static; do
    row "$candidate" "../author/attach-$candidate/mod-autosave/src/lib.rs" "../author/attach-$candidate/mod-backup/src/lib.rs"
done
echo "COUNT ext-repaint (the third crate the variant needs): lines=$(code_lines variant-exclusive/ext-repaint/src/lib.rs)"
