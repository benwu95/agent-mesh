#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
export PATH="$PWD/target/release:$PATH"
test -x target/release/agent || cargo build --locked --release
export AGENT_HOME="$(mktemp -d /tmp/agent-mesh.XXXXXXXX)"
unset AGENT_ID
agent daemon &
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
agent register writer --skill implementation >/dev/null
agent register reviewer --skill review >/dev/null
task=$(agent --as writer --json delegate reviewer "Review the proposed change")
id=$(printf '%s\n' "$task" | sed -E 's/.*"id":"([^"]+)".*/\1/')
agent --as reviewer inbox
agent --as reviewer reply "$id" "Review complete" >/dev/null
agent --as writer inbox
agent --as writer status "$id"
agent watch --once
