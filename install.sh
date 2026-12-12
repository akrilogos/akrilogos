#!/usr/bin/env bash
set -euo pipefail

repo="akrilogos/akrilogos"
install_dir="${AK_INSTALL_DIR:-$HOME/.local/bin}"

fail() {
  printf 'ak installer: %s\n' "$*" >&2
  exit 1
}

case "$(uname -s)" in
  Linux) os=linux ;;
  Darwin) os=darwin ;;
  *) fail "unsupported operating system: $(uname -s)" ;;
esac

case "$(uname -m)" in
  x86_64|amd64) arch=x86_64 ;;
  aarch64|arm64) arch=aarch64 ;;
  *) fail "unsupported architecture: $(uname -m)" ;;
esac

target="${arch}-apple-darwin"
if [[ "$os" == linux ]]; then
  target="${arch}-unknown-linux-gnu"
fi

for tool in curl tar; do
  command -v "$tool" >/dev/null 2>&1 || fail "required command not found: $tool"
done

api="https://api.github.com/repos/$repo/releases/latest"
release_json=$(curl --fail --silent --show-error --location "$api") || fail "could not fetch the latest GitHub release"
tag=$(printf '%s' "$release_json" | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)
[[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "latest release has no stable version tag"

package="akrilogos-${tag}-${target}"
archive="$package.tar.gz"
base="https://github.com/$repo/releases/download/$tag/$archive"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
curl --fail --silent --show-error --location "$base" -o "$tmp/$archive" || fail "release asset not found: $archive"
curl --fail --silent --show-error --location "$base.sha256" -o "$tmp/$archive.sha256" || fail "could not download release checksum"

expected=$(awk 'NR == 1 { print $1 }' "$tmp/$archive.sha256")
[[ "$expected" =~ ^[[:xdigit:]]{64}$ ]] || fail "invalid SHA-256 file"
if command -v sha256sum >/dev/null 2>&1; then
  actual=$(sha256sum "$tmp/$archive" | awk '{ print $1 }')
else
  actual=$(shasum -a 256 "$tmp/$archive" | awk '{ print $1 }')
fi
[[ "${actual,,}" == "${expected,,}" ]] || fail "SHA-256 mismatch for $archive"

mkdir -p "$tmp/unpacked" "$install_dir"
tar -xzf "$tmp/$archive" -C "$tmp/unpacked"
[[ -f "$tmp/unpacked/$package/ak" ]] || fail "archive does not contain ak"
install -m 755 "$tmp/unpacked/$package/ak" "$install_dir/ak"
printf 'Installed %s to %s/ak\n' "$tag" "$install_dir"
if [[ ":$PATH:" != *":$install_dir:"* ]]; then
  printf 'Add this directory to PATH if needed: %s\n' "$install_dir"
fi
