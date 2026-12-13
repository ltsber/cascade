#!/usr/bin/env python3
"""Reject Mojang game artifacts in the git tree (inspired by external-project's guard).

Cascade ships no Minecraft files: extracted assets live only in the
git-ignored local-assets/. This check fails if any tracked path looks like
game data, even if force-added. Run locally and in CI.

    python3 tools/check_public_tree.py [--history]
"""
import subprocess
import sys

BAD_SUFFIXES = {".jar", ".class", ".mca", ".mcr"}
BAD_PREFIXES = ("local-assets/", "assets/minecraft/", ".local/")


def bad(path: str) -> bool:
    low = path.lower()
    if path.startswith(BAD_PREFIXES):
        return True
    if any(low.endswith(s) for s in BAD_SUFFIXES):
        return True
    return low.rsplit("/", 1)[-1].startswith("level.dat")


def git(*args: str) -> list[str]:
    out = subprocess.run(["git", *args], capture_output=True, text=True, check=True)
    return [l for l in out.stdout.splitlines() if l]


def main() -> int:
    paths = set(git("ls-files"))
    if "--history" in sys.argv:
        paths.update(git("log", "--all", "--name-only", "--pretty=format:"))
    violations = sorted(p for p in paths if bad(p))
    if violations:
        print("ERROR: game artifacts must never be committed:")
        for v in violations:
            print(f"  {v}")
        return 1
    print("OK: no game artifacts in tree" + (" or history" if "--history" in sys.argv else ""))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
