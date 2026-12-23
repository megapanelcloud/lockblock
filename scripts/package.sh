#!/usr/bin/env bash
# Builds the plugin for this platform and packs dist/lockblock-<version>.soul with its checksum.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' plugin.toml)
crate=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
if [[ $version != "$crate" ]]; then
    echo "plugin.toml has version $version, Cargo.toml $crate" >&2
    exit 1
fi

target=$(rustc -vV | sed -n 's/^host: //p')
case $target in
    *windows*) library=lockblock.dll ;;
    *darwin*) library=liblockblock.dylib ;;
    *) library=liblockblock.so ;;
esac

# The paths of this machine do not belong into a package. These flags get a target folder of
# their own, so that they do not rebuild everything in target/release.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$PWD=lockblock --remap-path-prefix=$HOME=home"
cargo build --locked --release --target-dir target/package

out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
mkdir -p "$out/native/$target" "$out/docs" dist
cp "target/package/release/$library" "$out/native/$target/"
cp plugin.toml README.md CHANGELOG.md LICENSE NOTICE THIRD_PARTY_LICENSES "$out/"
cp -r lang LICENSES "$out/"
cp docs/*.md "$out/docs/"
cp -r docs/images "$out/docs/"
cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "$out/RUST_STANDARD_LIBRARY.html"

file=lockblock-$version.soul
rm -f "dist/$file"
(cd "$out" && zip -X -q -r -9 "$OLDPWD/dist/$file" .)
(cd dist && sha256sum "$file" >SHA256SUMS)
unzip -l "dist/$file"
