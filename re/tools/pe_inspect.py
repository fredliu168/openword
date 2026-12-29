#!/usr/bin/env python3
"""Minimal dependency-free PE inspector used for WPS Writer triage.

Outputs sections, imports (DLL + symbol), exports (name, ordinal, RVA) and
basic identity facts. Works on PE32/PE32+.
"""
import argparse
import hashlib
import json
import math
import struct
import sys
from collections import Counter


def u16(d, o):
    return struct.unpack_from("<H", d, o)[0]


def u32(d, o):
    return struct.unpack_from("<I", d, o)[0]


def u64(d, o):
    return struct.unpack_from("<Q", d, o)[0]


def cstr(d, o, limit=512):
    if o <= 0 or o >= len(d):
        return ""
    end = d.find(b"\x00", o, min(len(d), o + limit))
    if end < 0:
        end = min(len(d), o + limit)
    return d[o:end].decode("utf-8", "replace")


def entropy(b):
    if not b:
        return 0.0
    c = Counter(b)
    n = len(b)
    return -sum((v / n) * math.log2(v / n) for v in c.values())


class PE:
    def __init__(self, path):
        self.path = path
        with open(path, "rb") as f:
            self.d = f.read()
        d = self.d
        self.sha256 = hashlib.sha256(d).hexdigest()
        if d[:2] != b"MZ":
            raise ValueError("not MZ")
        self.pe = u32(d, 0x3C)
        if d[self.pe:self.pe + 4] != b"PE\x00\x00":
            raise ValueError("not PE")
        fh = self.pe + 4
        self.machine = u16(d, fh)
        self.nsec = u16(d, fh + 2)
        self.timestamp = u32(d, fh + 4)
        self.optsz = u16(d, fh + 16)
        self.characteristics = u16(d, fh + 18)
        oh = fh + 20
        self.magic = u16(d, oh)
        self.ep = u32(d, oh + 16)
        self.image_base = u32(d, oh + 28) if self.magic == 0x10B else u64(d, oh + 24)
        self.size_of_image = u32(d, oh + 56)
        self.subsystem = u16(d, oh + 68)
        self.dll_chars = u16(d, oh + 70)
        self.dirs = []
        dd = oh + (96 if self.magic == 0x10B else 112)
        self.dd_count = u32(d, oh + (92 if self.magic == 0x10B else 108))
        for i in range(min(self.dd_count, 16)):
            self.dirs.append((u32(d, dd + 8 * i), u32(d, dd + 8 * i + 4)))
        self.sections = []
        so = oh + self.optsz
        for i in range(self.nsec):
            s = so + 40 * i
            name = d[s:s + 8].rstrip(b"\x00").decode("latin1")
            vsize, vaddr, rsize, rptr = struct.unpack_from("<IIII", d, s + 8)
            chars = u32(d, s + 36)
            raw = d[rptr:rptr + rsize] if rptr and rsize else b""
            self.sections.append(dict(name=name, vaddr=vaddr, vsize=vsize, rsize=rsize,
                                      rptr=rptr, chars=chars, entropy=round(entropy(raw), 3)))

    def rva_to_off(self, rva):
        for s in self.sections:
            if s["vaddr"] <= rva < s["vaddr"] + max(s["vsize"], s["rsize"]):
                delta = rva - s["vaddr"]
                if delta < s["rsize"]:
                    return s["rptr"] + delta
        return None

    def exports(self):
        rva, size = self.dirs[0]
        if not rva:
            return []
        d = self.d
        o = self.rva_to_off(rva)
        if o is None:
            return []
        nfuncs, nnames, funcs_rva, names_rva, ords_rva = struct.unpack_from("<IIIII", d, o + 20)
        out = []
        by_name = {}
        for i in range(nnames):
            nr = u32(d, self.rva_to_off(names_rva) + 4 * i)
            no = self.rva_to_off(nr)
            nm = cstr(d, no) if no is not None else ""
            by_name.setdefault(u16(d, self.rva_to_off(ords_rva) + 2 * i), nm)
        fo = self.rva_to_off(funcs_rva)
        for i in range(nfuncs):
            fr = u32(d, fo + 4 * i)
            if fr:
                out.append(dict(ordinal=i, name=by_name.get(i, ""), rva=fr))
        return out

    def imports(self):
        rva, size = self.dirs[1]
        d = self.d
        if not rva:
            return []
        o = self.rva_to_off(rva)
        out = []
        thunk_size = 4
        while True:
            oft, ts, fc, name_rva, ft = struct.unpack_from("<IIIII", d, o)
            if not name_rva:
                break
            dll = cstr(d, self.rva_to_off(name_rva))
            base = self.image_base
            t = self.rva_to_off(oft or ft)
            syms = []
            while True:
                v = u32(d, t)
                if not v:
                    break
                if v & 0x80000000:
                    syms.append(f"ord#{v & 0xFFFF}")
                else:
                    syms.append(cstr(d, self.rva_to_off(v & 0x7FFFFFFF) + 2))
                t += thunk_size
            out.append(dict(dll=dll, symbols=syms))
            o += 20
        return out

    def summary(self):
        return dict(path=self.path, size=len(self.d), sha256=self.sha256, machine=hex(self.machine),
                    magic=hex(self.magic), timestamp=self.timestamp, image_base=hex(self.image_base),
                    entry_rva=hex(self.ep), entry_va=hex(self.image_base + self.ep),
                    subsystem=self.subsystem, dll=bool(self.characteristics & 0x2000),
                    sections=self.sections)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("path")
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--imports", action="store_true")
    ap.add_argument("--exports", action="store_true")
    ap.add_argument("--filter", default="")
    ap.add_argument("-o", "--out", default="")
    a = ap.parse_args()
    pe = PE(a.path)
    if a.imports:
        for imp in pe.imports():
            print(f"[{imp['dll']}]")
            for s in imp["symbols"]:
                if a.filter.lower() in s.lower():
                    print("  " + s)
        return
    if a.exports:
        for e in pe.exports():
            if a.filter.lower() in e["name"].lower():
                print(f"{e['ordinal']:5d} {e['rva']:#010x} {e['name']}")
        return
    if a.json:
        s = pe.summary()
        s["exports"] = pe.exports()
        s["imports"] = pe.imports()
        with open(a.out, "w", encoding="utf-8", newline="\n") as f:
            json.dump(s, f, indent=1, ensure_ascii=False)
        return
    s = pe.summary()
    for k, v in s.items():
        if k != "sections":
            print(f"{k}: {v}")
    for sec in s["sections"]:
        print(f"  {sec['name']:<8} va={sec['vaddr']:#010x} vs={sec['vsize']:#x} raw={sec['rsize']:#x} ptr={sec['rptr']:#x} H={sec['entropy']}")


if __name__ == "__main__":
    main()
