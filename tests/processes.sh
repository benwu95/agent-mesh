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
mkdir -m 700 "$AGENT_HOME"
umask 077
printf '[session]\nidle_timeout=1\nheartbeat_interval=1\n' > "$AGENT_HOME/config.toml"
run_in_terminal() {
    case "$(uname -s)" in
        Darwin) script -q /dev/null "$1" </dev/null ;;
        Linux) script -qec "$1" /dev/null </dev/null ;;
        *) exit 1 ;;
    esac
}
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
printf '{"conversationId":"idle","cwd":"%s"}' "$PWD" | "$CLI" hook agy start >/dev/null
for _ in 1 2 3 4 5 6; do
    if "$CLI" --json list --activity away | grep -F '"id":"agy-idle"' >/dev/null; then
        touch passed
        break
    fi
    sleep 1
done
SH
run_in_terminal ./agy
test -f passed
cp agy claude
mkdir -p first/.git second/.git
export CLAUDE_CONFIG_DIR="$tmp/claude-config"
for repo in . first second; do
    name=launch
    if [ "$repo" != . ]; then name=$repo; fi
    skill="$repo/.claude/skills/$name"
    mkdir -p "$skill"
    printf '%s\n' '---' "name: $name" '---' > "$skill/SKILL.md"
done
cat > fixture.sh <<'SH'
set -eu
unset CLAUDE_PROJECT_DIR
check_binding() {
    profile=$("$CLI" --json inspect claude-parent)
    printf '%s\n' "$profile" | grep -F "\"host_pid\":$HOST_PID," >/dev/null
    printf '%s\n' "$profile" | grep -F "\"workspace\":\"$(pwd -P)\"" >/dev/null
    printf '%s\n' "$profile" | grep -F '"discovered_skills":["launch"]' >/dev/null
}
printf '{"session_id":"parent","cwd":"%s"}' "$PWD" | "$CLI" hook claude start >/dev/null
check_binding
printf '{"session_id":"parent","cwd":"%s/first"}' "$PWD" | "$CLI" hook claude prompt >/dev/null
check_binding
export CLAUDE_PROJECT_DIR="$PWD/second"
printf '{"session_id":"parent","cwd":"%s/second"}' "$PWD" | "$CLI" hook claude prompt >/dev/null
check_binding
printf '{"session_id":"parent","cwd":"%s/second","source":"compact"}' "$PWD" | "$CLI" hook claude start >/dev/null
check_binding
touch claude-passed
SH
run_in_terminal ./claude
test -f claude-passed
for _ in 1 2 3 4 5 6; do
    if "$CLI" --json list --offline | grep -F '"id":"agy-idle"' >/dev/null; then
        echo 'Terminal discovery, expiry with a live process and exit detection passed'
        exit 0
    fi
    sleep 1
done
exit 1
