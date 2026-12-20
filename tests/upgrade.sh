#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
tmp=$(mktemp -d /tmp/mesh-upgrade.XXXXXXXX)
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' INT TERM HUP
export HOME="$tmp/home dir" TMPDIR="$tmp/tmp" AGENT_HOME="$tmp/state"
export CODEX_HOME="$HOME/.codex" CLAUDE_CONFIG_DIR="$HOME/.claude" GEMINI_CLI_HOME="$HOME"
export XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share"
export CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1
unset AGENT_ID AGENT_MESH_WAKE
mkdir -p "$TMPDIR" "$CODEX_HOME" "$CLAUDE_CONFIG_DIR" "$HOME/.local/bin" "$AGENT_HOME"
chmod 700 "$AGENT_HOME"
legacy="$HOME/.local/share/agent-mesh/plugin-0.4.0"
sh scripts/package.sh "$legacy"
for manifest in .claude-plugin .codex-plugin .antigravity-plugin; do
    sed -E 's/"version": "[^"]+"/"version": "0.4.0"/' "$legacy/$manifest/plugin.json" > "$tmp/manifest"
    mv "$tmp/manifest" "$legacy/$manifest/plugin.json"
done
echo 'previous release' >> "$legacy/skills/agent-communication/SKILL.md"
cp -R "$legacy" "$tmp/git-source"
claude plugin install agent-mesh --marketplace "$legacy"
codex plugin marketplace add "$legacy"
codex plugin add agent-mesh@agent-mesh
agy plugin install "$legacy"
claude plugin marketplace list --json > "$tmp/claude-before"
codex plugin marketplace list --json > "$tmp/codex-before"
printf '[notifications]\nmode = "passive"\n' > "$AGENT_HOME/config.toml"
chmod 600 "$AGENT_HOME/config.toml"
cp "$AGENT_HOME/config.toml" "$tmp/config"
version=$(target/release/agent-mesh --version | cut -d ' ' -f2)
stable="$HOME/.local/share/agent-mesh/marketplace"
unused="$HOME/.local/share/agent-mesh/plugin-0.5.0"
sh scripts/package.sh "$unused"
mkdir "$tmp/fail"
export REAL_CODEX
REAL_CODEX=$(command -v codex)
cat > "$tmp/fail/codex" <<'MOCK'
#!/bin/sh
if [ "$1 $2" = 'plugin add' ]; then exit 73; fi
exec "$REAL_CODEX" "$@"
MOCK
chmod +x "$tmp/fail/codex"
for pass in rollback upgrade repeat; do
    stage=$(mktemp -d "$HOME/.local/bin/.agent-mesh.XXXXXXXX")
    cp target/release/agent-mesh "$stage/"
    sh scripts/package.sh "$stage/plugin"
    if [ "$pass" = rollback ]; then
        if PATH="$tmp/fail:$PATH" "$stage/agent-mesh" setup --installer --yes 2>"$tmp/failure"; then exit 1; fi
        grep -F '73' "$tmp/failure" >/dev/null
        claude plugin marketplace list --json | diff -u "$tmp/claude-before" -
        codex plugin marketplace list --json | diff -u "$tmp/codex-before" -
        test ! -e "$stable"
        test -d "$unused"
        echo 'Marketplace rollback checks passed'
        continue
    fi
    cache="$CODEX_HOME/plugins/cache/agent-mesh/agent-mesh/$version"
    if [ "$pass" = repeat ]; then
        ln "$stable/hooks.json" "$tmp/original-source"
        ln "$cache/integrations/codex.json" "$tmp/original-hook"
        cp "$CODEX_HOME/config.toml" "$tmp/original-config"
        PATH="$tmp/fail:$PATH" "$stage/agent-mesh" setup --installer --yes
        test "$stable/hooks.json" -ef "$tmp/original-source"
        test "$cache/integrations/codex.json" -ef "$tmp/original-hook"
        cmp "$tmp/original-config" "$CODEX_HOME/config.toml"
    else
        "$stage/agent-mesh" setup --installer --yes
    fi
    cmp "$tmp/config" "$AGENT_HOME/config.toml"
    claude plugin marketplace list --json | grep -F '/agent-mesh/marketplace"' >/dev/null
    codex plugin marketplace list --json | grep -F '/agent-mesh/marketplace"' >/dev/null
    grep -F 'previous release' "$legacy/skills/agent-communication/SKILL.md" >/dev/null
    test ! -e "$unused"
    for root in "$stable" "$CLAUDE_CONFIG_DIR/plugins/cache/agent-mesh/agent-mesh/$version" \
        "$CODEX_HOME/plugins/cache/agent-mesh/agent-mesh/$version" "$HOME/.gemini/config/plugins/agent-mesh"; do
        for item in skills/agent-communication/SKILL.md integrations/claude.json integrations/codex.json hooks.json bin/agent-mesh; do
            cmp "$root/$item" "$item"
        done
    done
    if [ "$pass" = upgrade ]; then
        claude plugin list --json | grep -F "\"version\": \"$version\"" >/dev/null
    fi
    echo "Three native plugin checks passed ($pass)"
done

rm "$cache/integrations/codex.json"
for pass in repair change; do
    stage=$(mktemp -d "$HOME/.local/bin/.agent-mesh.XXXXXXXX")
    cp target/release/agent-mesh "$stage/"
    sh scripts/package.sh "$stage/plugin"
    if [ "$pass" = change ]; then
        echo 'same version update' >> "$stage/plugin/README.md"
    fi
    "$stage/agent-mesh" setup --installer --yes
    cmp "$stage/plugin/README.md" "$cache/README.md"
    cmp integrations/codex.json "$cache/integrations/codex.json"
    echo "Codex cache checks passed ($pass)"
done

export CODEX_HOME="$tmp/git-codex" CLAUDE_CONFIG_DIR="$tmp/git-claude" GIT_ALLOW_PROTOCOL=file
mkdir -p "$CODEX_HOME" "$CLAUDE_CONFIG_DIR"
export GIT_CONFIG_GLOBAL="$tmp/gitconfig"
remote="$tmp/git-source"
git init -q "$remote"
git -C "$remote" add .
git -C "$remote" -c user.name=fixture -c user.email=test@example.org commit -qm old
for url in https://github.com/benwu95/agent-mesh.git git@github.com:benwu95/agent-mesh.git; do
    git config --global --add url."file://$remote".insteadOf "$url"
done
cli="$HOME/.local/bin/agent-mesh"
"$cli" install claude codex --yes
cp -R "$stable/." "$remote/"
git -C "$remote" add .
git -C "$remote" -c user.name=fixture -c user.email=test@example.org commit -qm next
"$cli" install claude codex --yes
for dir in "$CLAUDE_CONFIG_DIR" "$CODEX_HOME"; do
    cmp "$dir/plugins/cache/agent-mesh/agent-mesh/$version/skills/agent-communication/SKILL.md" skills/agent-communication/SKILL.md
done
echo 'Two Git marketplace upgrades passed'
