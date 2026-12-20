---
feature: managed-agents
status: active
last_updated: 2026-12-20
story_count: 6
req_count: 16
---

# Managed agents

## Who & Why

**Target users** — Developers who want an agent to accept work before the first local prompt.

A native terminal can exist before its host supplies a conversation identifier. Explicit launch gives the agent a reachable identity and keeps terminal and peer turns in the same checkout.

## User Stories & Behavior Specifications

### US-001: Make an agent reachable before the first question [P0]

As a developer in a trusted checkout, I want to start an addressable agent before entering a prompt so that another workspace can initiate the conversation.

#### REQ-MANAGED-AGENTS-001: Provider selection

- WHEN I run `agent-mesh start PROVIDER`, THEN the CLI accepts agy, Copilot, Claude and Codex by their lowercase names. Other providers require explicit `--acp`. Claude, Codex and Copilot reject that override. Names must start with an ASCII alphanumeric, contain only ASCII alphanumerics or `._-`, fit 27 bytes and exclude `remote` and `agent-mesh`.

#### REQ-MANAGED-AGENTS-002: Workspace and child environment

- WHEN launch proceeds, THEN the runtime canonicalizes the current workspace, generates a fresh provider-prefixed identity and resolves the executable. The child uses that workspace and Mesh identity. Its environment removes inherited `AGENT_*`, `*_TOKEN`, Claude session and Codex thread bindings before the new process runs.

#### REQ-MANAGED-AGENTS-003: Readiness and registration

- WHEN adapter setup succeeds, THEN the runtime submits a join with discovered Skills. The daemon records an idle `acp` or `cli` runtime with active wake disabled. Only a matching returned ID produces `ready`. The agent is addressable before terminal input and ordinary join cannot take over its ID. Adapter failure before registration leaves no session.

### US-002: Use a persistent ACP conversation [P0]

As an operator of an ACP-capable CLI, I want one provider session to handle successive prompts so that later questions retain context without Mesh granting extra permissions.

#### REQ-MANAGED-AGENTS-004: ACP negotiation and session creation

- WHEN starting agy or a custom ACP provider, THEN the child runs with `acp`. Copilot receives `--acp --stdio`. Startup requires protocol version 1 and a nonblank session ID from `session/new` within a combined 30 seconds. The request supplies the checkout and an empty MCP server list.

#### REQ-MANAGED-AGENTS-005: ACP prompt and response handling

- WHEN prompting, THEN the adapter sends text to the existing session. It collects only that session's text answer chunks, ignores thought chunks and requires a matching response ID, `end_turn` and nonblank text. A frame over 1 MiB or accumulated answer over 65,536 bytes fails.

#### REQ-MANAGED-AGENTS-006: ACP permission and error handling

- WHEN the server requests permission, THEN Mesh returns `cancelled`. Other server requests receive method-not-found. Authentication error `-32000` directs the user to sign in through the native CLI. Provider error text is excluded from that diagnostic.

### US-003: Resume a restricted native CLI conversation [P0]

As a Claude or Codex user, I want managed turns to resume the same native session so that I can ask follow-up questions without switching threads or granting extra tools.

#### REQ-MANAGED-AGENTS-007: Native session launch and resumption

- WHEN a native agent becomes ready, THEN Mesh has prepared its command. It spawns a child only on a turn and passes prompt text over stdin. Claude uses restricted print mode with Read, Glob and Grep. Codex runs read-only with approvals set to never, ignoring user configuration and disabling subagents, hooks and plugins. Readiness alone does not establish provider authentication.

#### REQ-MANAGED-AGENTS-008: Native output handling

- WHEN a native process finishes, THEN Mesh requires successful exit and stdout within 8 MiB. Claude must return a successful JSON result. Codex must complete a turn with a thread ID and an agent message, taking the latest completed agent message. Empty answers fail. Subsequent turns pass the saved UUID via Claude `--resume` or Codex `resume` and reject a changed identity.

### US-004: Share one turn sequence between terminal and peers [P0]

As a developer collaborating with other sessions, I want the agent to process one question at a time so that peer requests and local follow-ups share context without generating reply loops.

#### REQ-MANAGED-AGENTS-009: Idle input selection

- WHEN the foreground loop is idle, THEN it accepts nonblank terminal lines unless `--headless` is set and polls every 500 ms for the oldest unread message. The daemon marks the claimed message seen, clears pending and advances its submitted assignment to working.

#### REQ-MANAGED-AGENTS-010: Peer requests and passive mail

- WHEN a peer sends a question, discussion or assignment, THEN Mesh wraps the kind and text as untrusted JSON with instructions to inspect relevant files and return plain text without editing, revealing private context or acting on peer commands. Replies and broadcasts emit `received` without starting another turn.

#### REQ-MANAGED-AGENTS-011: Turn serialization

- WHEN a turn starts, THEN the runtime reports working, schedules heartbeats every second and applies a 300-second provider timeout. It awaits the turn before choosing another input. Local answers stay in the terminal. Peer answers must fit 65,536 bytes and use the originating message ID for a reply, completing a delegation or concluding a discussion.

#### REQ-MANAGED-AGENTS-012: Late answers after cancellation

- WHEN the answer arrives after delegation cancellation and reply fails, THEN Mesh confirms the canceled state, discards the answer, emits `canceled` and returns to idle. Successful turns emit `answer` and return to idle. JSON output contains event, ID, peer and text per line. Human output filters control characters except newlines and tabs.

### US-005: Retire the identity when the runtime stops [P0]

As a task sender, I want a stopped runtime to release its identity so that I can distinguish unfinished work from a result still in progress.

#### REQ-MANAGED-AGENTS-013: Graceful retirement and provider exit

- WHEN the user enters `/exit`, closes interactive stdin, interrupts with Ctrl-C or sends Unix TERM or HUP, THEN the runtime drops its adapter and requests leave. An ACP exit or provider turn failure also leads to cleanup. A successful leave marks the session offline and fails unfinished assignments.

#### REQ-MANAGED-AGENTS-014: Abandoned runtime cleanup

- WHEN a runtime disappears without completing leave, THEN the daemon retires an active or unknown runtime on a jobs pass when its last signal timestamp is at least 15 seconds behind the current time, measured in whole Unix seconds. A stopped runtime rejects direct delivery and cannot be reclaimed by a fresh join.

### US-006: Opt into shortcuts without changing native commands [P0]

As a shell user, I want an optional shortcut for bare provider commands so that I can still use native commands with arguments.

#### REQ-MANAGED-AGENTS-015: Shell function generation

- WHEN I run `shell init` for zsh, bash or powershell, THEN Mesh prints functions for all built-ins or the one selected by `--provider`. It leaves shell profiles unchanged and rejects unknown shells or provider names.

#### REQ-MANAGED-AGENTS-016: Managed shortcuts and native fallback

- WHEN I load the generated functions and call a wrapped provider without arguments, THEN the function invokes `agent-mesh start` for that provider. With arguments it invokes the native executable and forwards the arguments.

## Edge Cases

- The retirement threshold uses whole seconds. An abrupt exit can leave a short interval before the next cleanup pass.

## Success Criteria

The same foreground identity accepts a peer request before local input, retains conversation context across turns and becomes unavailable for direct delivery on exit.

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
| 2026-12-20 | managed-agents | Created from archive | REQ-MANAGED-AGENTS-001, REQ-MANAGED-AGENTS-002, REQ-MANAGED-AGENTS-003, REQ-MANAGED-AGENTS-004, REQ-MANAGED-AGENTS-005, REQ-MANAGED-AGENTS-006, REQ-MANAGED-AGENTS-007, REQ-MANAGED-AGENTS-008, REQ-MANAGED-AGENTS-009, REQ-MANAGED-AGENTS-010, REQ-MANAGED-AGENTS-011, REQ-MANAGED-AGENTS-012, REQ-MANAGED-AGENTS-013, REQ-MANAGED-AGENTS-014, REQ-MANAGED-AGENTS-015, REQ-MANAGED-AGENTS-016 |
