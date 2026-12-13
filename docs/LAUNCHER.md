# Cascade Launcher

## What Cascade Launcher is

Cascade Launcher is Cascade's graphical setup tool. It prepares the local
game files Cascade needs from **your own** Minecraft Java Edition 1.8.9
installation, and it delivers Cascade patch bundles to that prepared copy.

For the 1.8.9 legacy asset index, the game files live in two stores: most
assets (textures, models, blockstates) are entries in the client JAR, while
sounds and other languages are objects referenced by the asset index. The
launcher merges both stores into one local folder the Cascade game code can
read.

The launcher ships no Minecraft files, makes no Mojang downloads, and never
executes Java or Mojang code. Preparing assets is a pure file copy/merge
with hash verification. See "Privacy / local files" below.

## Download

The maintainer publishes launcher builds on this repository's Releases page.
This repository is currently **private**, so only people with repository
access can download from Releases until the owner makes the repository
public.

Until then — or if you prefer to build it yourself — build from source:

```bash
cargo build -p cascade-launcher
cargo run -p cascade-launcher
```

See "Build from source" below for the built binary's location.

## First run

Work through these steps on first run (and whenever you change
installations):

### 1. Auto-find

The launcher looks for an existing 1.8.9 installation on its own. It checks,
in order:

1. a Flatpak installation (per-user Flatpak data directory),
2. a native installation (per-user local share directory),
3. the install root named by the `MC189_GAME_DIR` environment variable,
4. a vanilla `.minecraft` directory in your home folder.

A candidate counts as an installation only if it contains both a 1.8.9
client JAR and `assets/indexes/1.8.json`. If several are found, you can pick
which one to prepare from.

### 2. Manual find

If auto-find shows nothing (or the wrong installation), paste a path
manually in the **Prepare** / **Settings** screens. You can give either:

- the **client JAR path**, or
- the **install folder path** (the installation root).

A manual JAR takes precedence over a manual install folder, and both take
precedence over auto-detection. When you give a JAR, the launcher walks up
from the JAR's folder to the installation root that contains
`assets/indexes/1.8.json`.

Where the client JAR lives, relative to the installation root:

- `libraries/com/mojang/minecraft/1.8.9/minecraft-1.8.9-client.jar`
- `versions/1.8.9/1.8.9.jar`

Tip for getting an exact path: in your file manager, right-click the JAR (or
the install folder), choose the copy-path / copy-location option, and paste
the result into the field. Paste the path; don't retype it.

### 3. Prepare assets

Preparing merges the two stores described above into the destination shown
in the Prepare screen (default: `local-assets/vanilla-1.8.9/` inside the
checkout). While it runs:

- every asset-index object is verified against its SHA-1 hash in
  `1.8.json`, and missing objects and hash mismatches are counted;
- a progress bar and status line show the current phase — use **Cancel** to
  stop a run;
- **Dry-run** reports what would be copied (counts and hashes) and writes
  nothing — use it to preview a new installation before committing to a run.

A completed run writes the merged `assets/minecraft/...` tree, a copy of
`1.8.json`, and a `MANIFEST.txt` recording the source JAR and index paths
and hashes, the file/byte counts, and any missing objects or mismatches.

### 4. Verify

Check the prepare report before using the prepared copy:

- missing objects: 0
- SHA-1 mismatches: 0
- the destination's `MANIFEST.txt` matches the run you just did

If you ran a dry-run, run Prepare for real now. If the counts above are not
clean, see "Troubleshooting".

## Patches

A patch bundle is a folder containing:

```text
<patch-bundle>/
|-- patch.json
`-- files/
    `-- ...payload files, addressed by destination-relative path...
```

`patch.json` is the manifest: it carries a `version` string and a `files`
list, where each entry gives a destination-relative `path`, the expected
`sha256`, and the `size` of one payload file under `files/`.

Applying a bundle through the launcher's **Patches** screen works in three
steps:

1. **Check** — the launcher loads `patch.json` and verifies the bundle's
   files against the manifest.
2. **Plan** — it compares the bundle with the prepared copy and summarises
   what would change: files that are missing or different (to write) versus
   files already byte-identical (up to date).
3. **Apply** — each file to write is verified by SHA-256 before it lands,
   and every file it replaces is first backed up under
   `.patch-backup/<version>/` inside the destination, so you can restore the
   previous contents by hand from there.

Patch safety: payload paths are treated as destination-relative and must stay
inside the destination folder. A bundle cannot write anywhere outside the
prepared copy.

## Privacy / local files

- The prepared asset copy lives under `local-assets/`, which is
  git-ignored. Never commit it and never redistribute it — it contains
  files from your own game copy. `tools/check_public_tree.py` rejects game
  artifacts in the tree and in git history.
- You need your own legally obtained copy of Minecraft Java Edition 1.8.9.
  The launcher cannot supply one: it makes no Mojang downloads and ships no
  Mojang code, textures, sounds, or worlds.
- Preparing assets never executes Java or Mojang code — it is a zip/index
  file merge plus hash verification only.
- Launcher settings (the paths you chose manually, the destination, the
  last prepared timestamp) are stored locally in its own settings file
  (`settings.json` under your user config directory), not in the repository.

## Build from source

```bash
cargo build -p cascade-launcher          # debug build
cargo run -p cascade-launcher            # build and run
cargo build --release -p cascade-launcher  # optimized build
```

The binary is produced in the workspace `target/` directory
(`target/debug/cascade-launcher`, or `target/release/cascade-launcher` for
the release build).

Developers can still prepare assets headlessly with the CLI fallback, which
performs the same merge and verification:

```bash
python3 tools/extract_assets.py            # prepare
python3 tools/extract_assets.py --dry-run  # preview only, writes nothing
```

## Troubleshooting

### "No installation found"

Auto-detection found no folder containing both a 1.8.9 client JAR and
`assets/indexes/1.8.json`, and no manual path was accepted. Check that:

- 1.8.9 is actually installed (see the two JAR locations in step 2 above);
- a manual JAR path points at the real client JAR, not a server JAR or a
  shortcut — copy the path from your file manager instead of retyping it;
- a manual install-folder path points at the installation root that directly
  contains `assets/`, `libraries/` (or `versions/`).

If your installation lives somewhere non-standard, set `MC189_GAME_DIR` to
its root before launching, or use the manual fields.

### Hash mismatch

An object in your installation's asset object store does not match the
SHA-1 recorded in `1.8.json` — typically a truncated or corrupted download.
The prepare report names the mismatched files. Re-download the affected
game files (launch the original 1.8.9 game once through your existing
installation so it completes/repairs its own downloads), then prepare
again. A dry-run first is a cheap way to confirm the store is clean before a
full run.

### Incomplete asset store (missing objects)

The asset index references objects that are not in your installation's
object store yet — the original game's download never finished. Launch the
original game once, on the 1.8.9 version, through the launcher/installation
you already use, so it completes its asset downloads. Then return to
Cascade Launcher and prepare again; the missing count should reach zero.

In all three cases the fix is on the source side: Cascade Launcher only
copies and verifies what your own installation already has.
