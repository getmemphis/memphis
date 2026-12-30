#!/usr/bin/env bash
# Usage: tools/package.sh <outdir>
# Builds memphis and writes the unsigned release files to <outdir>.
#
# Test builds only: MEMPHIS_VERSION, MEMPHIS_BASE_URL, MEMPHIS_PUBKEY and
# MEMPHIS_TEST_CRASH=1.
set -euo pipefail

# Oldest memphis.exe this release works with, see STUB_VERSION in the stub.
min_stub=2
target=x86_64-pc-windows-gnu

out=$(realpath -m "${1:?usage: tools/package.sh <outdir>}")
cd "$(dirname "$0")/.."
version=${MEMPHIS_VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)}
features=()
[[ -z ${MEMPHIS_TEST_CRASH:-} ]] || features=(--features memphis-wm/test-crash)

[[ ! -e $out ]] || { echo "$out already exists" >&2; exit 1; }
cargo build --quiet --locked --release --workspace --exclude memphis-setup --target "$target" "${features[@]}"

app=$out/app
mkdir -p "$app/versions/$version"
cp "target/$target/release/memphis.exe" "$app/"
cp "target/$target/release/"memphis-{wm,launcher,bar,quick,settings,wallpaper,update}.exe "$app/versions/$version/"
printf '%s' "$version" >"$app/current"

cp "$app/memphis.exe" "$app/versions/$version/"*.exe "$out/"
# Setup has all of them inside.
mkdir "$out/files"
cp "$out/"*.exe "$out/files/"
# Package both cursor themes; setup writes the theme that matches Windows.
for theme in light dark; do
	for cursor in "$PWD"/assets/cursors/"$theme"/*.{cur,ani}; do
		[[ -e $cursor ]] || continue
		name=$(basename "$cursor")
		cp "$cursor" "$out/files/cursor-$theme-$name"
	done
done
MEMPHIS_FILES=$out/files MEMPHIS_VERSION=$version \
	cargo build --quiet --locked --release -p memphis-setup --target "$target"
rm -r "$out/files"
cp "target/$target/release/memphis-setup.exe" "$out/"
{
	echo "memphis-manifest 1"
	echo "version $version"
	echo "min-stub $min_stub"
	for name in memphis-wm.exe memphis-launcher.exe memphis-bar.exe memphis-quick.exe memphis-settings.exe memphis-wallpaper.exe memphis-update.exe; do
		hash=$(sha256sum <"$out/$name")
		echo "file ${hash%% *} $(stat -c %s "$out/$name") $name"
	done
} >"$out/manifest"
(cd "$app" && zip -qr "$out/memphis-$version.zip" memphis.exe current versions)
rm -r "$app"
ls "$out"
