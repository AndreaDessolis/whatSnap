#!/usr/bin/env python3
"""Builds backend/abprop_names.tsv.gz: WA Web's feature flag names, types and
defaults, which "Export Server Flags" puts next to the values the server sends.

  python3 tools/abprop_names.py <wa-web-bundle.js or folder of bundles>...

It reads WA Web's WAWebABPropsConfigs module (name: [code, type, default, ...])
and keeps the largest copy found, as WA Web ships it in several chunks.
"""

import gzip
import os
import re
import sys

START = '__d("WAWebABPropsConfigs"'
ENTRY = re.compile(r'([A-Za-z0-9_$]+|"(?:[^"\\]|\\.)*"):\[(\d+),"(\w+)",')


def js_value(text, i):
    """Reads one JS literal at text[i:]; returns (python string, end index)."""
    if text.startswith("!0", i):
        return "True", i + 2
    if text.startswith("!1", i):
        return "False", i + 2
    if text[i] == '"':
        j, out = i + 1, ""
        while text[j] != '"':
            if text[j] == "\\":
                nxt = text[j + 1]
                if nxt == "u":
                    out += chr(int(text[j + 2 : j + 6], 16))
                    j += 6
                    continue
                out += {"n": " ", "t": " "}.get(nxt, nxt)
                j += 2
                continue
            out += text[j]
            j += 1
        return out, j + 1
    m = re.compile(r"[^,\]]*").match(text, i)
    return m.group(0), m.end()


def parse(text):
    i = text.find(START)
    if i < 0:
        return {}
    end = text.find("__d(", i + len(START))
    body = text[i : end if end > 0 else len(text)]
    rows = {}
    for m in ENTRY.finditer(body):
        name = m.group(1).strip('"')
        default, _ = js_value(body, m.end())
        rows.setdefault(int(m.group(2)), (name, m.group(3), default.replace("\t", " ")))
    return rows


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    paths = []
    for arg in sys.argv[1:]:
        if os.path.isdir(arg):
            paths += [os.path.join(arg, n) for n in sorted(os.listdir(arg)) if n.endswith(".js")]
        else:
            paths.append(arg)
    best = {}
    for path in paths:
        text = open(path, encoding="utf-8", errors="replace").read()
        rows = parse(text)
        if len(rows) > len(best):
            best = rows
    if not best:
        sys.exit("No WAWebABPropsConfigs found")
    lines = [f"{code}\t{name}\t{kind}\t{default}" for code, (name, kind, default) in sorted(best.items())]
    dest = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "backend", "abprop_names.tsv.gz")
    with gzip.GzipFile(dest, "wb", compresslevel=9, mtime=0) as f:
        f.write(("\n".join(lines) + "\n").encode("utf-8"))
    print(f"{len(best)} flags -> {os.path.normpath(dest)}")


if __name__ == "__main__":
    main()
