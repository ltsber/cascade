#!/usr/bin/env python3
"""Prepare Cascade's local 1.8.9 assets from YOUR OWN Minecraft installation.

Model (same legal pattern as external-project): this repository ships no Mojang
files. This script reads the client JAR + asset index/objects from an
installation you already own (e.g. ElyPrismLauncher/PineconeMC Flatpak or
native) and merges the two disjoint stores into a git-ignored local folder:

    local-assets/vanilla-1.8.9/assets/minecraft/...   (textures, models,
        blockstates, lang, sounds, shaders, font, texts, icons)
    local-assets/vanilla-1.8.9/1.8.json               (asset index copy)
    local-assets/vanilla-1.8.9/MANIFEST.txt           (source hashes/counts)

Never commit local-assets/. Never redistribute the extracted files.
No Java is executed; this is a pure file copy/merge (zip + index objects).
"""
import argparse
import collections
import hashlib
import json
import pathlib
import shutil
import subprocess
import sys
import zipfile

HOME = pathlib.Path.home()
CANDIDATES = [
    HOME / ".var/app/io.github.elyprismlauncher.ElyPrismLauncher/data/ElyPrismLauncher",
    HOME / ".local/share/ElyPrismLauncher",
]


def sha256_file(p: pathlib.Path) -> str:
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def find_install(explicit: str | None):
    roots = [pathlib.Path(explicit).expanduser()] if explicit else CANDIDATES
    for root in roots:
        jar = root / "libraries/com/mojang/minecraft/1.8.9/minecraft-1.8.9-client.jar"
        idx = root / "assets/indexes/1.8.json"
        if jar.exists() and idx.exists():
            return root, jar, idx
    return None


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--source", help="Launcher install root (auto: Flatpak Pinecone, then native ElyPrism)")
    ap.add_argument("--jar", help="Override client JAR path")
    ap.add_argument("--assets-dir", help="Override assets dir (contains indexes/ and objects/)")
    ap.add_argument("--dest", default=str(pathlib.Path(__file__).resolve().parent.parent / "local-assets/vanilla-1.8.9"),
                    help="Output folder (must be git-ignored; default: repo local-assets/vanilla-1.8.9)")
    ap.add_argument("--dry-run", action="store_true", help="Report what would be copied; write nothing")
    args = ap.parse_args()

    found = find_install(args.source)
    if not found:
        print("error: no 1.8.9 installation found (looked in --source / Flatpak / native ElyPrism roots)", file=sys.stderr)
        return 2
    root, jar, index_path = found
    if args.jar:
        jar = pathlib.Path(args.jar).expanduser()
    assets_dir = pathlib.Path(args.assets_dir).expanduser() if args.assets_dir else root / "assets"
    objects_dir = assets_dir / "objects"
    dest = pathlib.Path(args.dest).expanduser()

    # Safety: refuse to write extracted Mojang assets into a tracked location.
    if dest.resolve().is_relative_to(pathlib.Path.cwd().resolve()):
        chk = subprocess.run(["git", "check-ignore", "-q", str(dest)], capture_output=True)
        if chk.returncode != 0:
            print(f"error: dest {dest} is inside the repo but NOT git-ignored; refusing. "
                  "Use local-assets/ (see .gitignore).", file=sys.stderr)
            return 2

    jar_sha = sha256_file(jar)
    index = json.loads(index_path.read_text())
    logical_objects = index.get("objects", {})
    print(f"source install : {root}")
    print(f"client jar     : {jar} (sha256 {jar_sha})")
    print(f"asset index    : {index_path} ({len(logical_objects)} logical objects)")
    print(f"destination    : {dest}")

    counts: collections.Counter = collections.Counter()
    total = 0
    missing: list[str] = []
    hash_mismatch: list[str] = []

    with zipfile.ZipFile(jar) as z:
        jar_assets = [i for i in z.infolist() if not i.is_dir() and i.filename.startswith("assets/")]
        print(f"jar assets     : {len(jar_assets)} entries under assets/")
        for info in jar_assets:
            data = z.read(info.filename)
            counts["jar:" + info.filename.split("/")[2]] += 1
            total += len(data)
            if not args.dry_run:
                out = dest / info.filename
                out.parent.mkdir(parents=True, exist_ok=True)
                out.write_bytes(data)

    for logical, meta in sorted(logical_objects.items()):
        h = meta["hash"]
        src = objects_dir / h[:2] / h
        if not src.exists():
            missing.append(logical)
            continue
        raw = src.read_bytes()
        if hashlib.sha1(raw).hexdigest() != h:
            hash_mismatch.append(logical)
        parts = logical.split("/")
        counts["index:" + (parts[1] if len(parts) > 1 else parts[0])] += 1
        total += len(raw)
        if not args.dry_run:
            out = dest / "assets" / logical
            out.parent.mkdir(parents=True, exist_ok=True)
            out.write_bytes(raw)

    print(f"missing objects: {len(missing)}; sha1 mismatches: {len(hash_mismatch)}")
    print(f"total bytes    : {total}")
    print("counts:", dict(sorted(counts.items())))

    if not args.dry_run:
        dest.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(index_path, dest / "1.8.json")
        lines = [
            "Cascade local asset copy (from the user's own installation; local-only, do not redistribute)",
            f"source_jar={jar}",
            f"source_jar_sha256={jar_sha}",
            f"source_index={index_path}",
            f"index_logical_objects={len(logical_objects)}",
            f"missing_objects={len(missing)}",
            f"sha1_mismatches={len(hash_mismatch)}",
            f"total_extracted_bytes={total}",
            "counts:",
            *[f"  {k}={v}" for k, v in sorted(counts.items())],
        ]
        (dest / "MANIFEST.txt").write_text("\n".join(lines) + "\n")
        print(f"wrote {dest / 'MANIFEST.txt'}")
    else:
        print("dry-run: nothing written")

    return 1 if (missing or hash_mismatch) else 0


if __name__ == "__main__":
    raise SystemExit(main())
