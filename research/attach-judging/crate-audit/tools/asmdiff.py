"""Compares the machine code of two builds function by function, from the assembly rustc wrote.

    python tools/asmdiff.py <research .s files> -- <crate .s files> [--show NAME]

Both sides were compiled from the same calls (code/paths.rs), one against research/attach/di and
one against the `di` crate; code.sh passes the assembly of the calling crate and of the library
for each side. A function is named by the identifiers in its mangled name (v0 mangling), without
the hashes that differ from crate to crate, and `Scope<P>::run_shared` of the research build is
`Cx::run_shared` of the crate, so the two are matched under one name. Functions that have the
same name on a side (the closures of one generic function) are matched as a group.

For each name present on both sides, three levels of sameness, from strict to loose:

    text      the same instructions with the same operands, symbol names and labels aside
    shape     the same instructions with the same kinds of operands, register names aside
    opcodes   the same sequence of opcodes
    differs   none of these; the number of instructions on each side is printed

`--show NAME` prints both sides of every function whose name contains NAME.
"""
import re
import sys
from collections import defaultdict

REGISTER = re.compile(r"%[a-z0-9]+")
# A 64-bit constant: in this code, half of a `TypeId`, which differs from crate to crate.
WIDE = re.compile(r"\$-?\d{10,}")
# The cleanup code of a function (`?dtor$N@?0?<function>@4HA`), which unwinding runs.
FUNCLET = re.compile(r"^\?dtor\$(\d+)@\?0\?(.*)@4HA$")
SYMBOL = re.compile(r"(_R[0-9A-Za-z_]+|__xmm@[0-9a-f]+|__ymm@[0-9a-f]+|__real@[0-9a-f]+|\.L[A-Za-z0-9_$.]+|anon\.[0-9a-f]+\.\d+|[A-Za-z_][A-Za-z0-9_]*\$[A-Za-z0-9_$.]*)")


def idents(name):
    """The identifiers of a v0-mangled name, in order, without hashes and back references."""
    if not name.startswith("_R"):
        return [name]
    out = []
    i, n = 2, len(name)
    base62 = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"

    def skip_number(at):
        while at < n and name[at] in base62:
            at += 1
        return at + 1  # the closing `_`

    while i < n:
        c = name[i]
        if c.isdigit():
            j = i
            while j < n and name[j].isdigit():
                j += 1
            length = int(name[i:j])
            if j < n and name[j] == "_":
                j += 1
            out.append(name[j : j + length] if length else "{closure}")
            i = j + length
        elif name.startswith("Cs", i) or c in "BsLG":
            i = skip_number(i + (2 if name.startswith("Cs", i) else 1))
        elif c == "K":
            # A constant: its type and its value, or a back reference to one named before.
            if name[i + 1] == "B":
                i = skip_number(i + 2)
                continue
            j = i + 2
            while j < n and name[j] != "_":
                j += 1
            out.append("#" + name[i + 2 : j])
            i = j + 1
        else:
            i += 1
    return out


def key_of(name):
    funclet = FUNCLET.match(name)
    if funclet:
        return key_of(funclet.group(2)) + " [cleanup]"
    # `+ Send + Sync` on what the registry stores is in the names of the crate only.
    parts = [part for part in idents(name) if part not in ("paths", "audit_attach", "audit_crate", "marker", "Send", "Sync")]
    key = "::".join(parts)
    # The two functions that moved from the scope to the context.
    key = re.sub(r"di::(Scope|Cx)::(run_shared|run_exclusive|emit|emit_mut)\b", r"di::\2", key)
    return key


def functions(paths):
    """key -> list of functions; a function is a list of instruction lines."""
    result = defaultdict(list)
    for path in paths:
        name, body = None, []
        for raw in open(path, encoding="utf-8", errors="replace"):
            line = raw.rstrip("\n")
            if line and not line[0].isspace() and line.endswith(":") and not line.startswith((".", "#")):
                if name and body:
                    result[key_of(name)].append(body)
                name, body = line[:-1].strip('"'), []
                continue
            text = line.strip()
            if not text or text.startswith((".", "#")):
                continue
            if line[0].isspace() and name:
                body.append(re.sub(r"\s+", " ", text))
        if name and body:
            result[key_of(name)].append(body)
    return result


def text_form(body):
    return tuple(WIDE.sub("$WIDE", SYMBOL.sub("SYM", line)) for line in body)


def shape_form(body):
    return tuple(REGISTER.sub("%r", re.sub(r"-?\d+\(", "N(", line)) for line in text_form(body))


def opcode_form(body):
    return tuple(line.split(" ", 1)[0] for line in body)


def level(old, new):
    """How alike two groups of functions are."""
    for name, form in (("text", text_form), ("shape", shape_form), ("opcodes", opcode_form)):
        if sorted(form(body) for body in old) == sorted(form(body) for body in new):
            return name
    return "differs"


def main():
    args = sys.argv[1:]
    show = None
    if "--show" in args:
        at = args.index("--show")
        show = args[at + 1]
        del args[at : at + 2]
    split = args.index("--")
    old, new = functions(args[:split]), functions(args[split + 1 :])

    if show:
        for key in sorted(set(old) | set(new)):
            if show in key:
                for side, group in (("research", old.get(key, [])), ("crate", new.get(key, []))):
                    for body in group:
                        print(f"--- {side}: {key} ({len(body)} instructions)")
                        print("\n".join("    " + line for line in body))
        return

    def ours(key):
        # The library, the calls, and what the compiler instantiated for them.
        return "di::" in key or re.fullmatch(r"\w+( \[cleanup\])?", key)

    counts = defaultdict(int)
    rows = []
    for key in sorted(set(old) | set(new)):
        a, b = old.get(key), new.get(key)
        if a is None or b is None:
            rows.append(("only research" if b is None else "only crate", key, a or b, None))
            counts["only research" if b is None else "only crate"] += 1
            continue
        how = level(a, b)
        counts[how] += 1
        rows.append((how, key, a, b))

    total = lambda group: sum(len(body) for body in group)
    print(f"functions by name: {len(old)} names in the research build, {len(new)} in the crate")
    print("  " + ", ".join(f"{name}: {counts[name]}" for name in ("text", "shape", "opcodes", "differs", "only research", "only crate")))
    print("\n== the calls (code/paths.rs) and the library functions they reach")
    for how, key, a, b in rows:
        if b is None or not ours(key):
            continue
        print(f"  {how:<8} {total(a):>5} / {total(b):<5} instructions  x{len(a)}  {key[:150]}")
    print("\n== everything that is not the same text")
    for how, key, a, b in rows:
        if how == "text":
            continue
        if b is None:
            print(f"  {how:<14} {total(a):>5} instructions  x{len(a)}  {key[:170]}")
        else:
            print(f"  {how:<14} {total(a):>5} / {total(b):<5} instructions  x{len(a)}/{len(b)}  {key[:150]}")


main()
