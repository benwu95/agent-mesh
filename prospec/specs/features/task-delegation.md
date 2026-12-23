---
feature: task-delegation
status: active
last_updated: 2026-12-23
story_count: 5
req_count: 19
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

### US-005: Share one task with several sessions [P0]

As a developer who coordinates several agents, I want a delegation to open a shared task so that participants can follow assignments, notes and outcomes without receiving each other's work.

#### REQ-TASK-DELEGATION-013: Open a shared task by delegating

A delegation with `--objective` creates one shared task and its first assignment together with the ordinary task and delegate message.

- WHEN a registered local caller delegates with `--objective` to one resolved local session that passes the checks of REQ-TASK-DELEGATION-002, THEN the daemon stores the delegate message, the task, the timeline, its revision-1 audience and the `opened` and `assignment` events in one transaction. The receipt adds `timeline_id` and `event_id` to the ordinary task receipt.
- WHEN the request names `--audience` IDs, THEN the audience is the caller, the resolved recipient and those IDs. Each named ID must be a local session the caller may address by ID.
- WHEN recipient resolution fails, including a checkout name that matches two worktrees under REQ-WORKTREE-ROUTING-005, THEN no timeline, task or message is stored.
- WHEN a delegation names neither `--objective` nor `--timeline`, THEN its request, behavior and receipt follow REQ-TASK-DELEGATION-001.
- WHEN the daemon predates shared tasks, THEN it rejects the `timeline-delegate` and `repo-timeline-delegate` operations instead of delivering a private delegation.

#### REQ-TASK-DELEGATION-014: Attach an assignment to a shared task

A delegation with `--timeline` adds one assignment to an existing shared task.

- WHEN a current participant delegates with `--timeline` to another current participant that passes the checks of REQ-TASK-DELEGATION-002, THEN the daemon stores the delegate message, the task and one `assignment` event naming the assignee in one transaction.
- WHEN the caller or the recipient is not a current participant, THEN the request fails without an event, a task or a message.
- WHEN the assignee shares a note with `--assignment` naming an assignment of the same task, THEN the timeline stores an `outcome` event linked to that assignment. The private reply to the task stays outside the timeline.

#### REQ-TASK-DELEGATION-015: Repeat a shared request safely

A delegation that opens or joins a shared task, a note, and an added or removed participant each carry an event ID. The caller chooses it, or the CLI generates it and prints it before sending the request.

- WHEN a caller repeats a request with the same event ID and the same submitted content while it still has the right to make that request, THEN the daemon stores no new event, sequence increment, task or message and returns the original timeline and event with `duplicate` set, and the original task for a delegation. The right is checked first: a request that names a task needs a current participant, and an added or removed participant needs the opener. The repeat is then answered before the recipient is resolved and before the participant checks of REQ-TASK-DELEGATION-018.
- WHEN a caller that has lost that right repeats a request, THEN the request fails as any other request from that caller would.
- WHEN a caller reuses an event ID with a different text, brief, objective, evidence, audience, recipient selector, timeline or link, THEN the request fails with a conflict and the original is unchanged.
- WHEN a shared write fails at any point, THEN the transaction leaves no event, sequence increment, task or message.

#### REQ-TASK-DELEGATION-016: Share passive notes and replies

A current participant adds text to a shared task without creating work.

- WHEN a current participant shares a note of 1 to 65,536 bytes, THEN the timeline stores one `note` event with its author. No mailbox entry, wake or model turn results.
- WHEN the note names `--reply-to` with an event of the same timeline, THEN the event links to it. A target outside the timeline is rejected.
- WHEN a caller who is not a current participant shares a note, THEN the request fails without an event.

#### REQ-TASK-DELEGATION-017: Read a shared task without side effects

`timeline read` and `timeline list` return shared history to current participants. Handling these requests changes no stored state.

- WHEN a current participant reads a task, THEN the page lists participants and, in sequence order, each visible event with its ID, author, kind, text, reply link, task ID, assignee and current task state.
- WHEN more events remain, THEN the page returns a token bound to the task, the reader, the limit and the reader's membership. Following the tokens returns every visible event of the first page's snapshot exactly once, also after a daemon restart.
- WHEN a caller is not a current participant, or the task does not exist, THEN the read fails with the same message.
- WHEN the daemon handles a read or a list request, THEN it changes no message flag, task state, `last_seen`, presence deadline or wake state, and an offline or unknown joined reader keeps that status.
- WHEN a participant lists tasks, THEN the 100 newest tasks with that participant in the current audience appear. Private messages, task results and other tasks never appear in a read.

#### REQ-TASK-DELEGATION-018: Change the audience and keep its history

Each event records the audience revision it was published under. Only the session that opened the task changes the audience, one participant per request.

- WHEN the opener adds a local session by ID that it may address by ID, or selects one with `--repo` under REQ-WORKTREE-ROUTING-004 and REQ-WORKTREE-ROUTING-005, THEN the revision increases by one and the timeline stores a `participant-added` event. No mailbox entry, wake or model turn results.
- WHEN the opener removes a participant, THEN the revision increases by one and the timeline stores a `participant-removed` event.
- WHEN another caller requests a change, the session to add is already a participant, the session to remove is not one, the session to remove is the opener, or it holds a submitted or working assignment of this task, THEN the request fails and nothing changes.
- WHEN a participant has been removed, or its identity is unregistered, THEN its reads and writes on the task fail. Events it published remain with their author.
- WHEN a participant reads a task, THEN it sees the events published under revisions at which it was a participant.

## Edge Cases

- A peek leaves an assignment submitted. A normal inbox read can move multiple assignments to working.
- Cancellation and completion race for one terminal transition. The second transition is rejected.
- The audience scopes what each session is shown. It does not isolate processes of one OS account.
- After pickup, `list` and `inspect` show the first 160 characters of a delegation under `mesh_tasks`, also for a shared task.
- Repeating a request with a `--repo` path fails once that checkout is gone.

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
| 2026-12-23 | add-room-events | ADDED US-005 with REQ-TASK-DELEGATION-013, REQ-TASK-DELEGATION-014, REQ-TASK-DELEGATION-015, REQ-TASK-DELEGATION-016, REQ-TASK-DELEGATION-017, REQ-TASK-DELEGATION-018 | US-005, REQ-TASK-DELEGATION-013, REQ-TASK-DELEGATION-014, REQ-TASK-DELEGATION-015, REQ-TASK-DELEGATION-016, REQ-TASK-DELEGATION-017, REQ-TASK-DELEGATION-018 |
| 2026-12-22 | enable-local-implementation | ADDED REQ-RUNTIME-003 | REQ-RUNTIME-003 |
| 2026-12-20 | task-delegation | Created from archive | REQ-TASK-DELEGATION-001, REQ-TASK-DELEGATION-002, REQ-TASK-DELEGATION-003, REQ-TASK-DELEGATION-004, REQ-TASK-DELEGATION-005, REQ-TASK-DELEGATION-006, REQ-TASK-DELEGATION-007, REQ-TASK-DELEGATION-008, REQ-TASK-DELEGATION-009, REQ-TASK-DELEGATION-010, REQ-TASK-DELEGATION-011, REQ-TASK-DELEGATION-012 |
