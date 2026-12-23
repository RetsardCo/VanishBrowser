#!/usr/bin/env bash
# Build the release packages for Vanish Browser.
# Output:
#   release/VanishBrowser-0.2.2-win64/                  installer package (one-click Install cmd + install.ps1)
#   release/VanishBrowser-0.2.2-win64.zip               zip of the installer package
#   release/VanishBrowser-0.2.2-portable-win64/         portable folder for a USB flash drive (data stays in VanishData/)
#   release/VanishBrowser-0.2.2-portable-win64.zip      zip of the portable folder
#   release/VanishBrowser-0.2.2-portable.exe            single-file portable browser (one clickable exe)
#   release/VanishBrowser-0.2.2.sbom.cdx.json           CycloneDX SBOM
#   docs/release/THIRD_PARTY_NOTICES.md                 notices (also copied into the folder)
set -e
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
VERSION="0.2.2"
PKG="release/VanishBrowser-${VERSION}-win64"
PORT="release/VanishBrowser-${VERSION}-portable-win64"

# CEF runtime with the H.264/AAC/HEVC codecs (the official CEF binaries lack
# them and cannot play MP4/HLS video). Cached under target/cef-codecs.
CEF_BASE="$(python scripts/fetch_cef_codecs.py | tail -n 1)"
export CEF_PATH="$CEF_BASE"
cargo build --release -p vanish-app --lib
python scripts/make_sbom.py
bash scripts/make_bundle.sh release "$PKG"
cp scripts/install.ps1 "$PKG/install.ps1"
cp docs/release/INSTALL_NOTES.txt "$PKG/INSTALL_NOTES.txt"
mkdir -p "$PKG/docs"
cp LICENSE "$PKG/docs/LICENSE.txt" 2>/dev/null || true

# One-click installer launcher (double-click: installs for the current user
# and creates a Start Menu shortcut).
printf '@echo off\r\npowershell.exe -NoProfile -ExecutionPolicy Bypass -File "%%~dp0install.ps1"\r\npause\r\n' \
  > "$PKG/Install Vanish Browser.cmd"

# Portable package: no install. The marker file makes Vanish keep settings,
# filter lists and logs in VanishData next to the exe (works from a USB drive).
rm -rf "$PORT"
cp -r "$PKG" "$PORT"
rm -f "$PORT/install.ps1" "$PORT/INSTALL_NOTES.txt" "$PORT/Install Vanish Browser.cmd"
rm -rf "$PORT/docs"
mkdir -p "$PORT/VanishData"
: > "$PORT/VanishBrowser.portable"
printf 'portable\r\n' > "$PORT/portable.flag"
printf 'Vanish Browser %s - Portable\r\n=================================\r\n\r\n1. Copy this whole folder to a USB flash drive or any folder.\r\n2. Double-click VanishBrowser.exe to open the browser.\r\n\r\nSettings, filter lists and logs stay in the VanishData folder next to\r\nVanishBrowser.exe, so nothing is left on the computer you use.\r\nTemporary session data is deleted when each session closes.\r\n' \
  "$VERSION" > "$PORT/PORTABLE_README.txt"

python - "$PKG" "release/VanishBrowser-${VERSION}-win64.zip" "$PORT" "release/VanishBrowser-${VERSION}-portable-win64.zip" <<'PY'
import os, sys, zipfile
for folder, out in ((sys.argv[1], sys.argv[2]), (sys.argv[3], sys.argv[4])):
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for base, dirs, files in os.walk(folder):
            for name in files:
                full = os.path.join(base, name)
                z.write(full, os.path.relpath(full, os.path.dirname(folder)))
            if not dirs and not files:
                # Keep empty folders (for example VanishData) in the zip.
                rel = os.path.relpath(base, os.path.dirname(folder))
                z.writestr(rel + "/", "")
    print("zip:", out, os.path.getsize(out), "bytes")
PY
# Single-file portable browser: one .exe that carries the portable package and
# unpacks it once into %LOCALAPPDATA%\VanishBrowser\OneFile on first start.
cargo build --release -p vanish-onefile
ONEFILE="release/VanishBrowser-${VERSION}-portable.exe"
python scripts/make_onefile.py "target/release/vanish-onefile.exe" "$PORT" "$ONEFILE"
echo "Release package ready: $PKG"
echo "Portable package ready: $PORT"
echo "Single-file portable ready: $ONEFILE"
