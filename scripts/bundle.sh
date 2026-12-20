#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
target=$(rustc -vV | sed -n 's/^host: //p')
name="agent-mesh-$target"
tmp=$(mktemp -d /tmp/mesh-dist.XXXXXXXX)
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' INT TERM HUP
out="$PWD/target/release/$name.tar.gz"
# Cargo separates encoded flags with ASCII unit separators, including paths with spaces.
sep=$(printf '\037')
flags=${CARGO_ENCODED_RUSTFLAGS-$(printf '%s' "${RUSTFLAGS:-}" | tr ' ' '\037')}
flags="${flags:+$flags$sep}--remap-path-prefix=$HOME=/build/home"
flags="$flags$sep--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/build/cargo"
flags="$flags$sep--remap-path-prefix=$PWD=/build/src"
CARGO_ENCODED_RUSTFLAGS="$flags" cargo build --release --locked --target-dir target >&2
sh scripts/package.sh "$tmp/plugin"
cp target/release/agent-mesh scripts/install-local.sh "$tmp/"
if LC_ALL=C grep -aFq -e "$HOME/" -e "$PWD/" "$tmp/agent-mesh"; then
    echo 'Refusing to package a binary containing local build paths' >&2
    exit 1
fi
target/release/agent-mesh skill > "$tmp/embedded"
cmp "$tmp/embedded" "$tmp/plugin/skills/agent-communication/SKILL.md"
version=$(target/release/agent-mesh --version)
version=${version#agent-mesh }
grep -Fx "version=$version" install.sh >/dev/null
for manifest in .claude-plugin .codex-plugin .antigravity-plugin; do
    grep -F "\"version\": \"$version\"" "$manifest/plugin.json" >/dev/null
done
cd "$tmp"
if command -v sha256sum >/dev/null 2>&1; then
    sha256sum agent-mesh > SHA256SUMS
else
    shasum -a 256 agent-mesh > SHA256SUMS
fi
case $(tar --version) in
    *bsdtar*) set -- --uid 0 --gid 0 ;;
    *) set -- --owner=0 --group=0 ;;
esac
COPYFILE_DISABLE=1 tar --numeric-owner "$@" -czf "$out" agent-mesh SHA256SUMS plugin install-local.sh
echo "$out"
