#!/bin/sh
set -eu
umask 077
version=0.4.0
base="https://github.com/benwu95/agent-mesh/releases/download/v$version"

fail() { echo "agent-mesh: $*" >&2; exit 1; }

case "$#:${1:-}" in
    0:|1:--local) ;;
    *) fail "usage: sh install.sh [--local]" ;;
esac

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
    if ! http=$(curl -q --fail --silent --show-error --location --proto '=https' --proto-redir '=https' \
        --connect-timeout 10 --max-time 180 --retry 2 --write-out '%{http_code}' \
        --output "$tmp/$1" "$base/$1") || [ "$http" != 200 ] || [ ! -s "$tmp/$1" ]; then
        fail "download failed: $base/$1 (HTTP ${http:-unknown}). Check the release or run 'sh install.sh --local' from a source checkout."
    fi
}

if [ "${1:-}" = --local ]; then
    cd "$(dirname "$0")"
    [ -f Cargo.toml ] && [ -f Cargo.lock ] && [ -f src/main.rs ] || fail "--local requires the agent-mesh source checkout"
    command -v cargo >/dev/null 2>&1 || fail "--local requires Rust and Cargo"
    cargo build --release --locked --bin agent-mesh --target-dir target
    cp target/release/agent-mesh "$tmp/$asset"
else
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
fi
chmod 700 "$tmp/$asset"
[ "$("$tmp/$asset" --version)" = "agent-mesh $version" ] || fail "unexpected binary version"
mv -f "$tmp/$asset" "$dest"
echo "Installed agent-mesh $version at $dest" >&2
