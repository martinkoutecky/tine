"""Fail when a crate's public interface shows another crate's raw types or accessors.

Usage: python3 -I api_rules.py <api-rules.tsv> <api-allow.tsv> <crate>=<public-api.txt> ...

api-rules.tsv rows: owner crate, regex over a public-api.txt line, the reason. A rule applies to every
crate except its owner. api-allow.tsv rows: crate, an exact public-api.txt line that matches a rule but
is allowed (existing debt). An allow line that no longer occurs is an error too, so the list stays exact
and can only shrink.
"""
import re
import sys


def rows(path):
    with open(path, encoding="utf-8") as f:
        return [line.rstrip("\n").split("\t") for line in f if line.strip() and not line.startswith("#")]


rules = [(owner, re.compile(pattern), pattern, why) for owner, pattern, why in rows(sys.argv[1])]
allow = rows(sys.argv[2])
bad = []
for arg in sys.argv[3:]:
    crate, snapshot = arg.split("=", 1)
    with open(snapshot, encoding="utf-8") as f:
        lines = [line.rstrip("\n") for line in f]
    allowed = {line for c, line in allow if c == crate}
    for line in lines:
        for owner, regex, pattern, why in rules:
            if owner != crate and regex.search(line) and line not in allowed:
                bad.append(f"{crate}: {line}\n    owner {owner}, /{pattern}/: {why}")
    for line in sorted(allowed - set(lines)):
        bad.append(f"{crate}: no longer in the interface, delete it from api-allow.tsv: {line}")
print("\n".join(bad) if bad else "api rules: ok")
sys.exit(1 if bad else 0)
