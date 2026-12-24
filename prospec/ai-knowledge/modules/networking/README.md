# Networking
> Agent Mesh exposes local sessions over authenticated A2A JSON-RPC and translates remote responses into local task updates.

<!-- prospec:module-readme-format 2026-09-01 -->
<!-- prospec:auto-start -->
## Key Files
| File | Purpose |
|------|---------|
| `src/a2a.rs` | Axum routes, bearer authentication, agent cards and SDK request handling. |
| `src/remote.rs` | Peer discovery, SDK client operations and response conversion. |
| `src/http.rs` | URL policy, token lookup and the shared HTTP client. |

## Public API
- `a2a::serve(listener, db, public)` serves a loopback listener with an optional advertised HTTPS origin.
- `GET /agents/{id}/.well-known/agent-card.json` returns a local agent's interfaces and advertised skills.
- `POST /agents/{id}/a2a` accepts new user text requests, task lookup and cancellation.
- `remote::discover(url, token_env)` reads up to 1 MiB and selects a same-origin JSON-RPC interface.
- `remote::call(endpoint, token_env, operation)` returns a RemoteOutcome with a direct answer or a task carrying a validated PeerTaskId.

## Dependencies
**Depends on:** [Sessions](../sessions/README.md) for local profiles and inbound task identity, the A2A SDK for JSON-RPC, Axum and reqwest for HTTP.

**Used by:** [CLI and daemon](../cli-daemon/README.md), [Runtime](../runtime/README.md) for webhook HTTP policy and [Tests](../tests/README.md).

## Modification Guide
1. To add a capability, update the card and `RequestHandler` in `src/a2a.rs`. Check blocking and immediate responses in `tests/a2a.rs`.
2. To change task mapping, compare inbound `task` with outbound `outcome` and `Store::update_remote`. Test both direct messages and tasks in `src/remote.rs`.
3. To revise endpoint validation, check both the card URL and its advertised interface. Keep redirects disabled and exercise rejected URLs.

## Ripple Effects
Changes in `src/http.rs` affect both peer and webhook requests. Keep `AGENT_PEER_*_TOKEN` and `AGENT_WAKE_*_TOKEN` separate from the listener's `AGENT_TOKEN`.

## Pitfalls
- `Store::receive` delivers inbound work as `delegate` mail. A native `wait` claims its reminder without accepting the task.
- PeerTaskId validates nonblank IDs up to 256 bytes. Preserve all accepted bytes when polling or canceling.
- Managed shutdown fails unfinished inbound tasks. Blocking responses and GetTask expose TASK_STATE_FAILED with the original IDs. Only completed results carry artifacts.
- The authenticated URL path selects the session. Ignore caller-supplied tenant data for routing. Keep `Network::local` on active-only inspect. Hook recovery must not expose unknown sessions over A2A.
- Discovery adds the standard card path only at the origin root. Supply the full per-agent card URL for another Mesh daemon.
- SDK errors can include response bodies. Report the error code only.
<!-- prospec:auto-end -->
<!-- prospec:user-start -->
<!-- prospec:user-end -->
