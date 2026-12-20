#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
tmp=$(mktemp -d /tmp/mesh-plugins.XXXXXXXX)
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' INT TERM HUP
root="$tmp/plugin"
sh scripts/package.sh "$root"
export HOME="$tmp/home" TMPDIR="$tmp/tmp"
export CODEX_HOME="$HOME/.codex" CLAUDE_CONFIG_DIR="$HOME/.claude" GEMINI_CLI_HOME="$HOME"
export XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share"
export CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 AGENT_HOME="$tmp/state"
unset AGENT_ID
mkdir -p "$TMPDIR" "$CODEX_HOME" "$CLAUDE_CONFIG_DIR" "$HOME/.local/bin"
cp target/release/agent-mesh "$HOME/.local/bin/"
claude plugin validate "$root" --strict --json
claude plugin install agent-mesh --marketplace "$root"
codex plugin marketplace add "$root" --json
codex plugin add agent-mesh@agent-mesh --json
agy plugin validate "$root" --strict --json
agy plugin install "$root"
for plugin in "$CLAUDE_CONFIG_DIR/plugins/cache/agent-mesh/agent-mesh/0.1.0" \
              "$CODEX_HOME/plugins/cache/agent-mesh/agent-mesh/0.1.0" \
              "$HOME/.gemini/config/plugins/agent-mesh"; do
    for item in skills/agent-communication/SKILL.md bin/agent-mesh install.sh; do
        cmp "$root/$item" "$plugin/$item"
    done
    sh "$plugin/bin/agent-mesh" skill > "$tmp/skill"
    cmp "$tmp/skill" "$plugin/skills/agent-communication/SKILL.md"
done
echo 'Three native plugin installs passed'
