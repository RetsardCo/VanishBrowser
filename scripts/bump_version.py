"""Show, bump or check the Vanish Browser product version.

The version lives in several files (Cargo workspace, Windows VERSIONINFO, build
and installer scripts, release file names). This script keeps them in sync.

Usage:
  python scripts/bump_version.py --show          print the current version
  python scripts/bump_version.py --check         exit 1 if any file is out of sync
  python scripts/bump_version.py 0.2.1           set the version everywhere

Version rule (see docs/BUILD_AND_RELEASE.md): use 0.x.y.
  - bump y (patch) for bug fixes, docs, build or test changes
  - bump x (minor) for new features or changed user-visible behavior
Every change to the product gets a new version. Never reuse an old version for
a new build. Cargo updates Cargo.lock at the next build.

Exit codes: 0 ok, 1 check failed or bad input.
"""

import argparse
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# Files that carry the product version. "OLD" is replaced by the version token
# in each file; scripts/embed_exe_resources.py also has a numeric tuple.
FILES = [
    "Cargo.toml",
    "crates/vanish-app/build.rs",
    "scripts/embed_exe_resources.py",
    "scripts/install.ps1",
    "scripts/vanish.iss",
    "scripts/make_bundle.sh",
    "scripts/make_release.sh",
    "scripts/make_sbom.py",
    "docs/release/INSTALL_NOTES.txt",
    "README.md",
]

VER_RE = re.compile(r"^0\.\d+\.\d+$")
CARGO_RE = re.compile(r'^version = "([^"]+)"', re.MULTILINE)
TUPLE_RE = re.compile(r"VERSION = \((\d+), (\d+), (\d+), (\d+)\)")


def read(name):
    with open(os.path.join(ROOT, name), encoding="utf-8", newline="") as f:
        return f.read()


def write(name, text):
    with open(os.path.join(ROOT, name), "w", encoding="utf-8", newline="") as f:
        f.write(text)


def current_version():
    m = CARGO_RE.search(read("Cargo.toml"))
    if not m:
        raise SystemExit("cannot read the version from Cargo.toml")
    return m.group(1)


def apply_version(text, old, new):
    """Replace the old version tokens and the resource tuple with the new ones."""
    out = text.replace(old, new)
    major, minor, patch = (int(p) for p in new.split("."))
    out = TUPLE_RE.sub(f"VERSION = ({major}, {minor}, {patch}, 0)", out)
    return out


def has_version(name, text, version):
    """True when the file holds `version` (dotted string, or the resource tuple)."""
    if name == "scripts/embed_exe_resources.py":
        major, minor, patch = (int(p) for p in version.split("."))
        return f"VERSION = ({major}, {minor}, {patch}, 0)" in text
    return version in text


def missing(old, new):
    """Return (file, problem) pairs for files that do not hold the new version."""
    problems = []
    for name in FILES:
        text = read(name)
        if not has_version(name, text, new):
            problems.append((name, f"does not hold version {new}"))
        elif old and old != new and old in text:
            problems.append((name, f"still contains {old}"))
    lock = read("Cargo.lock")
    for m in re.finditer(r'name = "(vanish-[a-z]+)"\nversion = "([^"]+)"', lock):
        if m.group(2) != new:
            problems.append(("Cargo.lock", f"{m.group(1)} is {m.group(2)}, not {new} (run a cargo build)"))
    return problems


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("version", nargs="?", help="new version, 0.x.y")
    ap.add_argument("--show", action="store_true")
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args()

    old = current_version()
    if args.show or (not args.version and not args.check):
        print(old)
        return 0 if args.show else 2

    if args.check:
        problems = missing(None, old)
        for name, why in problems:
            print(f"out of sync: {name}: {why}")
        print(f"version {old}: {'OK' if not problems else 'OUT OF SYNC'}")
        return 0 if not problems else 1

    new = args.version.strip()
    if not VER_RE.match(new):
        print(f"bad version '{new}': use 0.x.y (for example 0.2.1)", file=sys.stderr)
        return 1
    if new == old:
        print(f"version is already {new}", file=sys.stderr)
        return 1

    changed = []
    for name in FILES:
        text = read(name)
        updated = apply_version(text, old, new)
        if updated != text:
            write(name, updated)
            changed.append(name)
    print(f"version {old} -> {new}")
    for name in changed:
        print(f"  updated {name}")
    # Cargo.lock is updated by the next cargo build (make_release.sh does it);
    # list the remaining work so nothing is forgotten.
    for name, why in missing(old, new):
        if not (name == "Cargo.lock" and "run a cargo build" in why):
            print(f"  WARNING: {name}: {why}", file=sys.stderr)
    print("next: bash scripts/make_release.sh   (rebuilds the release with the new version)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
