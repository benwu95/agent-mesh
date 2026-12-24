# Sessions
> The SQLite store tracks session presence, routes work to a single repository recipient and persists mail and tasks across restarts.

<!-- prospec:module-readme-format 2026-09-01 -->
<!-- prospec:auto-start -->
## Key Files
| File | Purpose |
|------|---------|
| `src/store.rs` | Transactions, request dispatch, mail delivery and task transitions. |
| `src/schema.sql` | Tables, indexes and JSON views for active and inactive sessions. |
| `src/repo.rs` | Git worktree resolution and recipient selection. |
| `src/timeline.rs` | Shared tasks. See [Shared Tasks](./shared-tasks.md). |
| `src/question.rs` | Questions of an assignment. See [Questions](./questions.md). |
| `src/presence.rs` | Signal expiry and reconciliation with host observations. |
| `src/processes.rs` | Host ancestry, lifetime tokens and process discovery. |
| `src/processes/windows.rs` | Windows process snapshots and exit checks. |
| `src/windows_identity.rs` | Windows user SIDs, private ACLs and UTF-16 paths shared with IPC. |

## Public API
- `Store::open(home)` initializes the database and fails unconfirmed outbound tasks after restart.
- `Store::query(request)` executes one operation in a transaction.
- `Store::check_hosts()` takes a process snapshot outside the database lock and reconciles current bindings.
- `Store::jobs()` expires abandoned runtimes and returns wake and poll work.
- `Store::claim(id)` rechecks the wake target and consumes pending notifications.
- `Store::receive(to, mid, context, text)` deduplicates inbound work by recipient and message ID.

## Dependencies
**Depends on:** SQLite via rusqlite and OS process APIs. No internal dependencies.

**Used by:** [CLI and daemon](../cli-daemon/README.md), [Runtime](../runtime/README.md), [Networking](../networking/README.md) and [Tests](../tests/README.md).

## Modification Guide
1. To change inbox behavior, update `Store::execute` and the `message_json` view together. Exercise concurrent reads and restart in `tests/local.rs`.
2. To change routing, trace `selector`, `candidates` and `recipient` in `src/repo.rs`. Cover duplicate checkout names before filtering by provider.
3. To change shared tasks, follow [Shared Tasks](./shared-tasks.md). To change questions, follow [Questions](./questions.md).
4. To change host detection, test PID reuse in `src/processes.rs` and stale snapshots after rejoin in `src/presence.rs`.
5. Keep hook binding lookup separate from ordinary inspect. Project only the workspace and host pair of eligible online or unknown native sessions. Recheck the projection inside the join transaction before changing presence or claiming reminders.

## Ripple Effects
Changes to task states affect remote polling, A2A replies and cancellation. Native recipients match the working local task ID and participants from `status` with the inbox item and check their worktree through `whoami`.

## Pitfalls
- Set write eligibility only on the local submitted-to-working transition in `runtime-next`. Hide access on inactive profiles in both session list paths.
- A stopped runtime can still have a mailbox. Apply eligibility::check_runtime to direct and follow-up recipients before changing messages. Use eligibility::wake_candidates at both scheduling and claim.
- The `watch` snapshot spans the daemon even with a caller ID. Use participant-scoped queries for inbox and thread views.
- `wait` shares the wake predicate and clears only `pending` before renewal. Scope TEMP polls to host lifetime and waiter token. Exclude saved wait bindings from scheduling and claims.
- An inaccessible host can recover. Keep `unknown` distinct from a confirmed exit.
## Sub-Modules
- [Shared Tasks](./shared-tasks.md) — timeline events, recorded mail, the supervisor, reviews and paged reads
- [Questions](./questions.md) — questions of a working assignment, their single answer and their events
<!-- prospec:auto-end -->
<!-- prospec:user-start -->
<!-- prospec:user-end -->
