#!/usr/bin/env bash
# Makes a draft release's update.txt, which the launcher's "Update and restart" needs (docs/development.md,
# "Packaging"): sign-release.sh TAG
#
# Downloads the release's Windows zip and Linux AppImage and writes their names, sizes and SHA-256 to dist/update.txt
# under our signature (the pack list's key; $RERBR_KEY, default ~/.config/rerbr/catalogue-key.pem). Nothing leaves this computer: the command
# that adds the file to the release is printed.
set -euo pipefail

tag=${1:?usage: sign-release.sh TAG}
key=${RERBR_KEY:-$HOME/.config/rerbr/catalogue-key.pem}
# The key the launcher knows (KEYS in crates/rbr-launcher/src/official/catalogue.rs).
public=decc1d184f518ec4729296ede08fef04acc825e9e1b0ae82472e8341041a6bc8
repo=JodusNodus/rerbr
dist=$(cd "$(dirname "$0")/.." && pwd)/dist
version=${tag#v}
windows=ReRBR-$version-windows-x86_64.zip
linux=ReRBR-$version-x86_64.AppImage

if [[ $(openssl pkey -in "$key" -pubout -outform DER | tail -c 32 | od -An -v -tx1 | tr -d ' \n') != "$public" ]]; then
    echo "sign-release.sh: $key is not the key the launcher knows" >&2
    exit 1
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
gh release download "$tag" --repo "$repo" --pattern "$windows" --pattern "$linux" --dir "$tmp"
# gh is content when one of the two is there.
for name in "$windows" "$linux"; do
    [[ -f $tmp/$name ]] || { echo "sign-release.sh: $tag has no $name" >&2; exit 1; }
done

# entry NAME: the file's name, size and SHA-256 as JSON.
entry() {
    local size sha256
    size=$(stat -c %s "$tmp/$1")
    sha256=$(sha256sum "$tmp/$1" | cut -d ' ' -f 1)
    printf '{"name": "%s", "size": %s, "sha256": "%s"}' "$1" "$size" "$sha256"
}
printf '{"version": "%s", "windows": %s, "linux-x86_64": %s}\n' "$version" "$(entry "$windows")" "$(entry "$linux")" \
    >"$tmp/list.json"
openssl pkeyutl -sign -rawin -inkey "$key" -in "$tmp/list.json" -out "$tmp/signature"
mkdir -p "$dist"
{
    od -An -v -tx1 "$tmp/signature" | tr -d ' \n'
    echo
    cat "$tmp/list.json"
} >"$dist/update.txt"

echo "$dist/update.txt is signed for $windows and $linux. To add it to the release, before publishing it:"
echo
echo "  gh release upload $tag $dist/update.txt --repo $repo"
