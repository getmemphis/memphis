#!/usr/bin/env bash
# Builds, signs and publishes the version in Cargo.toml as a GitHub release.
# Needs the signing key and its password, so it only runs by hand.
set -euo pipefail
cd "$(dirname "$0")/.."
export GH_PAGER=cat

key=${HOME}/.minisign/memphis.key
pub=keys/memphis.pub
die() { echo "not releasing: $1" >&2; exit 1; }

overrides=$(compgen -e | grep '^MEMPHIS_' || true)
[[ -z $overrides ]] || die "test settings are set: ${overrides//$'\n'/ }"
[[ -z $(git status --porcelain) ]] || die "there are uncommitted changes"
[[ -f $pub ]] || die "$pub is missing"
[[ -f $key ]] || die "$key is missing"
git fetch --quiet --tags origin
[[ $(git rev-parse HEAD) == $(git rev-parse origin/main) ]] || die "HEAD isn't origin/main"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
tag=v$version
[[ -z $(git tag --list "$tag") ]] || die "$tag already exists"
! gh release view "$tag" >/dev/null 2>&1 || die "release $tag already exists"

cargo test --quiet --locked
tools/e2e.sh

out=dist/$tag
rm -rf "$out"
tools/package.sh "$out"
minisign -S -s "$key" -x "$out/manifest.minisig" -m "$out/manifest" -t "memphis $version"
minisign -V -H -p "$pub" -x "$out/manifest.minisig" -m "$out/manifest"

# Stays a draft until everything is uploaded, so nobody sees half a release.
gh release create "$tag" --draft --target "$(git rev-parse HEAD)" --title "memphis $version" --notes "" "$out"/*
gh release view "$tag" --json assets --jq '.assets[] | "\(.size)\t\(.name)"'
read -rp "type $version to publish: " answer
[[ $answer == "$version" ]] || die "left $tag as a draft"
gh release edit "$tag" --draft=false --latest
