---
feature: session-discovery
status: active
last_updated: 2026-12-24
story_count: 6
req_count: 17
---

# Session discovery

## Who & Why

**Target users** — Coding agents and local operators.

An open terminal, a registered address and current activity are different signals. Discovery lets a caller identify possible collaborators and decide whether to wait, send or inspect the history.

## User Stories & Behavior Specifications

### US-001: Maintain a stable identity [P0]

As a coding agent, I want to register an address or resume a conversation so that I can receive work under the correct identity.

#### REQ-SESSION-DISCOVERY-001: Manual registration

- WHEN a caller uses `register` with an available ID, THEN the profile is `registered` with its canonical workspace. A duplicate active ID, the reserved provider `remote` or an invalid ID is rejected. IDs start with an ASCII letter or digit, contain only ASCII letters, digits, dots, underscores or hyphens and fit in 64 bytes.

#### REQ-SESSION-DISCOVERY-002: Native session joins

- WHEN a native session joins with a provider and session key, THEN its ID is `PROVIDER-SESSION` and its status is `online`. Rejoining the same non-runtime identity in the same canonical directory succeeds. A conflicting provider, session, workspace or runtime binding fails.

#### REQ-SESSION-DISCOVERY-003: Caller identity

- WHEN `whoami` uses a valid local identity, THEN it returns that profile. A missing identity or a remote peer cannot act locally. A joined session without a foreground runtime can leave and rejoin with the same binding and inbox. A retired foreground runtime ID cannot be rejoined. Manual registrations use `unregister`, which rejects unfinished incoming tasks.

### US-002: Separate active discovery from history [P0]

As a developer, I want to search previous sessions across workspaces so that an inactive collaborator remains identifiable.

#### REQ-SESSION-DISCOVERY-004: Active profile visibility

- WHEN no caller identity limits ordinary `list`, THEN it shows active sessions and registered peers. With a caller, visibility allows matching local workspaces, pairs of unmanaged profiles and the destinations admitted by the configured local or remote scope. Ordinary `inspect` rejects profiles outside that scope.

#### REQ-SESSION-DISCOVERY-005: Local history filters

- WHEN `list --all` requests local history, THEN results include active and inactive local profiles across workspaces, excluding remote peers. The `--offline` and `--unknown` views isolate their respective states. Inactive profiles retain identity and time evidence but omit current activity, summary and tool fields.

#### REQ-SESSION-DISCOVERY-006: Provider and activity filters

- WHEN filtering by provider, THEN the match is exact. An activity filter excludes inactive and remote rows. Activity `unknown` is distinct from presence `unknown`.

#### REQ-SESSION-DISCOVERY-017: Observe recent native waits

The waiting boolean reports a recent poll for the current binding independently of monitor.

- WHEN list or inspect returns a session, including repository selections, THEN waiting is true only for an active native binding with a recent outstanding wait. Historical inactive entries report false.
- WHEN a wait claims mail, THEN its own signal clears. A killed wait expires within six seconds of its last poll. Another current waiter keeps the signal true. Restart resets the signal until the next valid poll.

### US-003: Distinguish quiet, uncertain and ended sessions [P0]

As a session owner, I want an idle terminal to remain reachable while its host can be verified so that silence alone does not end the session.

#### REQ-SESSION-DISCOVERY-007: Presence renewal

- WHEN a managed session joins or a normal identity-bearing operation refreshes it, THEN the configured timeout starts from the signal time, preserving subsecond precision. With default settings the timeout is 1,800 seconds. Disabling automatic cleanup removes this deadline.

#### REQ-SESSION-DISCOVERY-008: Expired session probes

- WHEN the daemon probes an expired session with an exclusive live host, THEN the session stays active with activity `away` and stale summary and tool fields cleared. An unverifiable, shared or absent host binding without proof of exit yields `unknown` after expiry.

#### REQ-SESSION-DISCOVERY-009: Host exit and identity changes

- WHEN the host exits or its lifetime token changes, THEN the matching binding becomes offline. A stale probe cannot overwrite a newer binding. A heartbeat can recover an uncertain session but cannot reverse an explicit leave.

### US-004: Inspect public work signals and Skills [P0]

As a collaborator, I want to distinguish reported activity, work assignments and capability hints so that I can choose whom to ask.

#### REQ-SESSION-DISCOVERY-010: Public activity updates

- WHEN a caller reports `working`, `idle` or `unknown`, THEN the profile records the source and time separately from presence. Only `working` accepts a nonblank summary of at most 160 characters without control characters. A plain heartbeat carries no new work claim.

#### REQ-SESSION-DISCOVERY-011: Tool activity

- WHEN a working hook supplies a tool name, THEN an existing public summary can remain visible without the private prompt or tool arguments. Working local and inbound assignments appear separately with up to 160 characters of text. Peeking does not add them. Completion or cancellation removes them.

#### REQ-SESSION-DISCOVERY-012: Skill discovery

- WHEN a client registers or joins, THEN it collects up to 512 unique local Skill names from applicable project, user and enabled provider sources. Automatic joins preserve explicit declarations. The exact `--skill` filter accepts either list.

### US-005: Locate terminals without enrolling them [P0]

As a local operator, I want to see potential unjoined hosts so that I can distinguish a running CLI from a reachable session.

#### REQ-SESSION-DISCOVERY-013: Process candidates

- WHEN `discover` runs, THEN the daemon supplies active local provider and PID bindings. The client compares these with same-user process observations and reports unmatched candidates separately. Matching the PID alone is insufficient.

#### REQ-SESSION-DISCOVERY-014: Repository filtering

- WHEN a repository filter is supplied, THEN a candidate needs a known working directory resolving to the requested Git root or exact basename. Missing cwd evidence cannot satisfy the filter. The client exposes a candidate with status `unmatched` without issuing a join.

### US-006: Monitor the local daemon [P0]

As the operating system account owner, I want a live dashboard so that I can inspect work across the local Mesh.

#### REQ-SESSION-DISCOVERY-015: Operator snapshot

- WHEN the user runs `watch --once`, THEN the snapshot includes all active profiles, up to 25 recent messages and 10 recent tasks for that daemon. This operator view bypasses caller scoping, even with an ID. It is not a private per-session inbox.

#### REQ-SESSION-DISCOVERY-016: Continuous display

- WHEN watching continuously, THEN the client waits one second between snapshots. JSON preserves the snapshot. The text dashboard shows every active profile and at most six rows each for tasks and messages, replacing control characters in displayed strings.

## Edge Cases

- The operator snapshot spans all recent messages and tasks in the daemon within the stated limits, even when a caller ID is present.

## Success Criteria

Operators can distinguish active, inactive and unmatched entries. A host observation for an old binding cannot retire a replacement session.

## Maintenance Rules

1. **Replace-in-Place**: MODIFIED User Stories and REQs directly replace existing versions
2. **Functional Grouping**: New requirements insert under the corresponding User Story
3. **No Inline Provenance**: Historical attribution only in Change History table
4. **Deprecation over Deletion**: Removed requirements move to Deprecated section

## Deprecated Requirements

_(None)_

## Change History

| Date | Change | Impact | Stories/REQs |
|------|--------|--------|-------------|
| 2026-12-24 | add-native-wait | ADDED REQ-SESSION-DISCOVERY-017 | REQ-SESSION-DISCOVERY-017 |
| 2026-12-20 | session-discovery | Created from archive | REQ-SESSION-DISCOVERY-001, REQ-SESSION-DISCOVERY-002, REQ-SESSION-DISCOVERY-003, REQ-SESSION-DISCOVERY-004, REQ-SESSION-DISCOVERY-005, REQ-SESSION-DISCOVERY-006, REQ-SESSION-DISCOVERY-007, REQ-SESSION-DISCOVERY-008, REQ-SESSION-DISCOVERY-009, REQ-SESSION-DISCOVERY-010, REQ-SESSION-DISCOVERY-011, REQ-SESSION-DISCOVERY-012, REQ-SESSION-DISCOVERY-013, REQ-SESSION-DISCOVERY-014, REQ-SESSION-DISCOVERY-015, REQ-SESSION-DISCOVERY-016 |
