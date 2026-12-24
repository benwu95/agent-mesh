---
feature: task-delegation
status: active
last_updated: 2026-12-24
story_count: 7
req_count: 30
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

As a developer who coordinates several agents, I want a message to open a shared task that records the whole exchange so that its participants can follow every question, discussion, assignment and answer in one place.

#### REQ-TASK-DELEGATION-013: Open a shared task with a message
A send, a discussion or a delegation with `--objective` creates one shared task together with the ordinary message, and for a delegation its task.
- WHEN a registered local caller sends, discusses or delegates with `--objective` to one resolved local session that passes the checks of that command, which are those of REQ-TASK-DELEGATION-002 for a delegation, THEN the daemon stores the message, the task of a delegation, the timeline, its revision-1 audience, the `opened` event and one event for the message in one transaction. That event has the kind `send`, `discuss` or `assignment`, the caller as author, the recipient as `to` or as assignee, and the full text of the message. An assignment also carries the optional `--brief`. The receipt adds `timeline_id` and `event_id` to the ordinary receipt.
- WHEN the request names `--audience` IDs, THEN the audience is the caller, the resolved recipient, those IDs and the supervisor of REQ-TASK-DELEGATION-019. Each named ID must be a local session the caller may address by ID.
- WHEN recipient resolution fails, including a checkout name that matches two worktrees under REQ-WORKTREE-ROUTING-005, THEN no timeline, task or message is stored.
- WHEN a message names neither `--objective` nor `--timeline`, THEN its request, behavior and receipt follow REQ-TASK-DELEGATION-001 for a delegation, REQ-MESSAGING-AND-DISCUSSIONS-001 for a send and REQ-MESSAGING-AND-DISCUSSIONS-009 for a discussion.
- WHEN the daemon predates shared tasks, or the shared forms of `send` and `discuss`, THEN it rejects the request instead of delivering private mail.

#### REQ-TASK-DELEGATION-014: Send within a shared task
A send, a discussion or a delegation with `--timeline` adds its message to an existing shared task.
- WHEN a current participant sends, discusses or delegates with `--timeline` to a current participant that passes the checks of that command, THEN the daemon stores the message, the task of a delegation and one event in one transaction. The event has the kind `send`, `discuss` or `assignment`, the caller as author, the recipient as `to` or as assignee, and the full text. An assignment also carries the optional `--brief`.
- WHEN the resolved recipient is a local session outside the audience, THEN it joins under REQ-TASK-DELEGATION-018 in the same transaction: the revision increases by one and a `participant-added` event with the caller as author precedes the event of the message.
- WHEN the caller is not a current participant, or the recipient is remote or does not resolve to one local session, THEN the request fails without a participant, an event, a task or a message.
- WHEN the assignee shares a note with `--assignment` naming an assignment of the same task, THEN the timeline stores an `outcome` event linked to that assignment, next to the answer recorded under REQ-TASK-DELEGATION-022.

#### REQ-TASK-DELEGATION-015: Repeat a shared request safely
A message that opens or joins a shared task, a task opened by the supervisor, a note, a review, and an added or removed participant each carry an event ID. The caller chooses it, or the CLI generates it and prints it before sending the request. An answer recorded under REQ-TASK-DELEGATION-022 carries none from its author, and a participant added by being addressed is recorded under an event ID the daemon generates.
- WHEN a caller repeats a request with the same event ID and the same submitted content while it still has the right to make that request, THEN the daemon stores no new event, sequence increment, participant, task or message and returns the original timeline and event with `duplicate` set, with the original task for a delegation and the original message for a send or a discussion. The right is checked first: a request that names a task needs a current participant, a removed participant needs the opener, and a task without a message needs the supervisor. The repeat is then answered before the recipient is resolved and before the participant checks of REQ-TASK-DELEGATION-018.
- WHEN a caller that has lost that right repeats a request, THEN the request fails as any other request from that caller would.
- WHEN a caller reuses an event ID with a different text, brief, objective, evidence, audience, recipient selector, timeline or link, THEN the request fails with a conflict and the original is unchanged.
- WHEN a shared write fails at any point, THEN the transaction leaves no event, sequence increment, participant, task or message.

#### REQ-TASK-DELEGATION-016: Share passive notes and replies

A current participant adds text to a shared task without creating work.

- WHEN a current participant shares a note of 1 to 65,536 bytes, THEN the timeline stores one `note` event with its author. No mailbox entry, wake or model turn results.
- WHEN the note names `--reply-to` with an event of the same timeline, THEN the event links to it. A target outside the timeline is rejected.
- WHEN a caller who is not a current participant shares a note, THEN the request fails without an event.

#### REQ-TASK-DELEGATION-017: Read a shared task without side effects
`timeline read` and `timeline list` return shared history to current participants. Handling these requests changes no stored state.

- WHEN a current participant reads a task, THEN the page lists participants and, in sequence order, each visible event with its ID, author, kind, text, reply link, task ID, assignee, current task state and the question state of REQ-TASK-DELEGATION-027.
- WHEN more events remain, THEN the page returns a token bound to the task, the reader, the limit and the reader's membership. Following the tokens returns every visible event of the first page's snapshot exactly once, also after a daemon restart. A token offered to another command fails.
- WHEN a caller is not a current participant, or the task does not exist, THEN the read fails with the same message.
- WHEN the daemon handles a read or a list request, THEN it changes no message flag, task state, `last_seen`, presence deadline or wake state, and an offline or unknown joined reader keeps that status.
- WHEN a participant lists tasks, THEN a page holds the newest tasks with that participant in the current audience, 100 of them or fewer when the request names a limit of 1 to 100.
- WHEN more tasks remain, THEN the page returns a token bound to the reader and the limit. Following the tokens returns, newest first and exactly once, every task that was opened before the first page was read and keeps the reader in its audience, also after a daemon restart. A task opened after the first page appears on no later page. A token offered with another limit, by another reader or to another command fails.
- WHEN a participant reads a task, THEN the read returns the messages, answers, task results and questions recorded under REQ-TASK-DELEGATION-013, REQ-TASK-DELEGATION-014, REQ-TASK-DELEGATION-022 and REQ-TASK-DELEGATION-027, and no other message, task result, task or question.

#### REQ-TASK-DELEGATION-018: Change the audience and keep its history
Each event records the audience revision it was published under. Any current participant adds a local session, and only the opener of the task, a session or the supervisor, removes one. One participant changes per request.
- WHEN a current participant adds a local session by ID that it may address by ID, or selects one with `--repo` under REQ-WORKTREE-ROUTING-004 and REQ-WORKTREE-ROUTING-005, THEN the revision increases by one and the timeline stores a `participant-added` event. No mailbox entry, wake or model turn results.
- WHEN a current participant addresses a local session outside the audience under REQ-TASK-DELEGATION-014, THEN that session joins the same way before the message is recorded.
- WHEN the opener removes a participant, THEN the revision increases by one and the timeline stores a `participant-removed` event.
- WHEN a caller that is not a current participant requests an addition, a caller other than the opener requests a removal, the session to add is already a participant, the session to remove is not one, the session to remove is the opener, or it holds a submitted or working assignment of this task, THEN the request fails and nothing changes.
- WHEN a participant has been removed, or its identity is unregistered, THEN its reads and its requests that name the task fail. An answer it gives to mail it already received is still recorded under REQ-TASK-DELEGATION-022. Events it published remain with their author.
- WHEN a participant reads a task, THEN it sees the events published under revisions at which it was a participant.
- WHEN a removed session is added or addressed again, THEN it joins under a new revision and sees nothing that was published while it was out.
- WHEN a request names the supervisor as the participant to add or remove, THEN it fails and nothing changes.

#### REQ-TASK-DELEGATION-022: Record the answers of a shared task
A thread belongs to a shared task when its first message was recorded under REQ-TASK-DELEGATION-013 or REQ-TASK-DELEGATION-014. Each answer in it is recorded when it is stored, in the same transaction, and needs no event ID from its author.
- WHEN the recipient of a recorded `send` or `discuss` message replies under REQ-MESSAGING-AND-DISCUSSIONS-003 or REQ-MESSAGING-AND-DISCUSSIONS-011, or follows up under REQ-MESSAGING-AND-DISCUSSIONS-010, THEN the timeline stores one event of kind `reply`, or `discuss` for a follow-up, with the answering session as author, the recipient as `to`, the full text and a link to the event it answers. The same holds for each answer to a recorded answer.
- WHEN an assignment of a shared task is completed under REQ-TASK-DELEGATION-008, or fails with a result under REQ-TASK-DELEGATION-012 or in a managed runtime, THEN the timeline stores one `outcome` event with the assignee as author, the result as text, the task ID and a link to the assignment event. A cancellation, or a failure without a result, stores no event.
- WHEN the answering session has been removed from the audience since it received the message, THEN the answer is still delivered and recorded. The session reads nothing of the task.
- WHEN a session reads a recorded message in its inbox, THEN the entry carries the `timeline_id` of its task. An ordinary message carries none.
- WHEN a send, a discussion or a delegation named neither `--objective` nor `--timeline`, or a message is a broadcast, THEN it and its answers are stored on no timeline, also when both sessions take part in a shared task.
- WHEN a participant requests `thread`, `replies` or `status` for recorded mail it neither sent nor received, THEN the request fails as it does for any other mail. Participants read recorded mail through `timeline read`.

### US-006: Review shared work as the supervisor [P0]

As a developer who coordinates several agents, I want an identity of my own on every shared task so that I can read the whole record, record what I accept and see which assignments are still unresolved.

#### REQ-TASK-DELEGATION-019: The supervisor takes part in every shared task
Each home has one supervisor identity with the reserved ID `@supervisor`. It takes part in every local shared task from revision 1 and acts through `--supervisor` without a registration. It is never a recipient or assignee of mail, and the only mail it sends is its answer to a question under REQ-TASK-DELEGATION-028. It is an attribution label under the trust boundary of `--as` and proves no human approval.
- WHEN a shared task is opened, or the daemon opens a home whose shared tasks predate the supervisor identity, THEN the supervisor is in the audience from revision 1, reads every event and finds the task on a page of `timeline list` under REQ-TASK-DELEGATION-017.
- WHEN the supervisor shares a note under REQ-TASK-DELEGATION-016, THEN the event has the author `@supervisor`. Each event in a read reports `author_type`, which is `supervisor` for this identity and `session` for a session.
- WHEN a request sends, delegates or discusses to `@supervisor`, names it in an audience, or names it as the participant to add or remove, THEN the request fails and no message, task or event is stored. A broadcast stores no message for it, and no wake targets it.
- WHEN the supervisor requests an operation other than `timeline open`, `timeline list`, `timeline read`, `timeline note`, `timeline add`, `timeline remove`, `timeline review`, `timeline work`, `question answer`, `question show` and `question list`, THEN the CLI refuses the command, and the daemon rejects such a request without a stored change.
- WHEN `--supervisor` and `--as` are both given on the command line, THEN the CLI rejects the command. With `AGENT_ID` set in the environment, `--supervisor` takes precedence.
- WHEN the daemon predates the supervisor identity, THEN it rejects each request the CLI sends with `--supervisor`.

#### REQ-TASK-DELEGATION-020: Open a shared task as the supervisor
`timeline open` creates a shared task without a message. Sessions keep opening tasks under REQ-TASK-DELEGATION-013.
- WHEN the supervisor opens a task with a goal and optional `--evidence` and `--audience` IDs, THEN the daemon stores the timeline with the opener `@supervisor`, its revision-1 audience of the supervisor and those IDs and one `opened` event in one transaction. No task or message is stored. The receipt carries `timeline_id` and `event_id`.
- WHEN a participant of that task sends, discusses or delegates with `--timeline`, THEN REQ-TASK-DELEGATION-014 applies.
- WHEN a session requests `timeline open`, or a named audience ID is not a local session, THEN the request fails and nothing is stored.
- WHEN the supervisor repeats the request with the same event ID, THEN REQ-TASK-DELEGATION-015 applies and the original timeline is returned with `duplicate` set.

#### REQ-TASK-DELEGATION-021: Record a review decision
`timeline review` stores one `review` event. It sends no mail and wakes nobody.
- WHEN the supervisor records a decision of `accepted` or `changes-requested` with a text of 1 to 65,536 bytes and 1 to 64 events of the same task, THEN the timeline stores one `review` event with that decision, text and the reviewed event IDs.
- WHEN the daemon restarts, THEN a read returns the review with the same decision, text, author and reviewed event IDs.
- WHEN a session records a decision, or the request names no reviewed event, more than 64, an event outside the task or another decision, THEN the request fails without an event.
- WHEN the supervisor repeats the request with the same event ID, THEN REQ-TASK-DELEGATION-015 applies. A different decision, text or set of reviewed events under that event ID fails with a conflict.

#### REQ-TASK-DELEGATION-023: List the work of a shared task
`timeline work` returns the assignments of a task to a current participant. Like the reads of REQ-TASK-DELEGATION-017, it changes no message flag, task state, `last_seen`, presence deadline or wake state. It never reports whether the task is complete.
- WHEN a participant lists the work, THEN each assignment it can see appears with its task ID, requester, assignee, its brief or, when it has none, the summary of its text, its state, the number of its `outcome` events, the five newest of them and the latest `review` it can see that names the assignment event or one of its outcomes. Each outcome and the review carry a summary, which is the first non-blank line of their text cut at 160 characters. Leading spaces, tabs and line breaks are skipped, the line ends at the first line feed, and a carriage return before that line feed is dropped.
- WHEN the latest such review is `accepted` and no `outcome` of the assignment that the participant can see was recorded after it, THEN the assignment is not marked unresolved. Every other assignment is marked unresolved, whatever its state.
- WHEN one assignment is replied to, completed or reviewed, THEN the state and the mark of every other assignment are unchanged.
- WHEN a participant lists the work, THEN a page holds up to 100 assignments, or fewer when the request names a limit of 1 to 100, unresolved first and newest first within each group, with the total and unresolved counts of all assignments it can see.
- WHEN more assignments remain, THEN the page returns a token bound to the task, the reader, the limit and the reader's membership. Following the tokens returns every assignment of the first page's snapshot exactly once, also after a daemon restart. Each page reports the marks, outcomes, reviews and counts of that snapshot, and the current state of each assignment.
- WHEN a token is offered with another limit, by another reader, for another task or to another command, or the reader was removed and added again, THEN the request fails.
- WHEN a caller is not a current participant, or the task does not exist, THEN the request fails with the message of REQ-TASK-DELEGATION-017.

### US-007: Ask and answer questions during an assignment [P0]

As an agent working on an assignment, I want to ask the requester or another named participant a question bound to that assignment so that I get the fact I need without ending the assignment, and exactly one authorized answer closes the question.

#### REQ-TASK-DELEGATION-024: Ask a question from a working assignment
`question ask TASK_ID TEXT` stores one open question for an assignment. The question ID is the event ID of the request: the caller chooses it, or the CLI generates it and prints it before sending. A repeated request is recognized before the state of the assignment is checked.
- WHEN the assignee of a `working` local assignment asks a question of 1 to 65,536 bytes, THEN the daemon stores the question as open and one message of the kind `question` for the respondent in one transaction, and the assignment stays `working`. The respondent is the requester unless `--respondent` names one.
- WHEN `--respondent` names a current participant of the shared task the assignment belongs to, THEN that participant is the respondent. Naming `@supervisor` follows REQ-TASK-DELEGATION-028.
- WHEN the assignee asks while other questions of the assignment are open, THEN the new question is stored with its own ID and respondent and no other question changes.
- WHEN a session reads a question in its inbox, THEN the entry carries the question ID as its ID, the `task_id` of the assignment, `question_state` and, inside a shared task, `timeline_id`.
- WHEN the requester or the assignee requests `status` of a `working` assignment, THEN the task carries `questions` with its open questions, newest first and 100 at most. A task without an open question carries no such key.
- WHEN a question message is stored for a session, THEN it authorizes an active wake of that session under REQ-HOOKS-AND-NOTIFICATIONS-014 while it is pending and unread. A respondent without an active wake finds it at its next inbox read or passive reminder.
- WHEN the caller is not the assignee, has a managed runtime, the assignment is not `working` or not local, or the text is outside 1 to 65,536 bytes, THEN the request fails and no question, message or event is stored.
- WHEN the named respondent is neither the requester nor a current participant of the assignment's shared task, is the caller, is remote or has a managed runtime, THEN the request fails the same way.
- WHEN the asker repeats the request with the same question ID, assignment, `--respondent` selection and text, THEN nothing is stored and the question is returned with `duplicate` set, also after the question or its assignment has closed. Any other `question ask` under an ID that is already stored as a question, as a message or as an event of the asker fails with a conflict.
- WHEN the daemon predates questions, THEN it rejects each `question` request.

#### REQ-TASK-DELEGATION-025: Accept one answer to a question
`question answer QUESTION_ID TEXT` records the answer of the named respondent. A `reply` to the question message is the same request. A repeated answer is recognized before the state of the question and of the assignment is checked.
- WHEN the respondent of an open question of a `working` assignment answers with a text of 1 to 65,536 bytes, THEN the question becomes `answered`, the question message becomes read, and the asker receives one message of the kind `reply` that names the question ID as `reply_to`. The assignment stays `working`, and every other question of the assignment is unchanged.
- WHEN an answer is stored, THEN no active wake results from it, and no other session receives it as mail. Only the passive reminders that announce any reply announce it to the asking session.
- WHEN the respondent repeats the answer with the same text, THEN no message is stored and the answered question is returned with `duplicate` set, also after the assignment has ended.
- WHEN the question is answered with another text, is withdrawn or closed, its assignment is no longer `working`, or the text is outside 1 to 65,536 bytes, THEN the answer fails and no message or event is stored.
- WHEN the caller is not the respondent of the question, or the question does not exist, THEN the request fails with the same message.
- WHEN the respondent has been removed from the audience of the shared task since the question was asked, THEN its answer is still accepted and recorded.
- WHEN a session replies to the answer it received, THEN REQ-MESSAGING-AND-DISCUSSIONS-003 applies and no question changes. A reply to an answer of the supervisor fails, because the supervisor has no mailbox.

#### REQ-TASK-DELEGATION-026: Withdraw a question or close it with its assignment
`question withdraw QUESTION_ID` closes an open question for its asker. Ending the assignment closes its open questions in the transaction that ends the task.
- WHEN the asker withdraws its open question, THEN the question becomes `withdrawn`, its message becomes read, the assignment stays `working`, and every other question of the assignment is unchanged.
- WHEN the asker repeats the withdrawal, THEN the withdrawn question is returned with `duplicate` set.
- WHEN a session other than the asker withdraws a question, or the question is answered or closed, THEN the request fails and nothing changes.
- WHEN an assignment is completed, fails or is canceled under REQ-TASK-DELEGATION-008, REQ-TASK-DELEGATION-010 or REQ-TASK-DELEGATION-012 while it has open questions, THEN each of them becomes `closed` and its message becomes read in the same transaction.

#### REQ-TASK-DELEGATION-027: Record the questions of a shared task
A question belongs to a shared task when its assignment was recorded under REQ-TASK-DELEGATION-013 or REQ-TASK-DELEGATION-014. Each step is recorded in the transaction that stores it.
- WHEN such a question is asked, THEN the timeline stores one event of the kind `question` with the question ID as event ID, the asker as author, the respondent as `to`, the full text and a link to the assignment event. The event carries no task ID.
- WHEN it is answered, THEN the timeline stores one `question-answered` event with the respondent as author, the asker as `to`, the full text of the answer, the `reply_id` of the answer and a link to the question event. The event carries no task ID.
- WHEN the asker replies to that answer, THEN the timeline stores one `reply` event linked to the `question-answered` event, as REQ-TASK-DELEGATION-022 records an answer to a recorded answer.
- WHEN it is withdrawn, THEN the timeline stores one `question-withdrawn` event with the asker as author and a link to the question event. A question that closes with its assignment stores no event.
- WHEN a participant reads the task, THEN each `question` event reports `question_state` with the current state of the question: `open`, `answered`, `withdrawn` or `closed`.
- WHEN an assignment is outside a shared task, THEN its questions and their answers are stored on no timeline.
- WHEN sessions send, discuss or reply under REQ-MESSAGING-AND-DISCUSSIONS-001, REQ-MESSAGING-AND-DISCUSSIONS-003 or REQ-MESSAGING-AND-DISCUSSIONS-009, THEN no question is stored.

#### REQ-TASK-DELEGATION-028: Answer a question as the supervisor
The supervisor of REQ-TASK-DELEGATION-019 is a valid respondent for an assignment of a shared task.
- WHEN an assignee of a shared task asks with `--respondent @supervisor`, THEN the question is stored and recorded under REQ-TASK-DELEGATION-027. No message is stored for it and no wake targets it.
- WHEN the supervisor answers it, THEN REQ-TASK-DELEGATION-025 and REQ-TASK-DELEGATION-027 apply, and the asker receives a reply with the sender `@supervisor`.
- WHEN an assignee names `@supervisor` on an assignment outside a shared task, or a session answers a question whose respondent is the supervisor, THEN the request fails and nothing is stored.

#### REQ-TASK-DELEGATION-029: Read questions without side effects
`question show` and `question list` return questions. Like the reads of REQ-TASK-DELEGATION-017, they change no message flag, task state, `last_seen`, presence deadline or wake state.
- WHEN the asker, the respondent or the requester of the assignment requests `question show QUESTION_ID`, THEN it receives the question with its ID, `task_id`, `timeline_id`, asker, respondent, requester, text, state, `reply_id` and creation time. Another caller, or an unknown ID, fails with the same message.
- WHEN a session or the supervisor requests `question list`, THEN a page holds the newest questions it asked or is named to answer, each with the fields of `question show`, 100 of them or fewer when the request names a limit of 1 to 100. With `--open` the page holds only open questions of `working` assignments.
- WHEN the requester or the assignee of an assignment requests `question list --assignment TASK_ID`, THEN the pages hold every question of that assignment. Another caller fails.
- WHEN more questions remain, THEN the page returns a token bound to the reader, the limit and the filters. Following the tokens returns each question that was stored before the first page and still matches the filter exactly once, also after a daemon restart. A token offered by another reader or with another limit or filter fails.
- WHEN the daemon restarts, THEN each question is returned with the same ID, text, respondent, state and `reply_id`.

## Edge Cases

- A peek leaves an assignment submitted. A normal inbox read can move multiple assignments to working.
- Cancellation and completion race for one terminal transition. The second transition is rejected.
- The audience scopes what each session is shown. It does not isolate processes of one OS account.
- After pickup, `list` and `inspect` show the first 160 characters of a delegation under `mesh_tasks`, also for a shared task.
- Repeating a request with a `--repo` path fails once that checkout is gone.
- A question that its respondent read without answering causes no further wake or reminder. `question list --open` finds it.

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
| 2026-12-24 | add-assignment-questions | ADDED REQ-TASK-DELEGATION-024; ADDED REQ-TASK-DELEGATION-025; ADDED REQ-TASK-DELEGATION-026; ADDED REQ-TASK-DELEGATION-027; ADDED REQ-TASK-DELEGATION-028; ADDED REQ-TASK-DELEGATION-029; MODIFIED REQ-TASK-DELEGATION-017; MODIFIED REQ-TASK-DELEGATION-019 | REQ-TASK-DELEGATION-024, REQ-TASK-DELEGATION-025, REQ-TASK-DELEGATION-026, REQ-TASK-DELEGATION-027, REQ-TASK-DELEGATION-028, REQ-TASK-DELEGATION-029, REQ-TASK-DELEGATION-017, REQ-TASK-DELEGATION-019 |
| 2026-12-24 | add-task-review | ADDED US-006 with REQ-TASK-DELEGATION-019, REQ-TASK-DELEGATION-020, REQ-TASK-DELEGATION-021, REQ-TASK-DELEGATION-023; ADDED REQ-TASK-DELEGATION-022; MODIFIED REQ-TASK-DELEGATION-013; MODIFIED REQ-TASK-DELEGATION-014; MODIFIED REQ-TASK-DELEGATION-015; MODIFIED REQ-TASK-DELEGATION-017; MODIFIED REQ-TASK-DELEGATION-018 | US-006, REQ-TASK-DELEGATION-019, REQ-TASK-DELEGATION-020, REQ-TASK-DELEGATION-021, REQ-TASK-DELEGATION-022, REQ-TASK-DELEGATION-023, REQ-TASK-DELEGATION-013, REQ-TASK-DELEGATION-014, REQ-TASK-DELEGATION-015, REQ-TASK-DELEGATION-017, REQ-TASK-DELEGATION-018 |
| 2026-12-23 | add-room-events | ADDED US-005 with REQ-TASK-DELEGATION-013, REQ-TASK-DELEGATION-014, REQ-TASK-DELEGATION-015, REQ-TASK-DELEGATION-016, REQ-TASK-DELEGATION-017, REQ-TASK-DELEGATION-018 | US-005, REQ-TASK-DELEGATION-013, REQ-TASK-DELEGATION-014, REQ-TASK-DELEGATION-015, REQ-TASK-DELEGATION-016, REQ-TASK-DELEGATION-017, REQ-TASK-DELEGATION-018 |
| 2026-12-22 | enable-local-implementation | ADDED REQ-RUNTIME-003 | REQ-RUNTIME-003 |
| 2026-12-20 | task-delegation | Created from archive | REQ-TASK-DELEGATION-001, REQ-TASK-DELEGATION-002, REQ-TASK-DELEGATION-003, REQ-TASK-DELEGATION-004, REQ-TASK-DELEGATION-005, REQ-TASK-DELEGATION-006, REQ-TASK-DELEGATION-007, REQ-TASK-DELEGATION-008, REQ-TASK-DELEGATION-009, REQ-TASK-DELEGATION-010, REQ-TASK-DELEGATION-011, REQ-TASK-DELEGATION-012 |
