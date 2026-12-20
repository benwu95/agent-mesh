#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
tmp=$(mktemp -d /tmp/mesh-install.XXXXXXXX)
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' INT TERM HUP
export HOME="$tmp/home dir" PATH="$tmp/mock:/usr/bin:/bin"
mkdir -p "$tmp/mock" "$tmp/plugin/bin" "$HOME"
cp bin/agent-mesh "$tmp/plugin/bin/"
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
base=https://github.com/benwu95/agent-mesh/releases/download/v0.5.3
echo "$3" >> "$HOME/requests"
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
    "$base/$ASSET") cp "$HOME/release" "$2" ;;
    *) exit 1 ;;
esac
SH
cat > "$HOME/release" <<'SH'
#!/bin/sh
case "$1" in
    --version) echo 'agent-mesh 0.5.3' ;;
    hook) cat ;;
    *) printf '%s\n' "$@" ;;
esac
SH
chmod +x "$tmp/mock/"*
digest=$(shasum -a 256 < "$HOME/release")
export DIGEST="${digest%% *}"
installed="$HOME/.local/bin/agent-mesh"
while read -r OS ARCH ASSET; do
    export OS ARCH ASSET
    sh install.sh --cli-only
    cmp "$HOME/release" "$installed"
done <<'TARGETS'
Linux x86_64 agent-mesh-x86_64-unknown-linux-gnu
Linux aarch64 agent-mesh-aarch64-unknown-linux-gnu
Darwin arm64 agent-mesh-aarch64-apple-darwin
Darwin x86_64 agent-mesh-x86_64-apple-darwin
TARGETS

export OS=Darwin ARCH=arm64 ASSET=agent-mesh-aarch64-apple-darwin
for failure in 404 partial empty missing network binary; do
    : > "$HOME/requests"
    if FAILURE=$failure sh install.sh --cli-only 2>"$tmp/error"; then exit 1; fi
    case "$failure" in
        binary) file=$ASSET; requests=2 ;;
        *) file=SHA256SUMS; requests=1 ;;
    esac
    test "$(wc -l < "$HOME/requests")" -eq "$requests"
    grep -F "download failed" "$tmp/error" | grep -F "/v0.5.3/$file" >/dev/null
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
printf '\n# tampered\n' >> "$HOME/release"
if sh install.sh --cli-only; then exit 1; fi
test "$("$installed" --version)" = "agent-mesh 0.5.3"
if cmp -s "$HOME/release" "$installed"; then exit 1; fi
test "$(sh bin/agent-mesh 'two words' --json)" = "$(printf 'two words\n--json')"
mv "$installed" "$tmp/mock/agent-mesh"
test "$(sh bin/agent-mesh --version)" = "agent-mesh 0.5.3"
test "$(PATH="$PWD/bin:$PATH" sh bin/agent-mesh --version)" = "agent-mesh 0.5.3"
test ! -f "$installed"
mv "$tmp/mock/agent-mesh" "$HOME/release"
test "$(sh "$tmp/plugin/bin/agent-mesh" --version)" = "agent-mesh 0.5.3"
rm "$installed"
test "$(PATH="$PWD/bin:$PATH" sh bin/agent-mesh --version)" = "agent-mesh 0.5.3"
test -x "$installed"
rm "$installed"
wrapper="$tmp/plugin/bin/agent-mesh"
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
echo 'Installer and wrapper checks passed'
