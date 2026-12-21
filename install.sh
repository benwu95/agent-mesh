#!/bin/sh
set -eu
umask 077
version=0.6.1
releases=https://github.com/benwu95/agent-mesh/releases

fail() { echo "agent-mesh: $*" >&2; exit 1; }

usage() { fail "usage: sh install.sh [--local] [--yes | --cli-only]"; }
source_build=no
mode=interactive
for arg do
    case "$arg" in
        --local) [ "$source_build" = no ] || usage; source_build=yes ;;
        --yes|--cli-only) [ "$mode" = interactive ] || usage; mode=$arg ;;
        *) usage ;;
    esac
done
if [ "$mode" = interactive ] && [ ! -t 0 ]; then
    if [ ! -t 2 ] || ! ( : </dev/tty ) 2>/dev/null; then
        fail "interactive setup needs a terminal. Use --yes for defaults or --cli-only."
    fi
fi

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

limit=180
retries=2
if [ "$mode" = --cli-only ] && [ "${AGENT_MESH_BOOTSTRAP:-}" = 1 ]; then
    # Two downloads and registration must fit inside the 60s SessionStart timeout.
    limit=22
    retries=0
fi

fetch() {
    curl -q --fail --silent --show-error --location --proto '=https' --proto-redir '=https' \
        --connect-timeout 10 --max-time "$limit" --retry "$retries" "$@"
}

release_version() {
    requested=${AGENT_MESH_INSTALL_VERSION:-}
    if [ -z "$requested" ]; then
        # Resolve once so a concurrent release cannot mix checksums and binaries.
        if ! result=$(fetch --head --write-out '%{http_code} %{url_effective}' --output /dev/null "$releases/latest"); then
            fail "download failed: $releases/latest (HTTP ${result%% *})"
        fi
        case "$result" in
            "200 $releases/tag/v"*) requested=${result#"200 $releases/tag/"} ;;
            *) fail "unexpected redirect from $releases/latest" ;;
        esac
    fi
    requested=${requested#v}
    case "$requested" in *[!0-9.]*) fail "expected a release version like 0.6.0" ;; esac
    printf '%s\n' "$requested" | grep -Eq '^[0-9]+[.][0-9]+[.][0-9]+$' || fail "expected a release version like 0.6.0"
    printf '%s\n' "$requested"
}

download() {
    if ! http=$(fetch --write-out '%{http_code}' --output "$tmp/$1" "$base/$1") || [ "$http" != 200 ] || [ ! -s "$tmp/$1" ]; then
        fail "download failed: $base/$1 (HTTP ${http:-unknown}). Check the release or run 'sh install.sh --local' from a source checkout."
    fi
}

if [ "$source_build" = yes ]; then
    cd "$(dirname "$0")"
    [ -f Cargo.toml ] && [ -f Cargo.lock ] && [ -f src/main.rs ] || fail "--local requires the agent-mesh source checkout"
    command -v cargo >/dev/null 2>&1 || fail "--local requires Rust and Cargo"
    cargo build --release --locked --bin agent-mesh --target-dir target
    cp target/release/agent-mesh "$tmp/agent-mesh"
    if [ "$mode" != --cli-only ]; then sh scripts/package.sh "$tmp/plugin"; fi
else
    if [ "$mode" != --cli-only ]; then asset="$asset.tar.gz"; fi
    if [ "${AGENT_MESH_BOOTSTRAP:-}" != 1 ]; then version=$(release_version); fi
    base="$releases/download/v$version"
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
    if [ "$mode" = --cli-only ]; then
        mv "$tmp/$asset" "$tmp/agent-mesh"
    else
        tar -xzf "$tmp/$asset" -C "$tmp" agent-mesh plugin
    fi
fi
cli="$tmp/agent-mesh"
chmod 700 "$cli"
[ "$("$cli" --version)" = "agent-mesh $version" ] || fail "unexpected binary version"
case "$mode" in
    --cli-only)
        if [ "${AGENT_MESH_BOOTSTRAP:-}" = 1 ]; then
            # A concurrent session may already have installed the shared CLI.
            if ! ln "$cli" "$dest" 2>/dev/null; then
                if [ -f "$dest" ] && [ -x "$dest" ]; then exit 0; fi
                fail "cannot install $dest without replacing an existing file"
            fi
        else
            mv -f "$cli" "$dest"
        fi
        echo "Installed agent-mesh $version at $dest" >&2 ;;
    --yes) "$cli" setup --installer --yes ;;
    interactive)
        if [ -t 0 ]; then "$cli" setup --installer
        else "$cli" setup --installer </dev/tty
        fi ;;
esac
