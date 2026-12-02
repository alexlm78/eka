#!/usr/bin/env bash
# Fills the AUR package template with a version published on crates.io.
# The checksum is that of the .crate file, downloaded from crates.io, so run
# it after the release workflow has published the crate.
#
# usage: scripts/update-pkgbuild.sh VERSION [OUTPUT]
set -euo pipefail

version=${1:?version, for example 0.5.33}
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
output=${2:-"$root/packaging/aur/PKGBUILD"}

crate=$(mktemp)
trap 'rm -f "$crate"' EXIT
curl -fsSL -o "$crate" "https://static.crates.io/crates/eka-ls/eka-ls-${version}.crate"
if command -v sha256sum >/dev/null 2>&1; then
  sha=$(sha256sum "$crate" | awk '{ print $1 }')
else
  sha=$(shasum -a 256 "$crate" | awk '{ print $1 }')
fi

template=$(cat "$root/packaging/aur/PKGBUILD.in")
template=${template//@VERSION@/$version}
template=${template//@SHA256@/$sha}
printf '%s\n' "$template" >"$output"
echo "$output: eka-ls v${version} ($sha)"
