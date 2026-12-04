"""Compares what the attack probes printed for the research build and for the crate.

    python tools/compare_probes.py target/logs/probes-research.txt target/logs/probes-crate.txt

Both transcripts are written by probes.sh. A probe is a line `PROBE <build> <id> <verdict>: <detail>`
(or `PROBE <build> <id>: <detail>` for the ones that only report). For each profile the probes of
both builds are matched by id and their lines compared after taking out what is expected to
differ without meaning anything: the name of the build, line and column numbers of the probe
sources, and measured times. What then differs is printed with both lines; the exit codes of the
probe programs are compared as well.
"""
import re
import sys

VERDICTS = ("OK", "DEFECT", "HOLE", "NOTE", "ACCEPTED", "REJECTED")
TIMED = ("p6i ", "many n=", "many OK", "many DEFECT")


def normal(text):
    text = re.sub(r"\.rs:\d+:\d+", ".rs:L:C", text)
    return text


def parse(path):
    """profile -> ({id: (verdict, detail)}, [(command, exit code)])"""
    result = {}
    profile = None
    command = None
    for raw in open(path, encoding="utf-8", errors="replace"):
        line = raw.rstrip("\n")
        header = re.match(r"== probes, \w+, (\w+)", line)
        if header:
            profile = header.group(1)
            result[profile] = ({}, [])
            continue
        if profile is None:
            continue
        probes, exits = result[profile]
        if line.startswith("$ "):
            # the directory of the binaries differs between the two builds
            command = re.sub(r"^\$ \S*/(\w+)(\.exe)?", r"\1", line).strip()
            continue
        done = re.match(r"  -> exit (\d+)", line)
        if done:
            exits.append((command, done.group(1)))
            continue
        probe = re.match(r"PROBE \S+ (.*)", line)
        if not probe:
            continue
        rest = probe.group(1)
        found = re.match(r"(.*?) (%s): (.*)" % "|".join(VERDICTS), rest)
        if found:
            ident, verdict, detail = found.groups()
        else:
            ident, _, detail = rest.partition(": ")
            verdict = "-"
        if ident.startswith(TIMED) or rest.startswith(TIMED):
            detail = re.sub(r"\d+(\.\d+)?", "#", detail)
            if rest.startswith("many n="):
                ident = re.sub(r"ns per child.*", "", rest).strip()
                detail = "(times)"
        probes[ident] = (verdict, normal(detail))
    return result


def main():
    research, crate = parse(sys.argv[1]), parse(sys.argv[2])
    total_same = total_diff = 0
    for profile in ("debug", "release"):
        if profile not in research or profile not in crate:
            print(f"== {profile}: missing in one transcript")
            continue
        (old, old_exits), (new, new_exits) = research[profile], crate[profile]
        same = [ident for ident in old if ident in new and old[ident] == new[ident]]
        differ = [ident for ident in old if ident in new and old[ident] != new[ident]]
        only_old = [ident for ident in old if ident not in new]
        only_new = [ident for ident in new if ident not in old]
        total_same += len(same)
        total_diff += len(differ)
        print(f"== {profile}: {len(old)} probes of the research build, {len(new)} of the crate")
        print(f"   same verdict and same detail: {len(same)}")
        print(f"   differ: {len(differ)}")
        for ident in differ:
            print(f"   - {ident}")
            print(f"       research: {old[ident][0]}: {old[ident][1][:400]}")
            print(f"       crate:    {new[ident][0]}: {new[ident][1][:400]}")
        print(f"   only the research build: {len(only_old)}")
        for ident in only_old:
            print(f"   - {ident}: {old[ident][0]}: {old[ident][1][:200]}")
        print(f"   only the crate: {len(only_new)} ({sum(1 for i in only_new if new[i][0] == 'OK')} OK, "
              f"{sum(1 for i in only_new if new[i][0] == 'DEFECT')} DEFECT, "
              f"{sum(1 for i in only_new if new[i][0] in ('NOTE', '-'))} NOTE or report)")
        for ident in only_new:
            if new[ident][0] == "DEFECT":
                print(f"   - DEFECT {ident}: {new[ident][1][:300]}")
        defects = [ident for ident in new if new[ident][0] == "DEFECT"]
        print(f"   verdicts of the crate: " + ", ".join(
            f"{verdict} {sum(1 for i in new if new[i][0] == verdict)}" for verdict in VERDICTS + ("-",)))
        print(f"   DEFECT lines of the crate: {defects if defects else 'none'}")
        old_codes, new_codes = dict(old_exits), dict(new_exits)
        for command in old_codes:
            if command in new_codes and old_codes[command] != new_codes[command]:
                print(f"   exit code differs for `{command}`: research {old_codes[command]}, crate {new_codes[command]}")
        print("   exit codes of the crate: " + ", ".join(f"{command}={code}" for command, code in new_exits))
    print(f"== in both profiles: {total_same} probes the same, {total_diff} differ")


main()
