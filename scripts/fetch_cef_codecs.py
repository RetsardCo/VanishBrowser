"""Fetch a CEF 158 distribution that includes the H.264/AAC/HEVC codecs.

The official CEF binary distributions are built without the proprietary codecs,
so pages that use MP4, H.264 video or AAC audio (and MSE/HLS players built on
them) cannot play. This script downloads the CEF 158.0.7 archive built from the
official CEF/Chromium sources with `proprietary_codecs=true` and
`ffmpeg_branding="Chrome"` by https://github.com/anomalyco/cef-builds, checks
its SHA-256, and unpacks it in the flat runtime layout that `cef-dll-sys`
expects:

  target/cef-codecs/158.0.7/cef_windows_x86_64/

The last line printed is the base directory to set as CEF_PATH.

Usage: python scripts/fetch_cef_codecs.py [--archive <local.tar.bz2>]
"""

import argparse
import hashlib
import json
import os
import shutil
import sys
import tarfile
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CEF_VERSION = "158.0.7"
ARCHIVE_NAME = "cef_binary_158.0.7+g8900448+chromium-158.0.8127.108_windows64_minimal.tar.bz2"
ARCHIVE_SHA256 = "c489f316efc1eab60e2d3c7b5af6b6431d1216581d21dfd0e54ff6e6248e32a7"
URL = (
    "https://github.com/anomalyco/cef-builds/releases/download/"
    "158.0.7%2Bg8900448%2Bchromium-158.0.8127.108/" + ARCHIVE_NAME
)
BASE = os.path.join(ROOT, "target", "cef-codecs")
ARCHIVE_PATH = os.path.join(BASE, ARCHIVE_NAME)
EXTRACT_BASE = os.path.join(BASE, CEF_VERSION)
CEF_DIR = os.path.join(EXTRACT_BASE, "cef_windows_x86_64")


def sha256_of(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def sha1_of(path):
    h = hashlib.sha1()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def download(dest):
    os.makedirs(os.path.dirname(dest), exist_ok=True)
    tmp = dest + ".part"
    print(f"Downloading {URL}", flush=True)
    req = urllib.request.Request(URL, headers={"User-Agent": "vanish-fetch-cef-codecs"})
    with urllib.request.urlopen(req, timeout=120) as r, open(tmp, "wb") as f:
        shutil.copyfileobj(r, f, length=1 << 20)
    os.replace(tmp, dest)


def extract(archive, out_dir):
    root_name = ARCHIVE_NAME[: -len(".tar.bz2")]
    tmp_dir = out_dir + ".tmp"
    if os.path.isdir(tmp_dir):
        shutil.rmtree(tmp_dir)
    os.makedirs(tmp_dir)
    with tarfile.open(archive, "r:bz2") as tf:
        for m in tf.getmembers():
            parts = m.name.replace("\\", "/").split("/")
            if parts and parts[0] == root_name:
                parts = parts[1:]
            if not parts or not parts[0]:
                continue
            if any(p in ("..", "") for p in parts):
                raise RuntimeError(f"unsafe path in archive: {m.name}")
            # The codec build puts the runtime files under Release/ and Resources/;
            # cef-dll-sys expects them flattened into one directory.
            if parts[0] in ("Release", "Resources"):
                parts = parts[1:]
                if not parts:
                    continue
            dest = os.path.join(tmp_dir, *parts)
            if m.isdir():
                os.makedirs(dest, exist_ok=True)
            elif m.isfile():
                os.makedirs(os.path.dirname(dest), exist_ok=True)
                src = tf.extractfile(m)
                if src is None:
                    continue
                with src, open(dest, "wb") as out:
                    shutil.copyfileobj(src, out, length=1 << 20)
                os.chmod(dest, 0o755 if os.access(dest, os.X_OK) else 0o644)
    if not os.path.isfile(os.path.join(tmp_dir, "libcef.dll")):
        raise RuntimeError("libcef.dll missing after extraction")
    # Marker read by `cef-dll-sys` when CEF_PATH points at this directory.
    with open(os.path.join(tmp_dir, "archive.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump({"type": "minimal", "name": ARCHIVE_NAME, "sha1": sha1_of(archive)}, f)
    if os.path.isdir(out_dir):
        shutil.rmtree(out_dir)
    os.replace(tmp_dir, out_dir)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--archive", help="use an already downloaded archive")
    args = ap.parse_args()

    os.makedirs(BASE, exist_ok=True)
    archive = ARCHIVE_PATH
    if args.archive:
        archive = os.path.abspath(args.archive)
    elif not os.path.isfile(archive):
        download(archive)

    actual = sha256_of(archive)
    if actual != ARCHIVE_SHA256:
        print(f"SHA-256 mismatch for {archive}: got {actual}", file=sys.stderr)
        return 1

    marker = os.path.join(CEF_DIR, ".codec_build")
    if os.path.isfile(marker) and open(marker, encoding="utf-8").read().strip() == ARCHIVE_SHA256:
        print(f"CEF with codecs already unpacked: {CEF_DIR}", flush=True)
    else:
        print(f"Unpacking {os.path.basename(archive)} to {CEF_DIR}", flush=True)
        extract(archive, CEF_DIR)
        with open(marker, "w", encoding="utf-8", newline="\n") as f:
            f.write(ARCHIVE_SHA256 + "\n")
        print("libcef.dll sha256:", sha256_of(os.path.join(CEF_DIR, "libcef.dll")), flush=True)

    print(BASE)
    return 0


if __name__ == "__main__":
    sys.exit(main())
