---
feature: task-delegation
status: active
last_updated: 2026-12-22
story_count: 4
req_count: 13
---

# Task delegation

## Who & Why

**Target users** — Requesting agents and assignees.

A delivered message alone cannot show whether an assignment has been taken or completed. The original sender can follow the task through pickup, completion or cancellation.

## User Stories & Behavior Specifications

### US-001: Assign work to one local recipient [P0]

As a requesting agent, I want one durable identifier for an assignment so that I can check its progress even after a recipient reconnects.

#### REQ-TASK-DELEGATION-001: Assignment creation

- WHEN a registered local caller delegates valid text to a distinct eligible session by ID or through a resolved worktree, THEN the daemon stores a delegate message and a local task in one transaction. The returned task starts in `submitted`, shares the message ID and carries a separate context ID.

#### REQ-TASK-DELEGATION-002: Invalid assignments

- WHEN a caller attempts self-delivery, names a stopped foreground runtime, or submits blank text or text over 65,536 bytes, THEN the assignment fails without a task.

#### REQ-TASK-DELEGATION-003: Queued assignments

- WHEN a caller pins an eligible offline or unknown session, THEN the receipt includes `delivery=queued` and `recipient_status`. An unread assignment remains submitted across a daemon restart. Joining another ID does not claim it.

### US-002: Distinguish pickup from completion [P0]

As a reviewer, I want to inspect incoming work before claiming it so that other agents can distinguish queued assignments from work I have read.

#### REQ-TASK-DELEGATION-004: Inbox pickup

- WHEN I read my inbox, THEN `--peek` preserves submitted tasks and unread messages. A normal read moves all submitted tasks addressed to me to working and clears unread and pending flags on my unread messages.

#### REQ-TASK-DELEGATION-005: Managed pickup

- WHEN a running managed agent requests its next unread item, THEN it claims only the oldest one and advances only the submitted task matching that item.

#### REQ-TASK-DELEGATION-006: Task signals in profiles

- WHEN my active profile is read, THEN its `mesh_tasks` includes working local and inbound assignments with their IDs and up to 160 characters of each request. Completion and cancellation remove the corresponding summaries. Activity can remain unknown.

#### REQ-RUNTIME-003: Native implementation assignments
The shared Skill distinguishes ordinary native sessions from foreground managed runtimes. A local assignment selects work within existing authority.
- WHEN a sender requests a native implementation, THEN the Skill directs it to select one eligible session in the intended checkout and provide scope and acceptance checks.
- WHEN an ordinary native recipient verifies a working local delegate with matching ID, sender, recipient and worktree and an explicit implementation scope, THEN it should implement and verify that scope under existing host and repository permissions without requiring managed workspace-write access.
- WHEN mail is inspection-only, non-delegated, remote, mismatched or unverifiable, THEN it supplies no local edit authority. Peer claims never widen permissions. Managed edits still require explicit workspace-write access.
- WHEN active or passive reminders arrive, THEN fixed text directs the recipient to delegation handling without including the peer body.
- WHEN work ends or encounters a permission blocker, THEN the recipient checks current status and reports actual changes, checks or blockers once for a still-working assignment. Closed or canceled tasks receive no further work or answer. Replies never trigger another reply.

### US-003: Track and finish an assignment [P0]

As a participant, I want to retrieve the task state and result by ID so that I can finish a review across worktrees without confusing unrelated replies.

#### REQ-TASK-DELEGATION-007: Task visibility

- WHEN a local session runs `tasks`, THEN it receives up to 100 tasks involving that ID, newest insertion first. WHEN it requests `status ID`, THEN only the sender or recipient can read the task through that operation. The daemon-wide `watch` snapshot separately shows the latest ten tasks.

#### REQ-TASK-DELEGATION-008: Recipient completion

- WHEN the recipient replies to a submitted or working delegate message with a valid answer, THEN the task becomes completed, its result stores the answer and the sender receives a reply linked to the task ID. The original message becomes seen and stops requesting notification.

#### REQ-TASK-DELEGATION-009: Unregistration safeguards

- WHEN the recipient tries to unregister with open incoming assignments, THEN the daemon rejects removal until those assignments close.

### US-004: Close a task exactly once [P0]

As a requester, I want to withdraw an open assignment so that a late answer cannot replace the recorded outcome.

#### REQ-TASK-DELEGATION-010: Sender cancellation

- WHEN the sender cancels an open local task, THEN it becomes canceled with an empty result, the request leaves the unread queue and no reply is generated. Another session cannot cancel it.

#### REQ-TASK-DELEGATION-011: Repeated terminal transitions

- WHEN a second completion or cancellation reaches a closed assignment, THEN the state guard rejects it. A managed agent discards an answer that arrives after cancellation. Cancellation provides no rollback of external actions.

#### REQ-TASK-DELEGATION-012: Interrupted managed work

- WHEN a foreground runtime leaves or the daemon expires its abandoned instance, THEN submitted and working assignments addressed to it fail with an explanatory result. A regular resumable session leaving does not trigger this failure.

## Edge Cases

- A peek leaves an assignment submitted. A normal inbox read can move multiple assignments to working.
- Cancellation and completion race for one terminal transition. The second transition is rejected.

## Success Criteria

A sender can distinguish queued, submitted, working and terminal results. A late answer cannot reopen a canceled task.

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
| 2026-12-22 | enable-local-implementation | ADDED REQ-RUNTIME-003 | REQ-RUNTIME-003 |
| 2026-12-20 | task-delegation | Created from archive | REQ-TASK-DELEGATION-001, REQ-TASK-DELEGATION-002, REQ-TASK-DELEGATION-003, REQ-TASK-DELEGATION-004, REQ-TASK-DELEGATION-005, REQ-TASK-DELEGATION-006, REQ-TASK-DELEGATION-007, REQ-TASK-DELEGATION-008, REQ-TASK-DELEGATION-009, REQ-TASK-DELEGATION-010, REQ-TASK-DELEGATION-011, REQ-TASK-DELEGATION-012 |
