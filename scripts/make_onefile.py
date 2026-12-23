#!/usr/bin/env python3
"""Wrap the portable Vanish Browser folder into one self-unpacking .exe.

Usage: python scripts/make_onefile.py <launcher.exe> <portable-folder> <out.exe>

Layout: the launcher executable, then a payload:
  u32 count
  per entry: u16 name_len, name (UTF-8, '/' separators), u8 method
             (0 = stored, 1 = raw deflate), u64 unpacked size, data
then a footer: u64 payload_len, 32-byte sha256(payload), b"VNSH1F01".
The launcher (crates/vanish-onefile) reads the footer, unpacks the payload
once into %LOCALAPPDATA%\\VanishBrowser\\OneFile\\<key> and starts
VanishBrowser.exe from there.
"""
import hashlib
import os
import struct
import sys
import zlib

MAGIC = b"VNSH1F01"
CHUNK = 1 << 20
LEVEL = 6


def main():
    if len(sys.argv) != 4:
        print(__doc__)
        return 2
    launcher, folder, out = sys.argv[1:4]
    entries = []
    for base, dirs, names in os.walk(folder):
        dirs.sort()
        names.sort()
        for n in names:
            full = os.path.join(base, n)
            entries.append((os.path.relpath(full, folder).replace(os.sep, "/"), full))
    entries.sort()
    if not entries or len(entries) > 4096:
        raise SystemExit(f"unexpected file count in {folder}: {len(entries)}")

    digest = hashlib.sha256()
    with open(launcher, "rb") as src, open(out, "wb") as dst:
        while True:
            b = src.read(CHUNK)
            if not b:
                break
            dst.write(b)
            digest.update(b)
        payload_len = 0

        def emit(data):
            nonlocal payload_len
            dst.write(data)
            digest.update(data)
            payload_len += len(data)

        emit(struct.pack("<I", len(entries)))
        for rel, full in entries:
            name = rel.encode("utf-8")
            if not name or len(name) > 512 or b"\\" in name or b":" in name:
                raise SystemExit(f"bad file name: {rel!r}")
            size = os.path.getsize(full)
            comp = zlib.compressobj(LEVEL, zlib.DEFLATED, -15)
            chunks = []
            with open(full, "rb") as f:
                while True:
                    b = f.read(CHUNK)
                    if not b:
                        break
                    c = comp.compress(b)
                    if c:
                        chunks.append(c)
            tail = comp.flush()
            if tail:
                chunks.append(tail)
            csize = sum(len(c) for c in chunks)
            method = 1 if csize < size else 0
            emit(struct.pack("<H", len(name)) + name + struct.pack("<BQ", method, size))
            if method == 1:
                for c in chunks:
                    emit(c)
            else:
                with open(full, "rb") as f:
                    while True:
                        b = f.read(CHUNK)
                        if not b:
                            break
                        emit(b)
            print(f"  {rel}: {size} -> {size if method == 0 else csize}", flush=True)
        dst.write(struct.pack("<Q", payload_len) + digest.digest() + MAGIC)
    print(f"one-file exe: {out} ({os.path.getsize(out)} bytes)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
