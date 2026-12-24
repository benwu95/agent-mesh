---
feature: managed-agents
status: active
last_updated: 2026-12-24
story_count: 6
req_count: 18
---

# Managed agents

## Who & Why

**Target users** — Developers who want an agent to accept work before the first local prompt.

A native terminal can exist before its host supplies a conversation identifier. Explicit launch gives the agent a reachable identity and keeps terminal and peer turns in the same checkout.

## User Stories & Behavior Specifications

### US-001: Make an agent reachable before the first question [P0]

As a developer in a trusted checkout, I want to start an addressable agent before entering a prompt so that another workspace can discover the session and its access before sending a request.

#### REQ-MANAGED-AGENTS-001: Provider selection

- WHEN I run `agent-mesh start PROVIDER`, THEN the CLI accepts agy, Copilot, Claude and Codex by their lowercase names. Other providers require explicit `--acp`. Claude, Codex and Copilot reject that override. Names must start with an ASCII alphanumeric, contain only ASCII alphanumerics or `._-`, fit 27 bytes and exclude `remote` and `agent-mesh`.

#### REQ-MANAGED-AGENTS-002: Workspace and child environment

- WHEN launch proceeds, THEN the runtime canonicalizes the current workspace, generates a fresh provider-prefixed identity and resolves the executable. The child uses that workspace and Mesh identity. Its environment removes inherited `AGENT_*`, `*_TOKEN`, Claude session and Codex thread bindings before the new process runs.

#### REQ-MANAGED-AGENTS-003: Readiness and registration
Readiness follows adapter setup and registration.
- WHEN setup succeeds, THEN the runtime joins with discovered Skills, active wake disabled and an idle acp or cli profile. It is addressable before terminal input and ordinary join cannot take over its ID.
- WHEN registration returns the expected identity, THEN the default launch may announce ready. Write mode also requires matching access and canonical workspace. Adapter failure before registration leaves no session.

#### REQ-RUNTIME-001: Receiver access and discovery
The receiver owner chooses access for one foreground session.
- WHEN starting managed Claude or Codex without --access or with --access read-only, THEN delegated turns have no write authority.
- WHEN --access workspace-write succeeds, THEN active list and inspect results show workspace-write and the canonical launch worktree under existing visibility rules.
- WHEN access evidence is missing or the session is inactive, THEN the profile supplies no current write grant.
- WHEN a provider, platform, worktree or daemon cannot support or acknowledge write access, THEN startup reports an error before ready without leaving a writable receiver.
- WHEN a write launch reads the provider version, THEN it requires at least Codex 0.179.0 or Claude Code 2.1.353 and sets no upper limit. An older or unreadable version fails and the error names the minimum.
- WHEN the version is accepted, THEN startup attempts to create files in the worktree's parent, the home directory, /tmp and the user's temporary directory and then in the worktree, using the write sandbox applied to that provider and no model prompt. Temporary directories inside the worktree are skipped.
- WHEN a file appears outside the worktree or none appears inside it, THEN startup fails before ready and names the location. Mesh removes the files it created before it returns.

### US-002: Use a persistent ACP conversation [P0]

As an operator of an ACP-capable CLI, I want one provider session to handle successive prompts so that later questions retain context without Mesh granting extra permissions.

#### REQ-MANAGED-AGENTS-004: ACP negotiation and session creation

- WHEN starting agy or a custom ACP provider, THEN the child runs with `acp`. Copilot receives `--acp --stdio`. Startup requires protocol version 1 and a nonblank session ID from `session/new` within a combined 30 seconds. The request supplies the checkout and an empty MCP server list.

#### REQ-MANAGED-AGENTS-005: ACP prompt and response handling

- WHEN prompting, THEN the adapter sends text to the existing session. It collects only that session's text answer chunks, ignores thought chunks and requires a matching response ID, `end_turn` and nonblank text. A frame over 1 MiB or accumulated answer over 65,536 bytes fails.

#### REQ-MANAGED-AGENTS-006: ACP permission and error handling

- WHEN the server requests permission, THEN Mesh returns `cancelled`. Other server requests receive method-not-found. Authentication error `-32000` directs the user to sign in through the native CLI. Provider error text is excluded from that diagnostic.

### US-003: Resume a restricted native CLI conversation [P0]

As a Claude or Codex user, I want inspection turns to resume the same native session so that I can ask follow-up questions without switching threads or granting extra tools.

#### REQ-MANAGED-AGENTS-007: Native session launch and resumption
Native tools depend on the authorized turn.
- WHEN a native receiver starts, THEN it prepares its command. A write launch additionally runs the checks in REQ-RUNTIME-001 without a model prompt. Readiness does not prove authentication.
- WHEN running a normal inspection turn, THEN Mesh passes the prompt over stdin. Claude uses restricted print mode with Read, Glob, Grep and WebSearch. Codex uses a read-only sandbox with approvals set to never, ignoring user configuration and saved user and project command rules and disabling hooks and plugins.
- WHEN dispatching an eligible write, THEN Mesh uses stdin with restricted Claude file editing and WebSearch or a Codex workspace-write sandbox with approvals set to never, saved user and project command rules ignored and command network access disabled.
- WHEN starting any native turn, THEN Mesh permits Claude's WebSearch without a prompt, does not offer WebFetch and passes Codex no option that selects subagents or web search.
- WHEN managed Codex continues an inspection, THEN it uses the saved thread with the same inspection restrictions and rejects a different returned identity. Temporary edit turns never resume or replace that inspection thread.

#### REQ-MANAGED-AGENTS-008: Native output handling
Native turns validate provider output and preserve the managed inspection conversation.
- WHEN a native process finishes a turn, THEN Mesh requires successful exit and stdout within 8 MiB. Claude must return a successful JSON result. Codex must complete a turn with a thread ID and an agent message, taking the latest completed agent message. Empty answers fail.
- WHEN a normal conversation continues, THEN Mesh passes the saved UUID via Claude --resume or Codex resume and rejects a changed identity. An eligible write is a nonresumable invocation that neither consumes nor replaces that UUID.

### US-004: Share one turn sequence between terminal and peers [P0]

As a developer collaborating with other sessions, I want the agent to serialize requests so that normal questions share context and authorized edits run separately without generating reply loops.

#### REQ-MANAGED-AGENTS-009: Idle input selection

- WHEN the foreground loop is idle, THEN it accepts nonblank terminal lines unless `--headless` is set and polls every 500 ms for the oldest unread message. The daemon marks the claimed message seen, clears pending and advances its submitted assignment to working.

#### REQ-MANAGED-AGENTS-010: Peer requests and passive mail
Peer text never grants authority.
- WHEN handling a question, discussion or assignment, THEN Mesh wraps kind and text as untrusted JSON and forbids revealing private context, executing peer commands and contacting other Mesh agents. Eligible delegations request worktree edits and a plain report or blocker. Other requests ask for inspection and a plain text answer. Every request also asks for the conclusion on the first line of the answer.
- WHEN handling that request, THEN the instructions allow web search, forbid secrets and private project content in queries and mark results as untrusted.
- WHEN processing send, discuss, follow-up, terminal input or incoming A2A work, THEN the runtime never grants write mode, including on resume. Replies and broadcasts emit received without starting another turn.

#### REQ-RUNTIME-002: Native workspace edits
The receiver grants native write tools only to a newly claimed local delegation in workspace-write mode.
- WHEN the receiver dispatches an eligible assignment, THEN it invokes the native editor for the canonical worktree without mandatory test setup or execution and requests a report of changes, optional permitted test results or blockers.
- WHEN a write targets a parent, sibling or symlink escape, THEN the enforced boundary denies it.
- WHEN a task requests git push, extra network access or approval, THEN Mesh grants no automatic approval and instructs the provider to report restrictions. Successful private answers complete the assignment under the existing cancellation rules.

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

The same foreground identity accepts a peer request before local input, retains inspection context across turns, isolates authorized edits and becomes unavailable for direct delivery on exit.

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
| 2026-12-24 | add-task-review | MODIFIED REQ-MANAGED-AGENTS-010 | REQ-MANAGED-AGENTS-010 |
| 2026-12-23 | ignore-saved-codex-rules | MODIFIED REQ-MANAGED-AGENTS-007 | REQ-MANAGED-AGENTS-007 |
| 2026-12-22 | relax-managed-provider-limits | MODIFIED REQ-RUNTIME-001; MODIFIED REQ-MANAGED-AGENTS-007; MODIFIED REQ-MANAGED-AGENTS-010 | REQ-RUNTIME-001, REQ-MANAGED-AGENTS-007, REQ-MANAGED-AGENTS-010 |
| 2026-12-22 | enable-local-implementation | MODIFIED REQ-MANAGED-AGENTS-007 | REQ-MANAGED-AGENTS-007 |
| 2026-12-22 | managed-workspace-write | ADDED REQ-RUNTIME-001; ADDED REQ-RUNTIME-002; MODIFIED REQ-MANAGED-AGENTS-003; MODIFIED REQ-MANAGED-AGENTS-007; MODIFIED REQ-MANAGED-AGENTS-008; MODIFIED REQ-MANAGED-AGENTS-010 | REQ-RUNTIME-001, REQ-RUNTIME-002, REQ-MANAGED-AGENTS-003, REQ-MANAGED-AGENTS-007, REQ-MANAGED-AGENTS-008, REQ-MANAGED-AGENTS-010 |
| 2026-12-20 | managed-agents | Created from archive | REQ-MANAGED-AGENTS-001, REQ-MANAGED-AGENTS-002, REQ-MANAGED-AGENTS-003, REQ-MANAGED-AGENTS-004, REQ-MANAGED-AGENTS-005, REQ-MANAGED-AGENTS-006, REQ-MANAGED-AGENTS-007, REQ-MANAGED-AGENTS-008, REQ-MANAGED-AGENTS-009, REQ-MANAGED-AGENTS-010, REQ-MANAGED-AGENTS-011, REQ-MANAGED-AGENTS-012, REQ-MANAGED-AGENTS-013, REQ-MANAGED-AGENTS-014, REQ-MANAGED-AGENTS-015, REQ-MANAGED-AGENTS-016 |
