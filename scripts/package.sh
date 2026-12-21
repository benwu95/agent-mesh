#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
out=${1:-target/agent-mesh-plugin}
mkdir -p "$(dirname "$out")"
mkdir "$out"
set --
while IFS= read -r page; do
    set -- "$@" "$page.md" "$page.zh-TW.md"
done < scripts/doc-pages.txt
for file in .agents/plugins/marketplace.json .claude-plugin/marketplace.json \
    .claude-plugin/plugin.json .codex-plugin/plugin.json .antigravity-plugin/plugin.json \
    bin/agent-mesh bin/claude.ps1 bin/agent-mesh.cmd install.sh skills/agent-communication/SKILL.md "$@" LICENSE RELEASE.md \
    integrations/claude.json integrations/codex.json hooks.json \
    examples/config.toml examples/advanced.toml src/wake-presets.toml; do
    mkdir -p "$out/$(dirname "$file")"
    cp "$file" "$out/$file"
done
