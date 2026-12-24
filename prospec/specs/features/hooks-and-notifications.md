---
feature: hooks-and-notifications
status: active
last_updated: 2026-12-24
story_count: 5
req_count: 17
---

# Native hooks and notifications

## Who & Why

**Target users** — Developers using native agent sessions.

A conversation can receive work while its terminal is idle. Host events bind the conversation to a Mesh identity. A reminder can direct it to its inbox without disclosing the message in the wake command.

## User Stories & Behavior Specifications

### US-001: Bind a host conversation to its own Mesh identity [P0]

As a developer using a native coding CLI, I want its hooks to identify my current conversation so that the agent can address its own inbox from the right workspace.

#### REQ-HOOKS-AND-NOTIFICATIONS-001: Native event bindings

- WHEN native integrations are loaded, THEN the Claude and Codex manifests register start, prompt, tool, stop and end commands. The agy integration maps SessionStart, PreInvocation, PreToolUse and Stop without an end hook. The launcher forwards the host arguments to the CLI.

#### REQ-HOOKS-AND-NOTIFICATIONS-002: Registration exclusions

- WHEN automatic registration is disabled, the process already has AGENT_ID or AGENT_MESH_WAKE, or input identifies a nested conversation or subagent, THEN the hook returns an empty JSON object without joining.

#### REQ-HOOKS-AND-NOTIFICATIONS-003: Conversation identity
Native conversations retain their launch workspace when continuity is established.

- WHEN start or prompt reaches the hook, THEN it requires `session_id` for Claude or Codex, `conversationId` for agy and an absolute workspace from `cwd` or the first workspace path. An empty terminal alone supplies no identity. The join includes available host evidence and discovered Skills. Refreshing the same binding preserves declared Skills and rejects reuse across workspaces.
- WHEN a native Claude prompt or compact start matches an online or unknown native binding by session ID and either the canonical launch project or both host PID and lifetime, THEN it retains that identity and discovers Skills in the launch workspace even if the current directory differs.
- WHEN a prompt resumes such an unknown binding, THEN it reports working and delivers any pending reminder once without marking mail read.
- WHEN the daemon is stopped and on-demand startup is allowed, THEN the hook starts it before resolving the continuing workspace. Disabled startup stays disabled.
- WHEN evidence fails to establish continuity, THEN ordinary workspace checks reject conflicting reuse. At refresh, reject a resolved binding that is no longer eligible or whose workspace, host PID or host lifetime differs from the lookup. Rejection leaves the binding and pending reminders untouched.

#### REQ-HOOKS-AND-NOTIFICATIONS-004: Post-join checks

Post-join output can include a background wait request.

- WHEN a join succeeds, THEN the hook checks the returned provider-session ID. Start, every Codex prompt and any pending reminder supply the assigned `--as` identity. Claude and Codex receive additional context and agy receives injected system text. A quiet prompt without a launch request emits an empty object.
- WHEN opted-in native agy start or prompt joins with a verified host and the daemon reports no current waiter, THEN the hook includes the launch request from REQ-HOOKS-AND-NOTIFICATIONS-017. A current waiter suppresses that request.

### US-002: Signal turn activity without forwarding private input [P0]

As a native agent user, I want hooks to report turn transitions so that my peers can see work in progress without seeing my prompts or tool arguments.

#### REQ-HOOKS-AND-NOTIFICATIONS-005: Turn activity reporting

- WHEN a start or prompt joins, THEN start reports idle and prompt reports working. A tool event reports working through a heartbeat and retains the public summary. Only a nonempty ASCII tool name of at most 128 bytes containing letters, digits or `._:-` is retained. Tool arguments and prompt text stay outside this report.

#### REQ-HOOKS-AND-NOTIFICATIONS-006: Stop events

Stop retains activity reporting and allows one opt-in continuation.

- WHEN stop fires, THEN the session reports idle and clears the turn summary and tool. End requests leave. Tool, stop and end limit the RPC attempt to one second. Only end can request daemon startup among these three.
- WHEN opted-in native agy reports a fully idle NO_TOOL_CALL Stop with continuationActive false and a successful matching host heartbeat reports no waiter, THEN the hook requests one continuation with the background wait instruction. Otherwise tool, stop and end emit an empty object, including on failure, cancellation or a continuation.

### US-003: Receive a reminder on the intended conversation [P0]

As a developer with multiple sessions open, I want to choose how each session receives notices so that a pending request reaches the intended conversation without silently starting a new model turn.

#### REQ-HOOKS-AND-NOTIFICATIONS-007: Default notification mode

- WHEN no provider override applies, THEN the default notify mode queues a fixed message on the original Codex thread, enables the Claude monitor and leaves agy passive. Passive mode suppresses active wake. Autonomous mode selects the Claude or agy print command while Codex still queues. Configured adapters take precedence.

#### REQ-HOOKS-AND-NOTIFICATIONS-008: Pending mail reminders

- WHEN a notification-enabled hook joins with wake disabled or rejoins a previously inactive recipient, THEN it claims pending unread reminders once and leaves the messages unread. Only a positive claim adds the fixed inbox instruction, which omits the message body. If the daemon omits the join result flag, the hook queries notice separately.

#### REQ-HOOKS-AND-NOTIFICATIONS-009: Claude monitor behavior

- WHEN the Claude monitor runs, THEN it requires a nonempty CLAUDE_CODE_SESSION_ID and skips Mesh child processes. It polls only the bound identity without starting the daemon, prints a notice for a positive count and exits if disabled. It retries initial failures briefly and exits on failure after attachment. A prompt can still claim an outstanding passive reminder.

#### REQ-HOOKS-AND-NOTIFICATIONS-016: Wait for actionable mail

A native session can run `agent-mesh wait --as ID` as a background command. The host controls resumption and tool approvals.

- WHEN a matching native host waits without a pending unread request of a kind listed in REQ-HOOKS-AND-NOTIFICATIONS-014, THEN wait blocks, including on replies or broadcasts alone.
- WHEN wait claims eligible reminders, THEN it clears only those pending flags, leaves messages unread, prints one fixed inbox notice without bodies and exits successfully. JSON mode returns one object with a notice string. A following prompt or wait cannot claim the same reminders again. Unclaimed passive reminders remain available.
- WHEN the daemon becomes unavailable, THEN wait silently retries without launching a daemon and resumes after restart. An unsupported operation reports the need to upgrade both CLI and daemon.
- WHEN the host disappears, its PID or lifetime fails to match the caller's ancestor or the native binding is lost, THEN wait ends without claiming mail for a different host. Wait polls do not refresh presence.

### US-004: Configure and constrain wake destinations [P0]

As an operator integrating a CLI or service, I want to bind a trusted wake adapter so that existing registrations keep their selected adapter source and name when configuration changes.

#### REQ-HOOKS-AND-NOTIFICATIONS-010: Wake adapter selection

- WHEN a registration selects a wake adapter, THEN explicit none disables it. A configured name wins over a same-named preset. Unknown names are rejected. An omitted selection uses a matching configured provider or none. A stored `config:` reference fails if removed. Passive and Claude monitor bindings resolve to no active wake.

#### REQ-HOOKS-AND-NOTIFICATIONS-011: Command invocation

- WHEN a command adapter runs, THEN each configured argument yields one argument after substitution. It can contain multiple placeholders or none. For commands, a target is required exactly when the template includes the session placeholder. Validation removes agent ID, session ID and notification placeholders in that order and rejects remaining braces or NUL bytes. It accepts executable names or absolute paths and timeouts from 1 to 3,600 seconds. The child runs in the target workspace with inherited `AGENT_*` and `*_TOKEN` variables removed and explicit Mesh home, identity and wake marker set.

#### REQ-HOOKS-AND-NOTIFICATIONS-012: tmux pane selection

- WHEN a tmux binding targets a numeric pane, THEN the adapter guards against pane mode, a dead pane or an unexpected foreground command. It requires the delivery acknowledgement after sending literal notice text and Enter. Invalid targets fail validation.

#### REQ-HOOKS-AND-NOTIFICATIONS-013: Webhook delivery

- WHEN a webhook fires, THEN it posts the agent ID, optional session ID and fixed notice. The daemon restricts HTTP to loopback, rejects embedded credentials, queries and fragments, disables redirects and resolves optional bearer credentials from an `AGENT_WAKE_*_TOKEN` variable. Non-success HTTP status fails the wake.

#### REQ-HOOKS-AND-NOTIFICATIONS-017: Configure background waiting

Native agy supports an explicit provider override for background waiting.

- WHEN `[providers.agy]` selects `wake = "wait"`, THEN automatic joins use no daemon-launched wake or Monitor. The adapter accepts no target. Other providers cannot configure this adapter. Existing configuration, Claude Monitor and passive notice behavior stay unchanged.
- WHEN a hook requests a wait, THEN it asks for one background command `agent-mesh wait --as ID` without shell expansion. It leaves tool approval to the host.
- WHEN operators consult CLI help, the communication Skill and bilingual sessions, configuration and CLI reference guides, THEN guidance covers setup on PATH, repeated approvals when required without prior permission, /permissions in agy and possible extra turn costs. Mesh never generates or recommends permission rules.

### US-005: Recover unread mail after a wake failure [P0]

As a recipient, I want notification failure to remain visible separately from message consumption so that I can recover my mail manually.

#### REQ-HOOKS-AND-NOTIFICATIONS-014: Wake claims
An active wake is scheduled and claimed only for work that asks its recipient to act.

- WHEN scheduling or claiming an active wake, THEN the daemon requires an active local binding with wake enabled and a pending unread send, discuss, delegate or question at both checks. It allows one job per identity, rechecks the binding at claim and coalesces notices without marking messages read. Replies and broadcasts alone cannot authorize either step, even after cancellation, and neither can a question that was answered, withdrawn or closed with its assignment under REQ-TASK-DELEGATION-025 and REQ-TASK-DELEGATION-026. Passive hooks and inbox access remain available. A recipient that went inactive before claim keeps its pending mail.

#### REQ-HOOKS-AND-NOTIFICATIONS-015: Recovery after a failed wake

- WHEN a claimed wake times out or fails, THEN the daemon records the error for inspection. It does not automatically retry that batch. The recipient can still read the inbox. A successful wake clears the error and does not prove consumption.

## Edge Cases

- Canceling the only actionable request before claim prevents an active wake even when replies or broadcasts are still pending.
- A stored adapter binding retains its source and name. Restarting the daemon can change the destination associated with that name.

## Success Criteria

A qualifying hook claims a pending reminder once without consuming the message. The recipient can still retrieve mail if a wake attempt fails.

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
| 2026-12-24 | add-native-wait | ADDED REQ-HOOKS-AND-NOTIFICATIONS-016; ADDED REQ-HOOKS-AND-NOTIFICATIONS-017; MODIFIED REQ-HOOKS-AND-NOTIFICATIONS-004; MODIFIED REQ-HOOKS-AND-NOTIFICATIONS-006 | REQ-HOOKS-AND-NOTIFICATIONS-016, REQ-HOOKS-AND-NOTIFICATIONS-017, REQ-HOOKS-AND-NOTIFICATIONS-004, REQ-HOOKS-AND-NOTIFICATIONS-006 |
| 2026-12-24 | add-assignment-questions | MODIFIED REQ-HOOKS-AND-NOTIFICATIONS-014 | REQ-HOOKS-AND-NOTIFICATIONS-014 |
| 2026-12-21 | preserve-claude-workspace | MODIFIED REQ-HOOKS-AND-NOTIFICATIONS-003 | REQ-HOOKS-AND-NOTIFICATIONS-003 |
| 2026-12-20 | fix-delivery-and-upgrade-guards | MODIFIED REQ-HOOKS-AND-NOTIFICATIONS-014 | REQ-HOOKS-AND-NOTIFICATIONS-014 |
| 2026-12-20 | hooks-and-notifications | Created from archive | REQ-HOOKS-AND-NOTIFICATIONS-001, REQ-HOOKS-AND-NOTIFICATIONS-002, REQ-HOOKS-AND-NOTIFICATIONS-003, REQ-HOOKS-AND-NOTIFICATIONS-004, REQ-HOOKS-AND-NOTIFICATIONS-005, REQ-HOOKS-AND-NOTIFICATIONS-006, REQ-HOOKS-AND-NOTIFICATIONS-007, REQ-HOOKS-AND-NOTIFICATIONS-008, REQ-HOOKS-AND-NOTIFICATIONS-009, REQ-HOOKS-AND-NOTIFICATIONS-010, REQ-HOOKS-AND-NOTIFICATIONS-011, REQ-HOOKS-AND-NOTIFICATIONS-012, REQ-HOOKS-AND-NOTIFICATIONS-013, REQ-HOOKS-AND-NOTIFICATIONS-014, REQ-HOOKS-AND-NOTIFICATIONS-015 |
