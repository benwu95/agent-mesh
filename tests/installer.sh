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
while [ "$1" != --output ]; do shift; done
base=https://github.com/benwu95/agent-mesh/releases/download/v0.2.0
case "$3" in
    "$base/SHA256SUMS") printf '%s  %s\n' "$DIGEST" "$ASSET" > "$2" ;;
    "$base/$ASSET") cp "$HOME/release" "$2" ;;
    *) exit 1 ;;
esac
SH
cat > "$HOME/release" <<'SH'
#!/bin/sh
if [ "$1" = --version ]; then echo 'agent-mesh 0.2.0'; else printf '%s\n' "$@"; fi
SH
chmod +x "$tmp/mock/"*
digest=$(shasum -a 256 < "$HOME/release")
export DIGEST="${digest%% *}"
installed="$HOME/.local/bin/agent-mesh"
while read -r OS ARCH ASSET; do
    export OS ARCH ASSET
    sh install.sh
    cmp "$HOME/release" "$installed"
done <<'TARGETS'
Linux x86_64 agent-mesh-x86_64-unknown-linux-gnu
Linux aarch64 agent-mesh-aarch64-unknown-linux-gnu
Darwin arm64 agent-mesh-aarch64-apple-darwin
Darwin x86_64 agent-mesh-x86_64-apple-darwin
TARGETS

export OS=Darwin ARCH=arm64 ASSET=agent-mesh-aarch64-apple-darwin
printf '\n# tampered\n' >> "$HOME/release"
if sh install.sh; then exit 1; fi
test "$("$installed" --version)" = "agent-mesh 0.2.0"
if cmp -s "$HOME/release" "$installed"; then exit 1; fi
test "$(sh bin/agent-mesh 'two words' --json)" = "$(printf 'two words\n--json')"
mv "$installed" "$tmp/mock/agent-mesh"
test "$(sh bin/agent-mesh --version)" = "agent-mesh 0.2.0"
test "$(PATH="$PWD/bin:$PATH" sh bin/agent-mesh --version)" = "agent-mesh 0.2.0"
test ! -f "$installed"
mv "$tmp/mock/agent-mesh" "$HOME/release"
test "$(sh "$tmp/plugin/bin/agent-mesh" --version)" = "agent-mesh 0.2.0"
rm "$installed"
test "$(PATH="$PWD/bin:$PATH" sh bin/agent-mesh --version)" = "agent-mesh 0.2.0"
test -x "$installed"
echo 'Installer and wrapper checks passed'
