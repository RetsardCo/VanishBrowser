#!/usr/bin/env bash
# Assemble a runnable Vanish Browser folder from the CEF distribution and the
# built vanish-app DLL. Usage: scripts/make_bundle.sh <debug|release> <output-dir>
set -e
PROFILE="${1:-release}"
OUT="${2:-release/VanishBrowser-0.2.2-win64}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

CEF_DIR=""
# CEF with the H.264/AAC/HEVC codecs (scripts/fetch_cef_codecs.py) comes first.
if [ -n "${CEF_PATH:-}" ] && [ -f "$CEF_PATH/158.0.7/cef_windows_x86_64/libcef.dll" ]; then
  CEF_DIR="$CEF_PATH/158.0.7/cef_windows_x86_64"
fi
if [ -z "$CEF_DIR" ]; then
for d in target/$PROFILE/build/cef-dll-sys-*/out/cef_windows_x86_64; do
  if [ -f "$d/libcef.dll" ]; then CEF_DIR="$d"; break; fi
done
fi
if [ -z "$CEF_DIR" ]; then
  for d in ~/.cargo/registry/src/index.crates.io-*/cef-dll-sys-*/out/cef_windows_x86_64; do
    if [ -f "$d/libcef.dll" ]; then CEF_DIR="$d"; break; fi
  done
fi
if [ -z "$CEF_DIR" ]; then echo "CEF distribution not found"; exit 1; fi
echo "CEF runtime: $CEF_DIR"

DLL="target/$PROFILE/vanish_app.dll"
[ -f "$DLL" ] || DLL="target/$PROFILE/vanish-app.dll"
if [ ! -f "$DLL" ]; then echo "Missing $DLL (run cargo build --$PROFILE -p vanish-app --lib)"; exit 1; fi

rm -rf "$OUT"
mkdir -p "$OUT/locales"
# Copy runtime files (everything except executables, static libs, headers and build files).
for f in "$CEF_DIR"/*; do
  [ -f "$f" ] || continue
  base="$(basename "$f")"
  case "$base" in
    *.exe|*.lib|*.pdb|*.bazel|CMakeLists.txt|WORKSPACE|README.txt|archive.json) continue ;;
  esac
  cp "$f" "$OUT/$base"
done
cp "$CEF_DIR"/locales/*.pak "$OUT/locales/" 2>/dev/null || true

cp "$DLL" "$OUT/VanishBrowser.dll"
# Bootstrap executable from CEF, with our icon and VERSIONINFO embedded.
python scripts/embed_exe_resources.py "$CEF_DIR/bootstrap.exe" "$OUT/VanishBrowser.exe" crates/vanish-app/assets/vanish.ico
# Framework manifest next to the exe.
MANIFEST="$(ls -d ~/.cargo/registry/src/index.crates.io-*/cef-158.0.0*/src/build_util/win/cef-app.exe.manifest 2>/dev/null | head -1)"
if [ -n "$MANIFEST" ]; then cp "$MANIFEST" "$OUT/VanishBrowser.exe.manifest"; fi

# Notices and license files (when generated).
[ -f LICENSE ] && cp LICENSE "$OUT/LICENSE.txt"
[ -f docs/release/THIRD_PARTY_NOTICES.md ] && cp docs/release/THIRD_PARTY_NOTICES.md "$OUT/THIRD_PARTY_NOTICES.md"
echo "Bundle ready: $OUT/VanishBrowser.exe"
ls "$OUT" | head -20
