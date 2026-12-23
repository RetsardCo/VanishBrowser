"""Generate the release SBOM (CycloneDX 1.5 JSON) and third-party notices.

Reads `cargo metadata --format-version 1 --locked` and the CEF distribution
directory, then writes:
  release/VanishBrowser-0.2.2.sbom.cdx.json
  docs/release/THIRD_PARTY_NOTICES.md

Usage: python scripts/make_sbom.py [--cef-dir <path>]
"""

import argparse
import datetime
import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
APP_NAME = "Vanish Browser"
APP_VERSION = "0.2.2"
CEF_VERSION = "158.0.0"
CEF_DIST = "cef_binary_158.0.7+g8900448+chromium-158.0.8127.108_windows64_minimal"
CHROMIUM_VERSION = "158.0.8127.108"


def cargo_metadata():
    out = subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--locked"],
        cwd=ROOT,
        text=True,
    )
    return json.loads(out)


def find_cef_dir(explicit):
    if explicit and os.path.isfile(os.path.join(explicit, "libcef.dll")):
        return explicit
    build = os.path.join(ROOT, "target")
    for profile in ("release", "debug"):
        base = os.path.join(build, profile, "build")
        if os.path.isdir(base):
            for name in sorted(os.listdir(base)):
                if name.startswith("cef-dll-sys-"):
                    d = os.path.join(base, name, "out", "cef_windows_x86_64")
                    if os.path.isfile(os.path.join(d, "libcef.dll")):
                        return d
    return None


def license_of(pkg):
    lic = pkg.get("license")
    if lic:
        return lic
    lics = pkg.get("license_file")
    return lics or "see package repository"


def build_sbom(packages, cef_dir):
    now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    comps = [
        {
            "type": "application",
            "bom-ref": f"pkg:generic/{APP_NAME.replace(' ', '-').lower()}@{APP_VERSION}",
            "name": APP_NAME,
            "version": APP_VERSION,
            "licenses": [{"license": {"id": "MIT"}}],
        },
        {
            "type": "framework",
            "bom-ref": f"pkg:generic/cef@{CEF_VERSION}",
            "name": "Chromium Embedded Framework (CEF)",
            "version": CEF_VERSION,
            "description": (
                f"Distribution {CEF_DIST} built from the official CEF/Chromium sources with "
                "proprietary_codecs=true and ffmpeg_branding=Chrome (H.264, AAC, HEVC) by "
                "https://github.com/anomalyco/cef-builds; "
                f"Chromium {CHROMIUM_VERSION}"
            ),
            "licenses": [{"license": {"name": "BSD-3-Clause (CEF) and Chromium third-party licenses"}}],
            "externalReferences": [{"type": "website", "url": "https://bitbucket.org/chromiumembedded/cef"}],
        },
        {
            "type": "framework",
            "bom-ref": f"pkg:generic/chromium@{CHROMIUM_VERSION}",
            "name": "Chromium",
            "version": CHROMIUM_VERSION,
            "licenses": [{"license": {"name": "BSD-3-Clause and third-party licenses (see CREDITS.html)"}}],
        },
    ]
    for p in packages:
        if p.get("name") == APP_NAME.replace(" ", "-").lower():
            continue
        key = f"{p['name']}@{p['version']}"
        comp = {
            "type": "library",
            "bom-ref": key,
            "name": p["name"],
            "version": p["version"],
            "licenses": [{"expression": license_of(p)}],
        }
        if p.get("repository"):
            comp["externalReferences"] = [{"type": "vcs", "url": p["repository"]}]
        comps.append(comp)
    return {
        "bomFormat": "CycloneDX",
        "specVersion": "1.5",
        "version": 1,
        "metadata": {
            "timestamp": now,
            "tools": {"components": [{"type": "application", "name": "vanish make_sbom.py", "version": "1"}]},
            "component": comps[0],
        },
        "components": comps[1:],
    }


def write_notices(packages, cef_dir, path):
    lines = []
    lines.append("# Vanish Browser — Third-Party Notices")
    lines.append("")
    lines.append(f"{APP_NAME} {APP_VERSION} includes the components below. Each component stays")
    lines.append("under its own license. This file is a summary, not a replacement for the")
    lines.append("full license texts shipped with the components.")
    lines.append("")
    lines.append("## Browser engine: CEF and Chromium")
    lines.append("")
    lines.append(f"- Chromium Embedded Framework (CEF) {CEF_VERSION}: BSD-3-Clause license.")
    lines.append(f"- Distribution: `{CEF_DIST}`.")
    lines.append(f"- Chromium {CHROMIUM_VERSION} and bundled third-party libraries: see `CREDITS.html`")
    lines.append("  in this folder for the full text of the Chromium and third-party licenses.")
    lines.append("- CEF and Chromium are native components. They are not written in Rust.")
    lines.append("")
    lines.append("## Video and audio codecs")
    lines.append("")
    lines.append("- `libcef.dll` is from a CEF 158.0.7 build made from the official CEF/Chromium")
    lines.append("  sources with `proprietary_codecs=true` and `ffmpeg_branding=\"Chrome\"`")
    lines.append("  (source: https://github.com/anomalyco/cef-builds). It adds the H.264, AAC")
    lines.append("  and HEVC decoders that the official CEF binaries leave out, so MP4 and HLS")
    lines.append("  video play.")
    lines.append("- H.264, AAC and HEVC are covered by patents in many countries. These codecs")
    lines.append("  are included on the same terms as in Google Chrome; distributors of binaries")
    lines.append("  with these codecs may need patent licenses.")
    lines.append("- The archive is pinned by SHA-256 in `scripts/fetch_cef_codecs.py`")
    lines.append("  (`c489f316efc1eab60e2d3c7b5af6b6431d1216581d21dfd0e54ff6e6248e32a7`).")
    lines.append("")
    lines.append("## Ad and tracker filtering")
    lines.append("")
    lines.append("- `adblock` (Brave's adblock-rust engine): Mozilla Public License 2.0 (MPL-2.0).")
    lines.append("  Source: https://github.com/brave/adblock-rust")
    lines.append("- Filter list sources (EasyList, EasyPrivacy, and the uBlock Origin lists")
    lines.append("  configured in the app): the lists keep their own licenses (for example")
    lines.append("  CC BY-SA 3.0 / GPLv3 for EasyList and EasyPrivacy). Vanish downloads the")
    lines.append("  lists at runtime from their official HTTPS sources; it does not bundle them.")
    lines.append("")
    lines.append("## Rust crates")
    lines.append("")
    lines.append("| Crate | Version | License |")
    lines.append("|---|---|---|")
    for p in packages:
        name = p["name"]
        if name in ("vanish-app", "vanish-core", "vanish-platform", "vanish-session",
                    "vanish-filter", "vanish-ui", "vanish-cef"):
            continue
        lines.append(f"| {name} | {p['version']} | {license_of(p)} |")
    lines.append("")
    lines.append("The Rust crates above are used under the license terms listed. Full")
    lines.append("license texts are available from each crate's source and repository.")
    lines.append("")
    lines.append("## Vanish Browser")
    lines.append("")
    lines.append("Vanish Browser application code: MIT License (see `LICENSE.txt`).")
    lines.append("")
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(lines))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cef-dir")
    args = ap.parse_args()
    meta = cargo_metadata()
    packages = sorted(meta["packages"], key=lambda p: (p["name"], p["version"]))
    cef_dir = find_cef_dir(args.cef_dir)
    release_dir = os.path.join(ROOT, "release")
    docs_release = os.path.join(ROOT, "docs", "release")
    os.makedirs(release_dir, exist_ok=True)
    os.makedirs(docs_release, exist_ok=True)
    sbom = build_sbom(packages, cef_dir)
    sbom_path = os.path.join(release_dir, f"{APP_NAME.replace(' ', '')}-{APP_VERSION}.sbom.cdx.json")
    with open(sbom_path, "w", encoding="utf-8", newline="\n") as f:
        json.dump(sbom, f, indent=2)
        f.write("\n")
    notices_path = os.path.join(docs_release, "THIRD_PARTY_NOTICES.md")
    write_notices(packages, cef_dir, notices_path)
    print(f"SBOM: {sbom_path} ({len(sbom['components']) + 1} components)")
    print(f"Notices: {notices_path}")


if __name__ == "__main__":
    sys.exit(main())
