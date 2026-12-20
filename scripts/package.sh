#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
out=${1:-target/agent-mesh-plugin}
mkdir -p "$(dirname "$out")"
mkdir "$out"
cp -R .agents .claude-plugin .codex-plugin .antigravity-plugin bin install.sh skills README.md integrations hooks.json "$out/"
