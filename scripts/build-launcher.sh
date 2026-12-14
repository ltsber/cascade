#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
cd "$REPO_ROOT"

# Version from the cascade-launcher package manifest
# (crates/cascade-launcher/Cargo.toml, [package] version field).
VERSION="$(grep -E '^version[[:space:]]*=' crates/cascade-launcher/Cargo.toml | head -n 1 | sed -E 's/.*"([^"]+)".*/\1/')"
if [[ -z "${VERSION}" ]]; then
    echo "ERROR: could not read cascade-launcher version from crates/cascade-launcher/Cargo.toml" >&2
    exit 1
fi

cargo build --release --locked -p cascade-launcher

PKG="cascade-launcher-${VERSION}-linux-x86_64"
ARCHIVE="dist/${PKG}.tar.gz"

for f in \
    target/release/cascade-launcher \
    packaging/cascade-launcher.desktop \
    icons/cascade-launcher.svg \
    LICENSE \
    README.md
do
    if [[ ! -f "${f}" ]]; then
        echo "ERROR: required file missing: ${f}" >&2
        exit 1
    fi
done

mkdir -p dist

STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "${STAGE_DIR}"' EXIT
mkdir -p "${STAGE_DIR}/${PKG}"

install -m 0755 target/release/cascade-launcher "${STAGE_DIR}/${PKG}/cascade-launcher"

# Belt-and-braces for the tarball: [profile.release] strip = true in the
# workspace Cargo.toml already strips symbols, so this is a no-op in
# practice, but it keeps the packaged binary minimal even if the
# profile is ever relaxed. Strips only the staged copy (after the
# build, before tar), leaving the cargo artifact untouched.
if command -v strip >/dev/null 2>&1; then
    strip "${STAGE_DIR}/${PKG}/cascade-launcher"
fi
install -m 0644 packaging/cascade-launcher.desktop "${STAGE_DIR}/${PKG}/cascade-launcher.desktop"
install -m 0644 icons/cascade-launcher.svg "${STAGE_DIR}/${PKG}/cascade-launcher.svg"
install -m 0644 LICENSE "${STAGE_DIR}/${PKG}/LICENSE"
install -m 0644 README.md "${STAGE_DIR}/${PKG}/README.md"

tar --sort=name --owner=0 --group=0 --numeric-owner --mtime="@${SOURCE_DATE_EPOCH:-0}" -czf "${ARCHIVE}" -C "${STAGE_DIR}" "${PKG}"

(cd dist && sha256sum "${PKG}.tar.gz" > SHA256SUMS)

echo "Tarball: ${REPO_ROOT}/${ARCHIVE}"
echo "Checksums: ${REPO_ROOT}/dist/SHA256SUMS"
