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
if [ "$#" -eq 0 ]; then set -- --all; fi
exec ./agent-mesh install-bundle "$@"
