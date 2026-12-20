# Connect two daemons with A2A
[繁體中文](./a2a.zh-TW.md) • [Documentation](../README.md)

Use this guide when the recipient belongs to another daemon or exposes an A2A endpoint. For two repositories sharing a daemon, [route by worktree](./sessions.md) instead. Remote peers are added explicitly. There is no global session discovery.

> **Trust boundary.** HTTP is off by default. A daemon’s bearer token grants access to all local agents it exposes. Share it only with trusted peers. Use a separate home for this exercise and avoid recording tokens in shell history or logs.

## 1. Start two isolated daemons

Use one fresh shell on macOS or Linux with `agent-mesh` and `openssl` on PATH. Keep this shell open throughout. The two ports must be free. Each daemon receives its own inbound token and a separate variable for the other side’s token.

```sh
unset AGENT_ID
left=$(mktemp -d /tmp/mesh-left.XXXXXXXX)
right=$(mktemp -d /tmp/mesh-right.XXXXXXXX)
a=$(openssl rand -hex 32)
b=$(openssl rand -hex 32)
AGENT_TOKEN="$a" AGENT_PEER_RIGHT_TOKEN="$b" agent-mesh --home "$left" daemon --listen 127.0.0.1:8101 &
left_pid=$!
AGENT_TOKEN="$b" AGENT_PEER_LEFT_TOKEN="$a" agent-mesh --home "$right" daemon --listen 127.0.0.1:8102 &
right_pid=$!
unset a b
```

Wait for both `A2A listening at` lines. If either daemon fails, stop the other before retrying. The following commands use `--no-start` so a missing listener cannot be replaced by an on-demand daemon.

## 2. Register sessions and discover their cards

```sh
agent-mesh --no-start --home "$left" register alice
agent-mesh --no-start --home "$right" register bob
agent-mesh --no-start --home "$left" peer add bob http://127.0.0.1:8102/agents/bob/.well-known/agent-card.json --token-env AGENT_PEER_RIGHT_TOKEN
agent-mesh --no-start --home "$right" peer add alice http://127.0.0.1:8101/agents/alice/.well-known/agent-card.json --token-env AGENT_PEER_LEFT_TOKEN
```

The alias after `peer add` is local. The agent ID in the URL belongs to the remote daemon. The second registration lets Bob initiate requests in the opposite direction. A reply to Alice’s task uses the existing task even without a reverse alias. The token variable must exist in the **daemon** environment.

## 3. Delegate and reply

```sh
agent-mesh --no-start --home "$left" --as alice delegate bob 'Check the API page size limit'
agent-mesh --no-start --home "$right" --as bob inbox
```

Save Alice’s returned task ID as `OUTBOUND_ID`. Bob sees a message from `@a2a`. Replace `INBOUND_ID` below with the ID from **Bob’s inbox**. These IDs belong to different stores. This demo uses manual sessions, so you supply the answer.

```sh
agent-mesh --no-start --home "$right" --as bob reply INBOUND_ID 'The limit is 100 items.'
agent-mesh --no-start --home "$left" --as alice status OUTBOUND_ID
agent-mesh --no-start --home "$left" --as alice inbox
```

If the task is still `submitted` or `working`, check again after the next poll. Expect `completed` and the reply text. To disconnect, use `peer remove ALIAS` after outstanding work finishes. Stop both test processes when done. The temporary directories retain the SQLite files until you remove them.

```sh
kill "$left_pid" "$right_pid"
wait "$left_pid" "$right_pid" || true
```

## Connect an external peer

Agent Mesh uses the [official A2A Rust SDK](https://github.com/a2aproject/a2a-rs) for A2A 1.0 JSON-RPC. The text interface supports `SendMessage`, `GetTask` and `CancelTask`.

| Boundary | Behavior |
| --- | --- |
| Inbound | Bind to loopback. For access from another machine, use an HTTPS reverse proxy, forward `Authorization` and `A2A-Version`, and advertise an HTTPS origin with `--public-url`. |
| Discovery | Use the full card URL for each Mesh session. The advertised JSON-RPC endpoint must share the card’s origin. HTTP is allowed only on loopback. Redirects, embedded credentials, query strings and fragments are rejected. |
| RPC | POST to `/agents/ID/a2a` with `A2A-Version: 1.0` and bearer authentication. Set `configuration.returnImmediately=true` for an asynchronous handle. Reuse the same `messageId` for a retry to the same recipient. |
| Payloads | Text only. No streaming, push notifications, files or automatic continuation of input-required or auth-required tasks. The Agent Card limit is 1 MiB, the HTTP timeout is 10 seconds and inbox text is limited to 65,536 bytes. The card limit does not bound SDK RPC responses. |

## Recover interrupted work

Remote `send` and `delegate` both create local tasks. A direct text reply can complete one immediately. An acknowledged task needs a nonblank peer ID of at most 256 bytes. The daemon preserves the exact ID for polling and cancellation. After restart, it resumes open acknowledged work and fails open tasks with missing or invalid IDs without resending.

Ten consecutive poll failures end local tracking with the remote outcome unknown. Check with the peer before resending. If a managed recipient exits with unfinished inbound work, an authorized `GetTask` returns `TASK_STATE_FAILED` with the original task and context IDs and no success artifact.
