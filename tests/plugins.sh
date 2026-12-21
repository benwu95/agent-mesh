#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
tmp=$(mktemp -d /tmp/mesh-plugins.XXXXXXXX)
cleanup() {
    if [ -S "$tmp/state/agent.sock" ]; then
        target/release/agent-mesh --home "$tmp/state" stop >/dev/null || true
    fi
    rm -rf "$tmp"
}
trap cleanup EXIT
trap 'exit 1' INT TERM HUP
archive=$(sh scripts/bundle.sh)
tar xzf "$archive" -C "$tmp"
root="$tmp/plugin"
export HOME="$tmp/home" TMPDIR="$tmp/tmp"
export CODEX_HOME="$HOME/.codex" CLAUDE_CONFIG_DIR="$HOME/.claude" GEMINI_CLI_HOME="$HOME"
export XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share"
export CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 AGENT_HOME="$tmp/state"
unset AGENT_ID AGENT_MESH_WAKE
mkdir -p "$TMPDIR" "$CODEX_HOME" "$CLAUDE_CONFIG_DIR" "$HOME/.local/bin"
cli="$HOME/.local/bin/agent-mesh"
printf 'unrelated file' > "$cli"
if sh "$tmp/install-local.sh" 2>"$tmp/conflict"; then exit 1; fi
grep -F 'Existing' "$tmp/conflict"
grep -Fx 'unrelated file' "$cli"
mv "$cli" "$tmp/unrelated"
sh "$tmp/install-local.sh"
printf 'previous build' >> "$cli"
sh "$tmp/install-local.sh"
cmp "$cli" "$tmp/agent-mesh"
cmp "$root/README.md" "$HOME/.local/share/agent-mesh/marketplace/README.md"
echo 'Archive upgrade checks passed'
claude plugin validate "$root" --strict --json
agy plugin validate "$root" --strict --json
for plugin in "$CLAUDE_CONFIG_DIR/plugins/cache/agent-mesh/agent-mesh/0.6.1" \
              "$CODEX_HOME/plugins/cache/agent-mesh/agent-mesh/0.6.1" \
              "$HOME/.gemini/config/plugins/agent-mesh"; do
    for item in skills/agent-communication/SKILL.md bin/agent-mesh bin/agent-mesh.cmd bin/claude.ps1 install.sh integrations/claude.json integrations/codex.json hooks.json; do
        cmp "$root/$item" "$plugin/$item"
    done
    sh "$plugin/bin/agent-mesh" skill > "$tmp/skill"
    cmp "$tmp/skill" "$plugin/skills/agent-communication/SKILL.md"
done
echo 'Three native plugin installs passed'
mv "$root" "$tmp/moved"
"$cli" setup --notifications passive --yes
claude="$CLAUDE_CONFIG_DIR/plugins/cache/agent-mesh/agent-mesh/0.6.1"
codex="$CODEX_HOME/plugins/cache/agent-mesh/agent-mesh/0.6.1"
agy="$HOME/.gemini/config/plugins/agent-mesh"
git init -q "$tmp/service"
printf '{"session_id":"one","cwd":"%s"}' "$tmp" | CLAUDE_PLUGIN_ROOT="$claude" sh -c '. "$CLAUDE_PLUGIN_ROOT/bin/claude.ps1"; InvokeAgentMesh "$CLAUDE_PLUGIN_ROOT" hook claude start' | grep -F -- '--as claude-one'
printf '{"session_id":"two","cwd":"%s"}' "$tmp/service" | sh "$codex/bin/agent-mesh" hook codex start | grep -F -- '--as codex-two'
printf '{"conversationId":"three","cwd":"%s"}' "$tmp" | (cd "$agy" && sh -c '"./bin/agent-mesh.cmd" hook agy start') | grep -F -- '--as agy-three'
for id in claude-one codex-two agy-three; do
    "$cli" --json list --all --skill agent-communication | grep -F "\"id\":\"$id\"" >/dev/null
done
echo 'Three native plugin Skills discovered'
task=$("$cli" --as claude-one --json delegate --repo service --provider codex 'Review this change')
id=$(printf '%s\n' "$task" | sed -E 's/.*"id":"([^"]+)".*/\1/')
"$cli" --as codex-two inbox | grep -F 'Review this change'
"$cli" --as codex-two reply "$id" "done"
"$cli" --as claude-one status "$id" | grep -F completed
opening=$("$cli" --as claude-one --json discuss --repo service 'Discuss pagination')
discussion=$(printf '%s\n' "$opening" | sed -E 's/.*"id":"([^"]+)".*/\1/')
"$cli" --as codex-two follow-up "$discussion" 'Can we use a cursor?'
"$cli" --as claude-one thread "$discussion" | grep -F 'Can we use a cursor?'
"$cli" --as claude-one send agy-three 'Check UI'
printf '{"conversationId":"three","cwd":"%s"}' "$tmp" | sh "$agy/bin/agent-mesh" hook agy prompt | grep -F 'inbox updated'
"$cli" --as agy-three inbox | grep -F 'Check UI'
printf '{"session_id":"two","cwd":"%s"}' "$tmp/service" | sh "$codex/bin/agent-mesh" hook codex end >/dev/null
"$cli" --as claude-one --json send --repo service --provider codex codex-two 'Resume this review' | grep -F '"delivery":"queued"'
"$cli" stop
printf '{"session_id":"two","cwd":"%s"}' "$tmp/service" | sh "$codex/bin/agent-mesh" hook codex start | grep -F 'inbox updated'
"$cli" --as codex-two inbox | grep -F 'Resume this review'
echo 'Pinned offline delivery passed'
"$cli" stop
"$HOME/.local/bin/agent-mesh" uninstall --all --yes
echo 'Three native plugin removals passed'
