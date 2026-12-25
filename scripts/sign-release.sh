#!/usr/bin/env bash
# Makes a draft release's update.txt, which the launcher's "Update and restart" needs (docs/development.md,
# "Packaging"): sign-release.sh TAG
#
# Downloads the release's Windows zip and writes its name, size and SHA-256 to dist/update.txt under our signature (the
# pack list's key; $RERBR_KEY, default ~/.config/rerbr/catalogue-key.pem). Nothing leaves this computer: the command
# that adds the file to the release is printed.
set -euo pipefail

tag=${1:?usage: sign-release.sh TAG}
key=${RERBR_KEY:-$HOME/.config/rerbr/catalogue-key.pem}
# The key the launcher knows (KEYS in crates/rbr-launcher/src/official/catalogue.rs).
public=decc1d184f518ec4729296ede08fef04acc825e9e1b0ae82472e8341041a6bc8
repo=JodusNodus/rerbr
dist=$(cd "$(dirname "$0")/.." && pwd)/dist
version=${tag#v}
name=ReRBR-$version-windows-x86_64.zip

if [[ $(openssl pkey -in "$key" -pubout -outform DER | tail -c 32 | od -An -v -tx1 | tr -d ' \n') != "$public" ]]; then
    echo "sign-release.sh: $key is not the key the launcher knows" >&2
    exit 1
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
gh release download "$tag" --repo "$repo" --pattern "$name" --dir "$tmp"
size=$(stat -c %s "$tmp/$name")
sha256=$(sha256sum "$tmp/$name" | cut -d ' ' -f 1)
printf '{"version": "%s", "windows": {"name": "%s", "size": %s, "sha256": "%s"}}\n' \
    "$version" "$name" "$size" "$sha256" >"$tmp/list.json"
openssl pkeyutl -sign -rawin -inkey "$key" -in "$tmp/list.json" -out "$tmp/signature"
mkdir -p "$dist"
{
    od -An -v -tx1 "$tmp/signature" | tr -d ' \n'
    echo
    cat "$tmp/list.json"
} >"$dist/update.txt"

echo "$dist/update.txt is signed for $name. To add it to the release, before publishing it:"
echo
echo "  gh release upload $tag $dist/update.txt --repo $repo"
