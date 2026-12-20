#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
tmp=$(mktemp -d /tmp/mesh-setup.XXXXXXXX)
trap 'rm -rf "$tmp"' EXIT
export HOME="$tmp/home dir" AGENT_HOME="$tmp/state" PATH="$tmp/mock:/usr/bin:/bin"
unset AGENT_ID AGENT_MESH_WAKE
export XDG_CONFIG_HOME="$HOME/.config"
mkdir -p "$HOME" "$tmp/mock"
cli="$HOME/.local/bin/agent-mesh"
config="$AGENT_HOME/config.toml"
version=$(target/release/agent-mesh --version)
plugin="$HOME/.local/share/agent-mesh/plugin-${version#agent-mesh }"

cat > "$tmp/mock/cargo" <<'MOCK'
#!/bin/sh
test -x target/release/agent-mesh
MOCK
cat > "$tmp/mock/codex" <<'MOCK'
#!/bin/sh
echo "${0##*/} $*" >> "$HOME/calls"
MOCK
cp "$tmp/mock/codex" "$tmp/mock/claude"
chmod +x "$tmp/mock/"*

wizard() {
    python3 -c '
import os, pty, subprocess, sys
master, slave = pty.openpty()
os.write(master, sys.stdin.buffer.read())
subprocess.run(["sh", "install.sh", "--local"], stdin=slave,
               stderr=subprocess.STDOUT, check=True, timeout=30)
'
}

printf '\n\nno\n' | wizard > "$tmp/transcript"
grep -Fx '? Which agents should get the plugin?' "$tmp/transcript"
grep -Fx '? Which setup mode do you want?' "$tmp/transcript"
grep -Fx '? Apply these changes?' "$tmp/transcript"
test "$(grep -c '^? ' "$tmp/transcript")" -eq 3
for default in all quick no; do
    grep -F "  [Enter for $default] > " "$tmp/transcript" >/dev/null
done
if grep -F "$(printf '\033')" "$tmp/transcript"; then exit 1; fi
grep -F 'Canceled' "$tmp/transcript"
test ! -e "$cli" && test ! -e "$config" && test ! -e "$plugin" && test ! -e "$HOME/calls" || exit 1

printf 'missing\ncodex\nadvanced\nbad\nlocal\npassive\nlogin\nyes\n' | wizard > "$tmp/transcript"
test "$(grep -c '^? ' "$tmp/transcript")" -eq 8
grep -Fx '  Plugins        codex' "$tmp/transcript"
grep -Fx '  Discovery      local' "$tmp/transcript"
grep -Fx '  Notifications  passive' "$tmp/transcript"
grep -Fx '  Startup        login' "$tmp/transcript"
grep -F 'unsupported or missing CLI' "$tmp/transcript"
grep -F 'Choose one of workspace, local, remote' "$tmp/transcript"
cmp target/release/agent-mesh "$cli"
cmp "$plugin/skills/agent-communication/SKILL.md" skills/agent-communication/SKILL.md
grep -F 'codex plugin add agent-mesh@agent-mesh' "$HOME/calls"
if grep -F 'claude' "$HOME/calls"; then exit 1; fi
grep -F 'scope = "local"' "$config"
grep -F 'mode = "passive"' "$config"
case $(uname -s) in
    Darwin) unit="$HOME/Library/LaunchAgents/io.github.benwu95.agent-mesh.plist" ;;
    Linux) unit="$HOME/.config/systemd/user/agent-mesh.service" ;;
esac
grep -F '/.local/bin/agent-mesh' "$unit"
cp "$config" "$tmp/saved"
printf '\n\ny\n' | wizard > "$tmp/transcript"
grep -F 'claude plugin install agent-mesh --marketplace' "$HOME/calls" | grep -F "plugin-${version#agent-mesh }"
cmp "$config" "$tmp/saved"
test "$(wc -l < "$HOME/calls")" -eq 5
sh install.sh --yes --local </dev/null 2>"$tmp/transcript"
if grep -E '^\? |\[Enter for ' "$tmp/transcript"; then exit 1; fi
test "$(wc -l < "$HOME/calls")" -eq 8
mkdir "$tmp/release"
cp target/release/agent-mesh "$tmp/release/"
sh scripts/package.sh "$tmp/release/plugin"
export ARCHIVE="$tmp/release.tar.gz"
COPYFILE_DISABLE=1 tar -czf "$ARCHIVE" -C "$tmp/release" agent-mesh plugin
cat > "$tmp/mock/curl" <<'MOCK'
#!/bin/sh
set -eu
while [ "$1" != --output ]; do shift; done
case "${3##*/}" in
    SHA256SUMS)
        digest=$(shasum -a 256 < "$ARCHIVE")
        printf '%s  agent-mesh-aarch64-apple-darwin.tar.gz\n' "${digest%% *}" > "$2" ;;
    agent-mesh-aarch64-apple-darwin.tar.gz) cp "$ARCHIVE" "$2" ;;
    *) exit 1 ;;
esac
printf 200
MOCK
cat > "$tmp/mock/uname" <<'MOCK'
#!/bin/sh
case "$1" in -s) echo Darwin ;; -m) echo arm64 ;; esac
MOCK
chmod +x "$tmp/mock/curl" "$tmp/mock/uname"
export HOME="$tmp/remote" AGENT_HOME="$tmp/remote-state"
sh install.sh --yes </dev/null
cmp target/release/agent-mesh "$HOME/.local/bin/agent-mesh"
test "$(wc -l < "$HOME/calls")" -eq 3
echo 'Interactive installer checks passed'
