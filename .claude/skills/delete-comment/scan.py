"""List every plain `//` comment under a path, string-aware, for the delete-comment skill.

Usage: python3 scan.py <repo> <out.json> [path ...]   (paths relative to the repo; default: the whole repo)
Writes {"head": <commit>, "rows": [{id, file, line, end, where, own, text, code}]}. Consecutive own-line
comments are one row. `where`: rust, wgsl-file, or in-string (a `//` inside a Rust string: WGSL or text the
app shows; never delete those). `///` and `//!` are rustdoc and left out.
"""
import json
import re
import subprocess
import sys

repo, out, paths = sys.argv[1], sys.argv[2], sys.argv[3:] or ["."]
git = lambda *a: subprocess.run(["git", *a], cwd=repo, capture_output=True, text=True).stdout
head = git("rev-parse", "--short", "HEAD").strip()
files = [f for f in git("ls-files", "--", *paths).split() if f.endswith((".rs", ".wgsl"))]


def rust_comments(src):
    i, n, line, out = 0, len(src), 1, []
    while i < n:
        c = src[i]
        if c == "\n":
            line += 1
            i += 1
            continue
        if src.startswith("//", i):
            j = src.find("\n", i)
            j = n if j < 0 else j
            t = src[i:j]
            if not (t.startswith("///") or t.startswith("//!")) or t.startswith("////"):
                out.append((line, t, "rust"))
            i = j
            continue
        if src.startswith("/*", i):
            depth, i = 1, i + 2
            while i < n and depth:
                if src.startswith("/*", i):
                    depth += 1
                    i += 2
                elif src.startswith("*/", i):
                    depth -= 1
                    i += 2
                else:
                    line += src[i] == "\n"
                    i += 1
            continue
        m = re.match(r'b?r(#*)"', src[i : i + 20])
        if m and (i == 0 or not (src[i - 1].isalnum() or src[i - 1] == "_")):
            close = '"' + m.group(1)
            i += m.end()
            j = src.find(close, i)
            j = n if j < 0 else j
            body = src[i:j]
            for k, l in enumerate(body.split("\n")):
                if "//" in l:
                    out.append((line + k, l[l.find("//") :], "in-string"))
            line += body.count("\n")
            i = j + len(close)
            continue
        if c == '"':
            i += 1
            start = i
            while i < n and src[i] != '"':
                i += 2 if src[i] == "\\" else 1
            body = src[start:i]
            for k, l in enumerate(body.split("\n")):
                p = l.find("//")
                if p >= 0 and "://" not in l[max(0, p - 1) : p + 2]:
                    out.append((line + k, l[p:], "in-string"))
            line += body.count("\n")
            i += 1
            continue
        if c == "'":
            m = re.match(r"'(\\.[^']*|[^'\\])'", src[i : i + 12])
            if m:
                i += m.end()
                continue
        i += 1
    return out


rows = []
for f in files:
    src = open(f"{repo}/{f}", encoding="utf-8").read()
    lines = src.split("\n")
    if f.endswith(".wgsl"):
        hits = [(k + 1, l[l.find("//") :], "wgsl-file") for k, l in enumerate(lines) if "//" in l]
    else:
        hits = rust_comments(src)
    prev = None
    for ln, t, where in hits:
        own = lines[ln - 1].strip().startswith("//")
        if own and prev and prev["where"] == where and prev["own"] and prev["end"] == ln - 1:
            prev["text"] += "\n" + t.strip()
            prev["end"] = ln
            continue
        prev = dict(file=f, line=ln, end=ln, where=where, own=own, text=t.strip(), code="" if own else lines[ln - 1].strip())
        rows.append(prev)
for k, r in enumerate(rows):
    r["id"] = k
json.dump(dict(head=head, rows=rows), open(out, "w"))
print(head, len(rows), "comments in", len(files), "files")
