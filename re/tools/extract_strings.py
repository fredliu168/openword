#!/usr/bin/env python3
"""Extract ASCII and UTF-16LE strings from a binary with file offset + RVA."""
import re
import sys

sys.path.insert(0, __file__.rsplit("\\", 1)[0].rsplit("/", 1)[0])
from pe_inspect import PE  # noqa: E402

ASCII_RE = re.compile(rb"[\x20-\x7e]{4,}")
UTF16_RE = re.compile(rb"(?:[\x20-\x7e]\x00){4,}")


def rva_of(pe, off):
    for s in pe.sections:
        if s["rptr"] <= off < s["rptr"] + s["rsize"]:
            return s["vaddr"] + off - s["rptr"]
    return None


def main():
    pe = PE(sys.argv[1])
    out = sys.argv[2]
    minlen = int(sys.argv[3]) if len(sys.argv) > 3 else 4
    rows = []
    d = pe.d
    for m in ASCII_RE.finditer(d):
        if m.end() - m.start() >= minlen:
            rows.append((m.start(), rva_of(pe, m.start()), "A", m.group().decode("ascii")))
    for m in UTF16_RE.finditer(d):
        s = m.group().decode("utf-16le")
        if len(s) >= minlen:
            rows.append((m.start(), rva_of(pe, m.start()), "W", s))
    rows.sort()
    with open(out, "w", encoding="utf-8", newline="\n") as f:
        for off, rva, kind, s in rows:
            f.write(f"{off:#010x}\t{rva if rva is None else hex(rva)}\t{kind}\t{s}\n")
    print(f"{out}: {len(rows)} strings")


if __name__ == "__main__":
    main()
