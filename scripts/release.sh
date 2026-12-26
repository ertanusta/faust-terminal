#!/bin/sh
# Publishes a release: tags the version in Cargo.toml and uploads the installer to GitHub.
# First raise the version in Cargo.toml and commit, then: ./scripts/release.sh "Release notes"
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
tag="v$version"
notes=${1:?"Write the release notes: ./scripts/release.sh \"What changed\""}
[ -z "$(git status --porcelain)" ] || { echo "Commit your changes first."; exit 1; }
! git rev-parse -q --verify "refs/tags/$tag" >/dev/null || { echo "$tag already exists; raise the version in Cargo.toml."; exit 1; }
cargo test --quiet
./scripts/bundle.sh
git tag -a "$tag" -m "Faust $version"
git push origin HEAD "$tag"
gh release create "$tag" "dist/Faust-$version.dmg" --title "Faust $version" --notes "$notes"
