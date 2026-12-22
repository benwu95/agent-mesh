#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
tmp=$(mktemp -d /tmp/mesh-install.XXXXXXXX)
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' INT TERM HUP
unset AGENT_MESH_INSTALL_VERSION AGENT_MESH_BOOTSTRAP
export HOME="$tmp/home dir" PATH="$tmp/mock:/usr/bin:/bin"
mkdir -p "$tmp/mock" "$tmp/plugin/bin" "$HOME"
cp bin/agent-mesh bin/agent-mesh.cmd bin/claude.ps1 "$tmp/plugin/bin/"
cp install.sh "$tmp/plugin/"
chmod 600 "$tmp/plugin/bin/agent-mesh" "$tmp/plugin/install.sh"

cat > "$tmp/mock/uname" <<'SH'
#!/bin/sh
case "$1" in
    -m) echo "$ARCH" ;;
    -s) echo "$OS" ;;
    *) exit 2 ;;
esac
SH
cat > "$tmp/mock/curl" <<'SH'
#!/bin/sh
set -eu
if [ "${PROBE:-}" = hook ]; then
    if read -r payload; then echo "download consumed hook input: $payload" >&2; exit 1; fi
    case " $* " in *" --max-time 22 --retry 0 "*) ;; *) exit 1 ;; esac
fi
while [ "$1" != --output ]; do shift; done
releases=https://github.com/benwu95/agent-mesh/releases
base=$releases/download/v${EXPECTED_VERSION:-0.7.0}
echo "$3" >> "$HOME/requests"
if [ "$3" = "$releases/latest" ]; then
    case "${FAILURE:-}" in
        redirect) printf '200 https://github.com/other/project/releases/tag/v0.7.0' ;;
        notfound) printf '404 %s/latest' "$releases"; exit 22 ;;
        *) printf '200 %s/tag/v%s' "$releases" "${LATEST_VERSION:-0.7.0}" ;;
    esac
    exit 0
fi
case "${3##*/}:${FAILURE:-}" in
    SHA256SUMS:404) printf 404; exit 0 ;;
    SHA256SUMS:partial) printf error > "$2"; printf 404; exit 0 ;;
    SHA256SUMS:empty) : > "$2"; printf 200; exit 0 ;;
    SHA256SUMS:missing) printf 200; exit 0 ;;
    SHA256SUMS:network) exit 6 ;;
    "$ASSET:binary") printf 404; exit 0 ;;
esac
printf 200
case "$3" in
    "$base/SHA256SUMS") printf '%s  %s\n' "$DIGEST" "$ASSET" > "$2" ;;
    "$base/$ASSET")
        cp "$ARCHIVE" "$2"
        if [ "${FAILURE:-}" = race ]; then
            printf '#!/bin/sh\necho concurrent\n' > "$HOME/.local/bin/agent-mesh"
            chmod +x "$HOME/.local/bin/agent-mesh"
        fi ;;
    *) exit 1 ;;
esac
SH
cat > "$HOME/release" <<'SH'
#!/bin/sh
case "$1" in
    --version) echo 'agent-mesh 0.7.0' ;;
    hook) cat ;;
    *) printf '%s\n' "$@" ;;
esac
SH
chmod +x "$tmp/mock/"*
mkdir "$tmp/release"
cp "$HOME/release" "$tmp/release/agent-mesh"
export ARCHIVE="$tmp/release.tar.gz"
COPYFILE_DISABLE=1 tar -czf "$ARCHIVE" -C "$tmp/release" agent-mesh
digest=$(shasum -a 256 < "$ARCHIVE")
export DIGEST="${digest%% *}"
installed="$HOME/.local/bin/agent-mesh"
while read -r OS ARCH ASSET; do
    export OS ARCH ASSET
    sh install.sh --cli-only
    cmp "$HOME/release" "$installed"
done <<'TARGETS'
Linux x86_64 agent-mesh-x86_64-unknown-linux-gnu.tar.gz
Linux aarch64 agent-mesh-aarch64-unknown-linux-gnu.tar.gz
Darwin arm64 agent-mesh-aarch64-apple-darwin.tar.gz
Darwin x86_64 agent-mesh-x86_64-apple-darwin.tar.gz
TARGETS

export OS=Darwin ARCH=arm64 ASSET=agent-mesh-aarch64-apple-darwin.tar.gz
: > "$HOME/requests"
sh install.sh --cli-only
test "$(head -n 1 "$HOME/requests")" = https://github.com/benwu95/agent-mesh/releases/latest
test "$(wc -l < "$HOME/requests")" -eq 3
: > "$HOME/requests"
LATEST_VERSION=0.8.0 AGENT_MESH_INSTALL_VERSION=v0.7.0 sh install.sh --cli-only
test "$(wc -l < "$HOME/requests")" -eq 2
: > "$HOME/requests"
if AGENT_MESH_INSTALL_VERSION=../bad sh install.sh --cli-only 2>"$tmp/error"; then exit 1; fi
test ! -s "$HOME/requests"
for failure in redirect notfound; do
    : > "$HOME/requests"
    if FAILURE=$failure sh install.sh --cli-only 2>"$tmp/error"; then exit 1; fi
    test "$(wc -l < "$HOME/requests")" -eq 1
    cmp "$HOME/release" "$installed"
done
if LATEST_VERSION=0.8.0 EXPECTED_VERSION=0.8.0 sh install.sh --cli-only 2>"$tmp/error"; then exit 1; fi
grep -F 'unexpected binary version' "$tmp/error"
cmp "$HOME/release" "$installed"
export AGENT_MESH_INSTALL_VERSION=0.7.0
for failure in 404 partial empty missing network binary; do
    : > "$HOME/requests"
    if FAILURE=$failure sh install.sh --cli-only 2>"$tmp/error"; then exit 1; fi
    case "$failure" in
        binary) file=$ASSET; requests=2 ;;
        *) file=SHA256SUMS; requests=1 ;;
    esac
    test "$(wc -l < "$HOME/requests")" -eq "$requests"
    grep -F "download failed" "$tmp/error" | grep -F "/v0.7.0/$file" >/dev/null
    if grep -E 'awk:|missing or duplicate checksum' "$tmp/error"; then exit 1; fi
    cmp "$HOME/release" "$installed"
done

repo="$tmp/source tree"
mkdir -p "$repo/src"
cp install.sh "$repo/"
touch "$repo/Cargo.toml" "$repo/Cargo.lock" "$repo/src/main.rs"
cat > "$tmp/mock/cargo" <<'SH'
#!/bin/sh
set -eu
test -f Cargo.lock
test "$1" = build
if [ "${FAILURE:-}" = build ]; then exit 1; fi
case " $* " in *" --locked "*) ;; *) exit 1 ;; esac
case " $* " in *" --release "*) ;; *) exit 1 ;; esac
mkdir -p target/release
cp "$HOME/release" target/release/agent-mesh
SH
chmod +x "$tmp/mock/cargo"
: > "$HOME/requests"
rm "$installed"
(cd "$tmp" && sh "$repo/install.sh" --local --cli-only)
cmp "$HOME/release" "$installed"
if FAILURE=build sh "$repo/install.sh" --cli-only --local; then exit 1; fi
if sh "$tmp/plugin/install.sh" --local --cli-only 2>"$tmp/error"; then exit 1; fi
grep -F 'source checkout' "$tmp/error" >/dev/null
if sh install.sh --typo 2>"$tmp/error"; then exit 1; fi
grep -F 'usage:' "$tmp/error" >/dev/null
if sh install.sh --yes --cli-only 2>"$tmp/error"; then exit 1; fi
grep -F 'usage:' "$tmp/error" >/dev/null
if sh install.sh </dev/null 2>"$tmp/error"; then exit 1; fi
grep -F 'terminal' "$tmp/error" >/dev/null
test ! -s "$HOME/requests"
cmp "$HOME/release" "$installed"
cp "$ARCHIVE" "$tmp/valid.tar.gz"
printf '\n# tampered\n' >> "$tmp/release/agent-mesh"
COPYFILE_DISABLE=1 tar -czf "$ARCHIVE" -C "$tmp/release" agent-mesh
if sh install.sh --cli-only 2>"$tmp/error"; then exit 1; fi
grep -F 'checksum mismatch' "$tmp/error" >/dev/null
cmp "$HOME/release" "$installed"
mv "$tmp/valid.tar.gz" "$ARCHIVE"
test "$(sh bin/agent-mesh 'two words' --json)" = "$(printf 'two words\n--json')"
mv "$installed" "$tmp/mock/agent-mesh"
test "$(sh bin/agent-mesh --version)" = "agent-mesh 0.7.0"
test "$(PATH="$PWD/bin:$PATH" sh bin/agent-mesh --version)" = "agent-mesh 0.7.0"
test ! -f "$installed"
mv "$tmp/mock/agent-mesh" "$HOME/release"
test "$(sh "$tmp/plugin/bin/agent-mesh" --version)" = "agent-mesh 0.7.0"
rm "$installed"
test "$(PATH="$PWD/bin:$PATH" sh bin/agent-mesh --version)" = "agent-mesh 0.7.0"
test -x "$installed"
rm "$installed"
wrapper="$tmp/plugin/bin/agent-mesh"
export AGENT_MESH_INSTALL_VERSION=0.8.0
: > "$HOME/requests"
test "$(sh "$wrapper" hook agy tool)" = '{}'
test ! -s "$HOME/requests"
if FAILURE=404 sh "$wrapper" hook claude start 2>"$tmp/error"; then exit 1; fi
grep -F 'download failed' "$tmp/error" >/dev/null
test ! -e "$installed"
for first in claude codex agy; do
    : > "$HOME/requests"
    for provider in "$first" claude codex agy; do
        case "$provider" in
            agy) payload='{"conversationId":"agy"}' ;;
            *) payload="{\"session_id\":\"$provider\"}" ;;
        esac
        test "$(printf '%s\n' "$payload" | PROBE=hook sh "$wrapper" hook "$provider" start)" = "$payload"
    done
    test "$(wc -l < "$HOME/requests")" -eq 2
    test ! -e "$HOME/.agent-mesh/config.toml"
    rm "$installed"
done
printf '%s\n' one | sh "$wrapper" hook codex start > "$tmp/one" &
pid=$!
printf '%s\n' two | sh "$wrapper" hook agy start > "$tmp/two"
wait "$pid"
test "$(cat "$tmp/one")" = one
test "$(cat "$tmp/two")" = two
cmp "$HOME/release" "$installed"
rm "$installed"
test "$(FAILURE=race sh "$wrapper" hook codex start </dev/null)" = concurrent
test "$("$installed")" = concurrent
cp "$HOME/release" "$installed"
printf '#!/bin/sh\nprintf "%%s\\n" "$@"\n' > "$tmp/mock/powershell.exe"
printf '#!/bin/sh\nprintf "win:%%s\\n" "$2"\n' > "$tmp/mock/cygpath"
chmod +x "$tmp/mock/powershell.exe" "$tmp/mock/cygpath"
test "$(MSYSTEM=MINGW64 sh "$wrapper" hook claude start </dev/null)" = "$(printf '%s\n' \
    -NoProfile -NonInteractive -File "win:$tmp/plugin/bin/agent-mesh.ps1" hook claude start)"
export PLUGIN_ROOT="$tmp/plugin" CLAUDE_PLUGIN_ROOT="$tmp/plugin"
: > "$HOME/requests"
for provider in claude codex agy; do
    command=$(python3 - "$provider" <<'PYTHON'
import json, sys
provider = sys.argv[1]
if provider == 'agy':
    event = json.load(open('hooks.json'))['agent-mesh']['SessionStart'][0]
else:
    event = json.load(open(f'integrations/{provider}.json'))['hooks']['SessionStart'][0]['hooks'][0]
print(event['command'])
PYTHON
)
    test "$(cd "$tmp/plugin" && printf '%s\n' "$provider" | sh -c "$command")" = "$provider"
done
test ! -s "$HOME/requests"
monitor=$(python3 - "$tmp/plugin" <<'PYTHON'
import json, sys
command = json.load(open('.claude-plugin/plugin.json'))['experimental']['monitors'][0]['command']
print(command.replace('${CLAUDE_PLUGIN_ROOT}', sys.argv[1]))
PYTHON
)
unset CLAUDE_PLUGIN_ROOT
test "$(sh -c "$monitor")" = monitor
echo 'Installer and wrapper checks passed'
