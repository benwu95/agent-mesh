#!/bin/sh
set -eu
umask 077
cd "$(dirname "$0")"
case "$HOME" in /*) ;; *) exit 1 ;; esac
if command -v sha256sum >/dev/null 2>&1; then
    sha256sum -c SHA256SUMS
else
    shasum -a 256 -c SHA256SUMS
fi
version=$(./agent-mesh --version)
version=${version#agent-mesh }
dest="$HOME/.local/bin/agent-mesh"
root="$HOME/.local/share/agent-mesh/plugin-$version"
mkdir -p "$(dirname "$dest")" "$(dirname "$root")"
if [ -L "$dest" ] || { [ -e "$dest" ] && ! cmp -s "$dest" agent-mesh; }; then
    echo "Existing $dest differs. Back it up and move it before installing." >&2
    exit 1
fi
if [ -e "$root" ]; then
    diff -qr plugin "$root" || exit 1
else
    cp -R plugin "$root"
fi
if [ ! -e "$dest" ]; then
    cp agent-mesh "$dest"
    chmod 700 "$dest"
fi
if [ "$#" -eq 0 ]; then set -- --all; fi
exec "$dest" install "$@" --source "$root" --yes
