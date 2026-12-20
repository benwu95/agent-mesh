#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
target=$(rustc -vV | sed -n 's/^host: //p')
name="agent-mesh-$target"
tmp=$(mktemp -d /tmp/mesh-dist.XXXXXXXX)
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' INT TERM HUP
out="$PWD/target/release/$name.tar.gz"
sh scripts/package.sh "$tmp/plugin"
cp target/release/agent-mesh scripts/install-local.sh "$tmp/"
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
COPYFILE_DISABLE=1 tar czf "$out" agent-mesh SHA256SUMS plugin install-local.sh
echo "$out"
