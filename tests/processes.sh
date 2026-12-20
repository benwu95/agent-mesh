#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
export CLI="$PWD/target/release/agent-mesh"
tmp=$(mktemp -d /tmp/mesh-tty.XXXXXXXX)
cleanup() {
    "$CLI" --no-start stop >/dev/null 2>&1 || true
    rm -rf "$tmp"
}
export AGENT_HOME="$tmp/state"
unset AGENT_ID AGENT_MESH_WAKE
trap cleanup EXIT
trap 'exit 1' INT TERM HUP
cd "$tmp"
mkdir .git
rustc -o agy - <<'RS'
fn main() {
    let status = std::process::Command::new("sh")
        .env("HOST_PID", std::process::id().to_string())
        .arg("fixture.sh").status().unwrap();
    assert!(status.success());
}
RS
export HOME="$tmp"
cat > fixture.sh <<'SH'
set -eu
discover() {
    "$CLI" --json discover --repo . --provider agy
}
discover | grep -F "\"pid\":$HOST_PID" >/dev/null
test "$("$CLI" --json list --all)" = '[]'
printf '{"conversationId":"sample","cwd":"%s"}' "$PWD" | "$CLI" hook agy start >/dev/null
"$CLI" --json inspect agy-sample | grep -F "\"host_pid\":$HOST_PID" >/dev/null
test "$(discover)" = '[]'
"$CLI" --as agy-sample leave >/dev/null
discover | grep -F "\"pid\":$HOST_PID" >/dev/null
touch passed
SH
case "$(uname -s)" in
    Darwin) script -q /dev/null ./agy </dev/null ;;
    Linux) script -qec './agy' /dev/null </dev/null ;;
    *) exit 1 ;;
esac
test -f passed
echo 'Terminal discovery and hook PID correlation passed'
