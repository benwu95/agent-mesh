#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
export PATH="$PWD/target/release:$PATH"
test -x target/release/agent-mesh || cargo build --locked --release
export AGENT_HOME="$(mktemp -d /tmp/agent-mesh.XXXXXXXX)"
unset AGENT_ID
agent-mesh daemon &
daemon=$!
cleanup() {
    kill "$daemon" 2>/dev/null || true
    wait "$daemon" || true
    rm -f "$AGENT_HOME"/agent.sock "$AGENT_HOME"/daemon.lock "$AGENT_HOME"/mesh.sqlite3*
    rmdir "$AGENT_HOME"
}
trap cleanup EXIT
trap 'exit 1' INT TERM
while ! test -S "$AGENT_HOME/agent.sock"; do
    kill -0 "$daemon"
    sleep 0.05
done
agent-mesh register writer --skill implementation >/dev/null
agent-mesh register reviewer --skill review >/dev/null
task=$(agent-mesh --as writer --json delegate reviewer "Review the proposed change")
id=$(printf '%s\n' "$task" | sed -E 's/.*"id":"([^"]+)".*/\1/')
agent-mesh --as reviewer inbox
agent-mesh --as reviewer reply "$id" "Review complete" >/dev/null
agent-mesh --as writer inbox
agent-mesh --as writer status "$id"
agent-mesh watch --once
