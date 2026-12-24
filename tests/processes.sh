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
printf '[session]\nidle_timeout=1\nheartbeat_interval=1\n[providers.agy]\nwake="wait"\n' > "$AGENT_HOME/config.toml"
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
hook() {
    printf '{"conversationId":"sample","cwd":"%s","fullyIdle":true,"continuationActive":false,"terminationReason":"NO_TOOL_CALL"}' "$PWD" |
        "$CLI" hook agy "$1"
}
check_waiting() {
    for _ in 1 2 3 4 5 6; do
        if { [ "$1" = true ] || [ -s notice ]; } &&
            "$CLI" --json inspect agy-sample | grep -Fq "\"waiting\":$1"; then
            return 0
        fi
        sleep 1
    done
    return 1
}
start_wait() {
    : > notice
    "$CLI" wait --as agy-sample --json > notice 2> errors &
    waiter=$!
    trap 'kill "$waiter" 2>/dev/null || true' EXIT
}
finish_wait() {
    check_waiting false
    wait "$waiter"
    trap - EXIT
    test ! -s errors
    grep -Fq '"notice":"Agent Mesh inbox updated.' notice
    if grep -Fq 'private body' notice; then exit 1; fi
}
hook start | grep -Fq 'agent-mesh wait --as agy-sample'
hook prompt | grep -Fq 'agent-mesh wait --as agy-sample'
hook stop | grep -Fq '"decision":"continue"'
"$CLI" register sender >/dev/null
for kind in send discuss; do
    start_wait
    check_waiting true
    test "$(hook prompt)" = '{}'
    test "$(hook stop)" = '{}'
    if [ "$kind" = send ]; then
        "$CLI" stop >/dev/null
        sleep 3
        kill -0 "$waiter"
        check_waiting true
    fi
    "$CLI" --as sender "$kind" agy-sample 'private body' >/dev/null
    finish_wait
    prompt=$(hook prompt)
    case "$prompt" in *'inbox updated'*) exit 1 ;; esac
    printf '%s' "$prompt" | grep -Fq 'agent-mesh wait --as agy-sample'
    "$CLI" --as agy-sample inbox | grep -Fq 'private body'
done
cp "$AGENT_HOME/config.toml" wait.toml
"$CLI" stop >/dev/null
printf '[providers.agy]\nwake="command"\ncommand="unused"\n' > "$AGENT_HOME/config.toml"
hook start >/dev/null
"$CLI" --json inspect agy-sample | grep -Fq '"wake":"config:agy"'
"$CLI" stop >/dev/null
cp wait.toml "$AGENT_HOME/config.toml"
"$CLI" --as sender send agy-sample 'after adapter change' >/dev/null
sleep 2
start_wait
finish_wait
hook stop | grep -Fq '"decision":"continue"'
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
