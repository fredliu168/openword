#!/usr/bin/env python3
"""Linear disassembly of a virtual-address range with PE data annotations."""
import argparse
import os
import sys

from capstone import Cs, CS_ARCH_X86, CS_MODE_32, CS_MODE_64

sys.path.insert(0, os.path.dirname(__file__))
from pe_inspect import PE  # noqa: E402


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("path")
    ap.add_argument("rva", type=lambda x: int(x, 0))
    ap.add_argument("--count", type=int, default=50)
    ap.add_argument("--maxbytes", type=int, default=0)
    a = ap.parse_args()
    pe = PE(a.path)
    off = pe.rva_to_off(a.rva)
    if off is None:
        sys.exit("rva not mapped")
    size = a.maxbytes or 8 * a.count + 16
    code = pe.d[off:off + size]
    md = Cs(CS_ARCH_X86, CS_MODE_32 if pe.magic == 0x10B else CS_MODE_64)
    for i, ins in enumerate(md.disasm(code, pe.image_base + a.rva)):
        if i >= a.count:
            break
        note = ""
        for tok in ins.op_str.replace("[", " ").replace("]", " ").replace(",", " ").split():
            if tok.startswith("0x"):
                try:
                    v = int(tok, 16)
                except ValueError:
                    continue
                if pe.image_base <= v < pe.image_base + pe.size_of_image:
                    rva = v - pe.image_base
                    ro = pe.rva_to_off(rva)
                    if ro is not None and v not in (pe.image_base + a.rva + ins.size,):
                        raw = pe.d[ro:ro + 80]
                        if len(raw) >= 4 and all(32 <= c < 127 for c in raw[:4]):
                            s = raw.split(b"\x00")[0][:60].decode("ascii", "replace")
                            if len(s) >= 3:
                                note = f'  ; "{s}"'
                        elif raw[:2] not in (b"",) and len(raw) >= 6 and raw[1] == 0 and raw[3] == 0 and raw[5] == 0:
                            try:
                                s16 = raw.decode("utf-16le", "ignore").split("\x00")[0][:40]
                                if len(s16) >= 2 and all(32 <= ord(c) < 127 for c in s16):
                                    note = f'  ; L"{s16}"'
                            except Exception:
                                pass
        print(f"{ins.address:08x}  {ins.bytes.hex():<20} {ins.mnemonic:<8} {ins.op_str}{note}")


if __name__ == "__main__":
    main()
