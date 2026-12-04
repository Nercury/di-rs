"""Line counts of each patched copy against the file it was copied from.

Prints one row per copy: lines added and removed, and the same counting code only (a line that
is not blank and not a comment). The regions between `// <MARK> begin` and `// <MARK> end` lines,
and single lines that end in `// <MARK>`, can be counted on their own and left out of the main
row: `--split EVO-ASYNC-HOOKS`. `--split` may be given several times.

Usage: python tools/diffstat.py [--split MARK]... ORIGINAL COPY [ORIGINAL COPY ...]
"""
import difflib
import sys


def is_code(line):
    text = line.strip()
    return bool(text) and not text.startswith('//')


def count(original, copy):
    added = removed = added_code = removed_code = 0
    for line in difflib.unified_diff(original, copy, n=0, lineterm=''):
        if line.startswith('+++') or line.startswith('---') or line.startswith('@@'):
            continue
        if line.startswith('+'):
            added += 1
            added_code += is_code(line[1:])
        elif line.startswith('-'):
            removed += 1
            removed_code += is_code(line[1:])
    return added, removed, added_code, removed_code


def read(path):
    with open(path, encoding='utf-8') as file:
        return file.read().split('\n')


def without(lines, mark):
    """`lines` without the marked regions, and the marked regions alone."""
    kept, marked, inside = [], [], False
    for line in lines:
        text = line.strip()
        if text.startswith(f'// {mark} begin'):
            inside = True
        elif text.startswith(f'// {mark} end'):
            inside = False
        elif inside or text.endswith(f'// {mark}'):
            marked.append(line)
        else:
            kept.append(line)
    return kept, marked


def main(args):
    marks = []
    while args and args[0] == '--split':
        marks.append(args[1])
        args = args[2:]
    print(f"{'copy':<52} {'added':>6} {'removed':>8} {'added code':>11} {'removed code':>13}")
    for original, copy in zip(args[::2], args[1::2]):
        original_lines, copy_lines = read(original), read(copy)
        extras = []
        for mark in marks:
            copy_lines, marked = without(copy_lines, mark)
            if marked:
                extras.append((mark, len(marked), sum(is_code(line) for line in marked)))
        added, removed, added_code, removed_code = count(original_lines, copy_lines)
        print(f'{copy:<52} {added:>6} {removed:>8} {added_code:>11} {removed_code:>13}')
        for mark, lines, code in extras:
            print(f"{'  + block ' + mark:<52} {lines:>6} {0:>8} {code:>11} {0:>13}")


main(sys.argv[1:])
