---
feature: a2a-interoperability
status: active
last_updated: 2026-12-20
story_count: 6
req_count: 22
---

# A2A interoperability

## Who & Why

**Target users** — Operators, remote clients and local agents.

An agent on another daemon needs a trusted endpoint and a way to track submitted work. Operators choose which peers to connect. Callers can observe results and cancellation without sharing a local database.

## User Stories & Behavior Specifications

### US-001: Publish an authenticated session endpoint [P0]

As a daemon operator, I want to opt into authenticated access to local agents so that trusted clients can discover the Skills I explicitly publish.

#### REQ-A2A-INTEROPERABILITY-001: Listener opt-in

- WHEN neither an explicit listener nor enabled A2A configuration supplies an address, THEN HTTP stays off. WHEN enabled, THEN the CLI address takes precedence over configuration and serving requires a loopback bind and a nonempty printable ASCII `AGENT_TOKEN` without spaces.

#### REQ-A2A-INTEROPERABILITY-002: Session card publication

- WHEN publishing a card, THEN the daemon uses the bound HTTP origin by default. A different advertised base requires an HTTPS origin without credentials, query, fragment or non-root path. The CLI requires `--listen` with `--public-url`.

#### REQ-A2A-INTEROPERABILITY-003: Card and RPC authentication

- WHEN a client calls the card or RPC route without the daemon's exact bearer header, THEN it receives HTTP 401. The credential applies across sessions. An authenticated request with unsupported version 0.3 instead returns an RPC error and leaves the inbox empty.

#### REQ-A2A-INTEROPERABILITY-004: Authenticated card retrieval

- WHEN an authenticated client requests `GET /agents/{id}/.well-known/agent-card.json`, THEN an active local profile advertises the session endpoint, text modes, bearer security, built-in chat and declared Skills. Inferred Skills stay local. Missing or remote profiles yield 404.

### US-002: Manage trusted outbound peers [P0]

As a Mesh operator, I want a local alias for a validated remote interface so that local agents can exchange work without handling the peer's bearer value.

#### REQ-A2A-INTEROPERABILITY-005: Peer registration

- WHEN I run `peer add ID URL`, THEN a root URL expands to `/.well-known/agent-card.json`, while a supplied card path is preserved. Discovery requires a successful response, caps the card at 1 MiB and selects the first valid same-origin JSONRPC 1.0 interface with no nonempty tenant.

#### REQ-A2A-INTEROPERABILITY-006: Outbound endpoint policy

- WHEN fetching a card or contacting an endpoint, THEN the client accepts HTTPS or loopback HTTP, rejects URL credentials, queries and fragments, disables redirects and proxy use, and sets a ten-second timeout. The explicit card size cap applies to discovery.

#### REQ-A2A-INTEROPERABILITY-007: Credential lookup

- WHEN `--token-env` names a credential, THEN the daemon reads an `AGENT_PEER_*_TOKEN` variable and sends a bearer header. Omitting it sends no bearer header. Successful discovery registers the alias, endpoint, card and variable name. Invalid or already active aliases fail.

#### REQ-A2A-INTEROPERABILITY-008: Peer removal

- WHEN I run `peer remove ID`, THEN only an active remote alias without submitted or working tasks addressed to it can be deactivated.

### US-003: Submit one inbound text task [P0]

As an A2A client, I want retries to recover the same task so that a repeated request does not duplicate work in the recipient's inbox.

#### REQ-A2A-INTEROPERABILITY-009: Inbound message validation

- WHEN a client posts `SendMessage` to `/agents/{id}/a2a`, THEN the authenticated path selects the session. The route limits the request body to 131,072 bytes. The handler requires a local destination and a new user request without a task ID, push configuration or non-text parts.

#### REQ-A2A-INTEROPERABILITY-010: Task creation and text limits

- WHEN the first valid request arrives, THEN text parts join with newlines. The message ID must be nonblank and at most 256 bytes. The daemon retains a supplied nonempty context up to 256 bytes or generates one. It stores a submitted inbound task and an `@a2a` delegate message with one local ID. Blank text or text over 65,536 bytes prevents the transaction from committing.

#### REQ-A2A-INTEROPERABILITY-011: Duplicate submission handling

- WHEN the recipient and message ID repeat on an otherwise accepted request, THEN the existing task is returned before inserting any work. Replaying after completion returns the original result even with a different RPC request ID.

### US-004: Observe and cancel inbound work [P0]

As a remote caller, I want either a blocking result or a task handle so that I can follow asynchronous work and withdraw an unfinished request.

#### REQ-A2A-INTEROPERABILITY-012: Immediate and blocking responses

- WHEN `configuration.returnImmediately` is true, THEN the handler returns the current task. Otherwise it checks every 250 ms while submitted or working. A recipient reply completes the task and appears as a text artifact with the task ID and preserved context. If a managed recipient exits with open work, the failed task retains the task and context IDs and returns FAILED without internal diagnostics or a success artifact.

#### REQ-A2A-INTEROPERABILITY-013: Task lookup and cancellation

- WHEN `GetTask` or `CancelTask` names a task, THEN lookup requires the inbound route and the same recipient. Unknown IDs return task-not-found. Canceling open work records cancellation and prevents late completion. Closed work cannot be canceled again. An authorized GetTask after managed exit returns FAILED for the failed inbound task with its original task and context IDs, no diagnostics and no artifact. Completed tasks keep their text artifact.

#### REQ-A2A-INTEROPERABILITY-014: Unsupported operations

- WHEN clients request task listing, streaming, subscriptions, push configuration or an extended card, THEN the handlers report unsupported or unconfigured operations.

### US-005: Exchange work with a peer [P0]

As a local agent, I want to use familiar message and task commands with a peer so that I can track results under my own daemon's ID.

#### REQ-A2A-INTEROPERABILITY-015: Remote access from managed sessions

- WHEN a managed session targets a remote alias directly, THEN it needs remote discovery scope. Manual registrations may address peers directly. Remote aliases cannot act locally, join a broadcast or receive a discussion.

#### REQ-A2A-INTEROPERABILITY-016: Outbound submission

- WHEN a sender uses `send` or `delegate` with an eligible peer, THEN the store commits an outbound task before network exchange. The SDK sends its local ID as the user message ID, requests plain text and immediate return, and requests no history.

#### REQ-A2A-INTEROPERABILITY-017: Direct peer responses

- WHEN a peer returns a direct nonblank text answer within 65,536 bytes, THEN the local task completes. For task responses, the client rejects empty, Unicode-whitespace-only or longer than 256-byte task IDs, preserves all bytes of accepted IDs, extracts artifact text and falls back to status text. Only submitted and working remain open. Input-required and auth-required are recorded without automatic continuation.

#### REQ-A2A-INTEROPERABILITY-018: Terminal task responses

- WHEN a terminal response carries nonblank text within 65,536 bytes, THEN the daemon stores it and generates a linked reply for the original sender. Oversized terminal results mark the task failed. A closed task ignores later updates.

#### REQ-A2A-INTEROPERABILITY-019: Outbound cancellation

- WHEN the sender cancels an open outbound task with a known remote ID, THEN the daemon sends `CancelTask` for that ID and applies the returned state. Missing acknowledgement prevents cancellation. A peer cannot change a previously recorded remote task ID.

### US-006: Recover from interrupted delivery [P0]

As a requester, I want ambiguous delivery and lost contact to remain visible so that I can check with the peer before retrying.

#### REQ-A2A-INTEROPERABILITY-020: Initial exchange failure

- WHEN initial exchange fails, THEN the daemon marks the local task failed and reports unconfirmed delivery with its ID. SDK request errors expose the code instead of a raw response body. After a restart, the daemon also fails unfinished outbound tasks with a missing, blank or over-256-byte remote ID once without replay and advises checking the peer. Open work with valid IDs remains available for polling.

#### REQ-A2A-INTEROPERABILITY-021: Polling acknowledged work

- WHEN an acknowledged task has a nonblank remote ID and is due and open, THEN the background worker polls by remote ID, including after restart. It keeps at most one background job per route and ID. A successful open-state update resets poll failures.

#### REQ-A2A-INTEROPERABILITY-022: Poll failure handling

- WHEN polling fails, THEN the daemon records the error and backs off exponentially up to 60 seconds. The tenth consecutive failure closes the task as failed with remote state unknown.

## Edge Cases

- Whitespace inside a nonblank task ID is significant. Polling and cancellation use the exact ID returned by the peer.
- If a managed agent exits during a blocking request, the caller receives the same failed task as an authorized later lookup.

## Success Criteria

An authenticated text request produces one trackable task. Repeating the same message for the same recipient preserves its identity. A terminal peer answer within the size limit reaches the sender.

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
| 2026-12-20 | fix-delivery-and-upgrade-guards | MODIFIED REQ-A2A-INTEROPERABILITY-012; MODIFIED REQ-A2A-INTEROPERABILITY-013; MODIFIED REQ-A2A-INTEROPERABILITY-017; MODIFIED REQ-A2A-INTEROPERABILITY-020 | REQ-A2A-INTEROPERABILITY-012, REQ-A2A-INTEROPERABILITY-013, REQ-A2A-INTEROPERABILITY-017, REQ-A2A-INTEROPERABILITY-020 |
| 2026-12-20 | a2a-interoperability | Created from archive | REQ-A2A-INTEROPERABILITY-001, REQ-A2A-INTEROPERABILITY-002, REQ-A2A-INTEROPERABILITY-003, REQ-A2A-INTEROPERABILITY-004, REQ-A2A-INTEROPERABILITY-005, REQ-A2A-INTEROPERABILITY-006, REQ-A2A-INTEROPERABILITY-007, REQ-A2A-INTEROPERABILITY-008, REQ-A2A-INTEROPERABILITY-009, REQ-A2A-INTEROPERABILITY-010, REQ-A2A-INTEROPERABILITY-011, REQ-A2A-INTEROPERABILITY-012, REQ-A2A-INTEROPERABILITY-013, REQ-A2A-INTEROPERABILITY-014, REQ-A2A-INTEROPERABILITY-015, REQ-A2A-INTEROPERABILITY-016, REQ-A2A-INTEROPERABILITY-017, REQ-A2A-INTEROPERABILITY-018, REQ-A2A-INTEROPERABILITY-019, REQ-A2A-INTEROPERABILITY-020, REQ-A2A-INTEROPERABILITY-021, REQ-A2A-INTEROPERABILITY-022 |
