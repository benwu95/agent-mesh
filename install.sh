#!/bin/sh
set -eu
umask 077
version=0.2.0
base="https://github.com/benwu95/agent-mesh/releases/download/v$version"

fail() { echo "agent-mesh: $*" >&2; exit 1; }

case $(uname -s) in
    Darwin) os=apple-darwin ;;
    Linux) os=unknown-linux-gnu ;;
    *) fail "expected macOS or Linux (glibc)" ;;
esac
case $(uname -m) in
    arm64|aarch64) arch=aarch64 ;;
    x86_64|amd64) arch=x86_64 ;;
    *) fail "expected arm64 or x86_64" ;;
esac
asset="agent-mesh-$arch-$os"
case "$HOME" in /*) ;; *) fail "HOME must be absolute" ;; esac
dir="$HOME/.local/bin"
dest="$dir/agent-mesh"
mkdir -p "$dir"
if [ -L "$dest" ] || { [ -e "$dest" ] && [ ! -f "$dest" ]; }; then
    fail "refusing to replace $dest"
fi

tmp=$(mktemp -d "$dir/.agent-mesh.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' INT TERM HUP

download() {
    curl -q --fail --silent --show-error --location --proto '=https' --proto-redir '=https' \
        --connect-timeout 10 --max-time 180 --retry 2 --output "$tmp/$1" "$base/$1"
}

download SHA256SUMS
expected=$(awk -v file="$asset" '$2 == file { print $1; count++ } END { if (count != 1) exit 1 }' \
    "$tmp/SHA256SUMS") || fail "missing or duplicate checksum for $asset"
download "$asset"
if command -v sha256sum >/dev/null 2>&1; then
    digest=$(sha256sum < "$tmp/$asset")
else
    digest=$(shasum -a 256 < "$tmp/$asset")
fi
[ "$expected" = "${digest%% *}" ] || fail "checksum mismatch for $asset"
chmod 700 "$tmp/$asset"
[ "$("$tmp/$asset" --version)" = "agent-mesh $version" ] || fail "unexpected binary version"
mv -f "$tmp/$asset" "$dest"
echo "Installed agent-mesh $version at $dest" >&2
