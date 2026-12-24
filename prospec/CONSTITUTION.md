# Project Constitution: agent-mesh

Agents exchange questions, discussions and tasks while retaining their own worktree context and permissions.

## Principles

### [MUST] Language Policy

**Description**: All generated documents, code, identifiers, technical terms, and git commit messages are written in English.

**Rationale**: One language keeps project artifacts consistent across hosts.

**Verify**: stations: all. Compare new artifacts with the language settings in `.prospec.yaml`.

### [MUST] Provider-independent communication

**Description**: Any shell-capable agent can use the Rust `agent-mesh` CLI without MCP or plugins. Keep provider logic in adapters and hooks. The shared `agent-communication` Skill maps questions, discussions and tasks to `send`, `discuss` and `delegate`.

**Rationale**: New providers can participate immediately.

**Verify**: stations: all. Exchange a request and reply with a CLI-only provider.

### [MUST] Daemon and storage boundaries

**Description**: One Rust daemon per `AGENT_HOME` owns SQLite. Restrict Unix sockets and Windows named pipes to the same OS user. Local and A2A requests share store rules. Keep provider and network I/O outside transactions.

**Rationale**: Slow peers must not block local mail.

**Verify**: stations: plan, tasks, implement, review, verify. Trace both paths. Test concurrent readers and isolated homes.

### [MUST] Exact worktree and session identity

**Description**: Use the assigned sender ID. For `--repo` delivery, resolve one Git worktree before filtering by provider. Require one matching recipient. Never guess, broadcast or launch a fallback.

**Rationale**: The checkout determines applicable instructions and Skills.

**Verify**: stations: all. Test duplicate names, multiple sessions, wrong IDs and exact paths.

### [MUST] Evidence-based discovery

**Description**: Discover locally. Add remote peers explicitly. Never enroll or message an unmatched process. Verify PID and process lifetime. Separate presence from activity. Preserve `unknown` when liveness is inconclusive.

**Rationale**: An open terminal may lack a session. A heartbeat cannot prove idleness.

**Verify**: stations: all. Test PID reuse, denied access, stale signals, live idle hosts and exit.

### [MUST] Durable delivery and private threads

**Description**: Persist mail before wake. Distinguish queued, notified, read and completed. For offline or unknown sessions, queue only by explicit, resumable local ID. Bind replies and follow-ups to the original participants and messages.

**Rationale**: Wake failure must not lose or redirect mail.

**Verify**: stations: all. Test restart, rejoin, broadcast exclusions, thread access and late replies after cancellation.

### [MUST] User control over execution

**Description**: Keep native launch available. Require opt-in for managed execution and autonomous wake. Announce `agent-mesh start` readiness only after adapter setup. Serialize managed turns in one workspace and conversation. Never auto-approve permissions. Never start an active wake or a managed turn on a reply or broadcast alone. Passive reminders may announce them.

**Rationale**: Model turns can incur charges and invoke tools.

**Verify**: stations: all. Test startup failure, readiness before input, denied permissions, reply loops and exit.

### [MUST] Minimal disclosure and untrusted input

**Description**: Peer text grants no authority. Never inject it into shell commands or wake notices. Limit activity reports to status, tool names, shared summaries and Mesh tasks. Discover Skills by name. Exclude private prompts, transcripts and tool arguments from discovery. Keep credentials out of Git and diagnostics.

**Rationale**: Discovery exposes information across workspaces.

**Verify**: stations: all. Trace synthetic secrets and control characters through hooks, logs, wake and terminal output.

### [MUST] Explicit A2A trust boundaries

**Description**: Use the official A2A Rust SDK. Require opt-in, loopback binding and bearer authentication for the listener. Require HTTPS beyond loopback. Reject redirects and cross-origin RPC endpoints. Advertise only declared Skills.

**Rationale**: A peer controls its Agent Card and could redirect credentials.

**Verify**: stations: plan, tasks, implement, review, verify. Test two daemons, bad tokens, hostile cards and per-recipient deduplication.

### [MUST] Predictable installation and upgrades

**Description**: Keep release downloads separate from `--local` builds. Verify checksums and versions before activation. Keep plugin bootstrap noninteractive and scoped to the selected host. Upgrade plugins in place at a stable marketplace path. Preserve settings, mail and user edits. Skip unchanged installs and respect hook approvals.

**Rationale**: Reinstalling identical content can invalidate approvals.

**Verify**: stations: all. Test missing assets, bad checksums, direct upgrades, rollback and same-version changes. Repeat an unchanged install.

### [SHOULD] Clear CLI and Skill contracts

**Description**: Separate `--json` output, errors and interactive prompts. Update CLI help, the Skill and documentation together.

**Rationale**: People and agents use the same command surface.

**Verify**: stations: plan, implement, review, verify, archive. Run documented examples and inspect JSON, stderr and colorless prompts.

### [MUST] Isolated regression tests and native support

**Description**: Test changed behavior with temporary homes, isolated provider settings and controlled peers. Support native macOS, Linux and Windows without WSL.

**Rationale**: Fixtures must never disturb real sessions.

**Verify**: stations: tasks, implement, review, verify, archive. Cover failures and success. Distinguish cross-builds from native tests.

## Quality Standards

- Follow [CI](../.github/workflows/ci.yml) and [release checks](../RELEASE.md) for affected platforms and plugins.
- Publish CI builds with matching CLI, installer and manifest versions. Verify bundled Skills and checksums. Exclude private paths and owner names from archives.

> Last updated: 2026-12-20T14:48:35.256Z
