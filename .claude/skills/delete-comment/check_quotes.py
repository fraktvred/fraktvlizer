"""Check a verifier's delete verdicts: each quote must be real code within 40 lines of its comment.

Usage: python3 check_quotes.py <repo> <comments.json> <verified.jsonl> [...]
Verdict lines: {"id", "verdict": "delete"|"keep", "quote": "line ⏎ line", "missing"}. A quote's own `//`
comment is stripped first, so a trailing comment can't prove itself. Prints the ids whose delete holds.
"""
import json
import re
import sys

repo, comments, outs = sys.argv[1], sys.argv[2], sys.argv[3:]
rows = {r["id"]: r for r in json.load(open(comments))["rows"]}
strip = lambda s: re.sub(r"\s*//.*$", "", s).strip()
ok, bad, keep = [], [], []
for path in outs:
    for line in open(path):
        if not line.strip():
            continue
        v = json.loads(line)
        if v["verdict"] != "delete":
            keep.append(v["id"])
            continue
        r = rows[v["id"]]
        near = [strip(l) for l in open(f"{repo}/{r['file']}").read().split("\n")[max(0, r["line"] - 40) : r["end"] + 40]]
        parts = [strip(p) for p in v.get("quote", "").split("⏎") if strip(p)]
        (ok if parts and all(any(p and p in l for l in near) for p in parts) else bad).append(v["id"])
print(json.dumps(dict(ok=sorted(ok), bad=sorted(bad), kept=len(keep))))
