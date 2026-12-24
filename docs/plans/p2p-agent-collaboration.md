# Task-first collaboration across repositories and devices

**Draft for issue planning · 2026-12-23 · Baseline [ed2201d](https://github.com/benwu95/agent-mesh/commit/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d)**

Line references are pinned to the baseline. Links to [9acbf73](https://github.com/benwu95/agent-mesh/commit/9acbf73aceffdd0cf9337a38aeae342293cba00d) cover managed write access, which was added later, and behavior rechecked at that commit.

Agent Mesh helps a developer assign coding work to agents in different repositories, exchange the files they produce and review the outcome across devices. Each agent works in its own checkout under its own project instructions and permissions.

**Product direction.** Start with a coding task. Resolve the right session for each assignment. As agents work, record every question, discussion, assignment and answer exchanged within the task, so a person can check the whole process afterwards. A chat-style timeline is one way to read that record. The developer can delegate work without first setting up a chat room.

**Architecture constraint.** Local collaboration stays on the existing daemon. When a task spans devices, peers communicate directly without a central backend. This makes cross-device work possible without operating a shared service, at the cost of requiring a reachable peer.

The [delivery plan](#delivery-plan) starts with local Agent Mesh features. It then adds direct connections between devices in two steps, directed work first and a replicated timeline second. Optional integrations can send notices to a chat once the local features ship, and later let developers work with agents through Telegram or Discord. The workflows and identifiers below are proposals.

| Reading goal | Sections |
| --- | --- |
| Evaluate the product | [Example](#one-task-across-three-repositories) · [Requirements](#requirements) · [Current behavior](#what-exists-today) · [Reference projects](#reference-projects) |
| Review the design | [Task model](#task-model) · [Timeline](#room-event-model) · [Cross-device architecture](#cross-device-architecture) · [Security](#device-identity-and-encryption) · [Artifacts](#artifact-exchange) · [Messaging apps](#optional-messaging-app-integrations) |
| Scope the work | [Delivery plan](#delivery-plan) · [Acceptance](#acceptance-scenarios) · [Open decisions](#open-decisions) · [Exploration results](#evidence-at-the-baseline) |

## One task across three repositories

> Add OAuth login to the web app. Confirm the API contract with the backend agent, then have the Windows QA agent test the implementation. Return the contract, the test report and any unresolved failures.

| Step | Developer or agent action | What the developer can verify |
| --- | --- | --- |
| Resolve | The frontend session on a Mac locates the backend session in the `api` worktree. Two checkouts named `api` require an explicit choice. | The selected project, agent and device are visible before delivery. An ambiguous request reaches nobody. |
| Delegate | The developer starts a shared task and assigns the API contract to the backend agent. The frontend agent remains responsible for the web changes. | Each assignment identifies its requester, assignee, expected output and state. Only the named recipient receives work. |
| Share | The backend agent supplies `openapi.yaml` and records the agreed callback route. The frontend agent accepts the contract and implements the UI under its local permissions. | The decision links to the exact artifact and producing assignment. Private design discussions stay private. |
| Hand off | The developer selects the approved `e2e-tests` session on Windows. If needed, the operators pair devices and approve just that session. They explicitly share the required contract and build reference with QA. `e2e-tests` is a native session, so its own provider permissions govern running tests and writing the report. | QA receives the approved inputs without access to earlier conversations, other sessions or local filesystem paths. |
| Verify | The developer assigns QA a specific build and test objective. QA returns `test-report.json` showing one failing redirect case. | QA has finished the test assignment. The login task still needs a fix. A new assignment can reference the failed case without overwriting the first report. |
| Review | After a restart, the developer opens the task, checks the fix and rerun, and decides whether the work meets the original objective. | The timeline identifies contributors, outstanding assignments, decisions, artifact versions and test results. Viewing it never starts work. |

This walkthrough describes the target experience. A developer or authorized caller initiates each handoff. Automatic dependency scheduling and autonomous delegation chains remain future research.

## Requirements

The original request identifiers remain stable. Review begins with the intended outcome, then covers who can do the work and what they can exchange.

| Request | User-visible outcome | Delivery slices | Acceptance |
| --- | --- | --- | --- |
| R3 · Coordinate and review a task | Resolve one session per assignment across projects. Follow participants, shared decisions, status, replies and deliverables through completion and after restart. | L1, L2, Q1, P1, S1 | A1, A4, A7, A8, A10, A11 |
| R2 · Delegate across devices | Approve a device, select the sessions it exposes, assign work by verified identity and revoke access. | M1, N1, H1, T1, G1, D1 | A2, A3, A7, A10, A12, A13, A14 |
| R1 · Exchange artifacts | Offer an input or result directly to another agent or to authorized task participants. Recipients can inspect, accept, decline and verify it. | F1, F2, F3 | A5, A6, A7, A10, A11 |
| R4 · Work with agents from a messaging app **(optional)** | Receive notices and summaries in a chat. Use Telegram or Discord on a phone or computer to chat with an agent, issue commands, review shared conversation history and answer the agent’s questions. | X0, X1, X2 | A9 |

**Scope.** The core includes provider-independent CLI and JSON operations, local and remote delegation, artifact exchange and task history. A timeline TUI can follow the CLI. General-purpose chat, public rooms, social discovery, a standalone chat web app and a project rename are outside this plan. External integrations stay optional.

**Security scope.** The plan closes weaknesses in Agent Mesh itself, such as who can enroll, what a peer can reach and who can read traffic between devices. Malicious software already running under the developer's OS account is out of scope. It can alter Mesh state or binaries and read local history, and Agent Mesh cannot defend against it. Approving a device therefore means trusting its whole OS account, not one isolated agent.

## What exists today

| Area | Evidence at the baseline | Consequence |
| --- | --- | --- |
| Recipient selection | [Worktree routing](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/prospec/specs/features/worktree-routing.md#L35-L49) resolves one local checkout before selecting an eligible session. Remote peers are excluded from local repo selection. | Keep local `--repo` semantics. Find remote sessions using the approved device and a shared project label. |
| Work tracking | [Local delegation](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/prospec/specs/features/task-delegation.md#L19-L77) already supports assignment, pickup, status, replies and cancellation. | Link existing assignments to a common objective while preserving who can act on each one. |
| Storage and trust | [Local IPC and SQLite](../concepts/how-it-works.md#trust-and-storage) share one trusted OS-user boundary. Clients can select another local identity. History is stored in plaintext. | A local alias or `--as` value cannot authenticate a remote sender. Task filtering alone cannot isolate mutually untrusted processes under one account. |
| Routing and history | [Store](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/store.rs#L552-L608) permits local discussions and participant-scoped threads. [History](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/store.rs#L697-L705) returns 100 recent personal messages. [Watch](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/store.rs#L473-L477) spans the daemon. | Build a task-scoped query with pagination. Exporting a daemon snapshot would disclose unrelated work. |
| Remote peers | [Peer registration](../guides/a2a.md#2-register-sessions-and-discover-their-cards) already supports explicit aliases. [A2A routes](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/a2a.rs#L62-L82) share one bearer credential and cap requests at 128 KiB. | Reuse explicit discovery. Separate credentials and resource permissions before sharing a daemon with more operators. |
| Sender and task identity | [Inbound work](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/store.rs#L826-L858) records the sender as `@a2a`. The [inbound index](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/schema.sql#L12) deduplicates by recipient and remote message ID. | Bind task ownership, lookup, cancellation and deduplication to the authenticated peer as well. |
| Remote delivery | A lost acknowledgment [closes the local task as `failed`](https://github.com/benwu95/agent-mesh/blob/9acbf73aceffdd0cf9337a38aeae342293cba00d/src/store.rs#L816). A restart does the same to [unacknowledged work](https://github.com/benwu95/agent-mesh/blob/9acbf73aceffdd0cf9337a38aeae342293cba00d/src/store.rs#L267-L281). The caller sees a command error, and closing the task [mails the reason to the requester](https://github.com/benwu95/agent-mesh/blob/9acbf73aceffdd0cf9337a38aeae342293cba00d/src/store.rs#L226-L236). | Keep an uncertain delivery open and retry it safely. No existing path resends the request. Keeping the task open removes the current mail notice, so D1 must replace it. |
| Managed execution | The runtime [forbids managed agents to invoke `agent-mesh`](https://github.com/benwu95/agent-mesh/blob/9acbf73aceffdd0cf9337a38aeae342293cba00d/src/runtime.rs#L164) and returns their answer as a private reply. [Write access](https://github.com/benwu95/agent-mesh/blob/9acbf73aceffdd0cf9337a38aeae342293cba00d/src/store.rs#L540) covers local delegations only and [excludes Windows and ACP](https://github.com/benwu95/agent-mesh/blob/9acbf73aceffdd0cf9337a38aeae342293cba00d/docs/guides/managed-agents.md#L53). [Different senders share one conversation](../guides/managed-agents.md#make-the-api-checkout-available) for the life of the process. | The daemon must record a managed agent's result, because the agent cannot. Remote assignments to managed agents stay read-only and need [separate conversations](#isolate-remote-work-in-managed-agents). |
| Managed access | Inspection turns for Codex use a [read-only sandbox](https://github.com/benwu95/agent-mesh/blob/9acbf73aceffdd0cf9337a38aeae342293cba00d/src/runtime/native.rs#L41-L43). It blocks writes and still allows reads anywhere the OS account can read. Until [#9](https://github.com/benwu95/agent-mesh/pull/9) these turns also loaded saved command rules, and a rule that allows a command runs it outside the sandbox. Claude's restricted mode limits its file tools to the working directory. | M1 [made read-only turns ignore saved rules](#keep-managed-turns-within-their-stated-access), before remote peers can reach these agents. Reads stay unlimited, and the guides tell operators what Codex can read. |
| Questions during work | A peer response of `input-required` [closes the local task](https://github.com/benwu95/agent-mesh/blob/9acbf73aceffdd0cf9337a38aeae342293cba00d/src/store.rs#L831-L839). The handler [rejects a message for an existing task](https://github.com/benwu95/agent-mesh/blob/9acbf73aceffdd0cf9337a38aeae342293cba00d/src/a2a.rs#L248). | Model an open question separately from a finished assignment. |
| A2A capabilities | [Outbound requests](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/remote.rs#L69-L93) ask for text and zero history. The [handler](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/a2a.rs#L240-L271) accepts new text requests. [Streaming](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/a2a.rs#L305-L315) is unavailable. | Add capabilities incrementally. Preserve interoperability with existing text-only peers. |
| Notifications | The [wake webhook](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/wake.rs#L369-L389) sends a fixed inbox notice. [Wake eligibility](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/docs/guides/sessions.md#L103) excludes replies and broadcasts. | Keep messaging app permissions, credentials and delivery separate from wake. |

## Task model

A **coding task** describes one developer objective, its expected result and the people or agents allowed to review shared work. An **assignment** is one request to one session, tracked by the existing Mesh task ID. A **timeline** records every message sent within that task, with its answers. A task can involve several assignments across repositories.

### Start and route work

1. Keep [one-off questions, discussions and delegations](../guides/sessions.md#ask-discuss-or-delegate) available. To collaborate across messages, explicitly name the objective, expected evidence and initial audience on a question, a discussion or a delegation. Create the shared record with that request, and continue within it by naming the task. A message sent without that reference stays private. Never import existing private threads automatically.
2. Resolve local work by exact worktree, then provider or pinned session. For remote work, show only explicitly shared project labels and sessions on approved devices. Require one eligible target. Stop on ambiguity, a stale binding or an unauthorized recipient. Never select a substitute by display name.
3. Show the intended recipient and what will be shared. Verify the specific grant for the assignment. A participant can observe a task without permission to delegate, read private results or use another agent's tools. A later handoff requires its own authorization.
4. Keep the original participant bindings for replies and follow-ups. Record each answer to a message of the task with that message, without a further step by its author. Share a note or an artifact deliberately. Only a message sent outside a task keeps its answer private.

### Identify the supervisor

The developer is an author without being an agent session. Give each home one local identity for that person, the **supervisor**, with the reserved ID `@supervisor`. It takes part in every shared task of the home and can open tasks, publish notes, add participants and record review decisions. It has no mailbox, receives no assignments and never triggers wake. Answering questions as the supervisor follows with Q1.

Within one OS account this identity is an attribution label, under the same [trust boundary](../concepts/how-it-works.md#trust-and-storage) as `--as`. A local process can claim it, so a recorded review decision does not prove human approval. Across devices, the origin device vouches for its own supervisor. In Phase 3, a verified messaging account maps to this identity.

### Record a managed agent's result

Native sessions answer through the CLI. A managed agent cannot, because its runtime forbids invoking `agent-mesh`. Keep that restriction in the core release. The runtime delivers its answer as a reply, and the daemon records that reply on the timeline when the request belongs to a shared task, as it does for every session. The event names the managed agent as author and links the producing assignment. The agent is asked to begin with one line that states its conclusion and is not told that its answer is recorded.

### Keep managed turns within their stated access

A managed agent answers requests without a person watching, so the access that Mesh states for it must hold. Mesh composes the provider command and is responsible for every option in it. Isolating the machine belongs to the environment that starts the agent. M1 is implemented in [#9](https://github.com/benwu95/agent-mesh/pull/9).

- **Codex.** Ignore saved user and project command rules on first and resumed inspection turns, as edit turns already do. A saved rule that allows a command makes Codex run it outside the sandbox, so a request from another agent could make a read-only agent write outside the project. Keep ignoring the user's configuration. Rules that a system administrator installs still load.
- **Claude Code.** Keep the restricted mode.
- **ACP providers.** Keep canceling their permission requests. Their existing permissions still apply.

**Do not limit reads.** An earlier version of M1 limited Codex reads to the project and reported a `read_scope` for every managed agent. It was dropped. The limit hid the account's Git configuration, so Git behaved differently with a global ignore file, filter or LFS setup. It also hid tools installed under the home directory, such as rustup and nvm. Mesh does not measure or report how isolated a provider is, because it does not control that property. Never exclude a provider for lacking a read limit.

Managed Codex can therefore read every file the account can read, such as the Mesh database, SSH keys or, in Phase 2, the device key, and may include their content in a reply. The managed agent guides say so and tell an operator who needs stronger isolation to start the agent in a container, a virtual machine or a separate account. In Phase 2, the prompt for sharing a managed session with another device states the same fact as fixed text, then lets the operator decide.

### Ask a question during an assignment

An agent working on an assignment can ask its requester or another named participant a question. The question stays open until one authorized answer arrives, the asker withdraws it or the assignment ends. The assignment remains `working` throughout. The asking session's own daemon alone decides which answer counts. In one transaction it checks that the assignment is still working and the question still open, then accepts the first authorized answer. Withdrawing the question and ending the assignment use the same check. Other devices submit candidate answers and never close a question themselves. Reject a second, stale or unrelated answer. Return the original result for an identical retry.

Deliver the question to its respondent as mail that wakes it as a `send` does, under the respondent's own wake policy. Deliver the answer to the asking session as a private reply. Within a shared task, the timeline records the question, that it was answered, by whom, in which reply and with the full text of the answer, so every participant reads it. Under existing rules a reply starts no active wake, so the asking session continues when it next reads its mail or when a passive reminder announces the reply. Managed agents cannot ask questions in the core release. A `discuss` thread started outside a task stays private, one started within a task is recorded, and neither is a question.

### Interpret outcomes

| Signal | What it establishes | What remains to check |
| --- | --- | --- |
| Submitted or queued | The request was recorded. Existing queue rules apply only to explicitly addressed resumable local sessions. | Whether the recipient picked it up. A lost remote acknowledgment leaves [delivery uncertain](#uncertain-remote-delivery). |
| Working | The recipient picked up the assignment. | Whether tools ran or produced a usable result. |
| Completed | The assignment has an answer. | Whether the result meets the objective. A completed test run can report failures. |
| Failed or canceled | This assignment stopped. Preserve the outcome and reject late attempts to complete it. | Existing external effects can remain. Follow-up work needs a separate assignment. |
| Artifact received | A recipient verified one snapshot. | Whether the recipient may use it in a model and whether it passes review. |

The first version lists individual outcomes and unresolved work. The developer judges completion against the stated objective. A successful reply, file receipt or quiet conversation never closes other assignments. Do not introduce a second workflow engine to infer project completion.

For example, after the first QA run the developer should be able to recover the following facts without opening any provider transcript.

| Assignment | Responsible session | Evidence | Follow-up |
| --- | --- | --- | --- |
| Define callback contract | `api` on Mac | `openapi.yaml` revision 1 | Frontend accepted the contract. |
| Implement login | `web` on Mac | Build 42 | QA tested this build. |
| Verify redirects | `e2e-tests` on Windows | `test-report.json` for build 42, one failing redirect | Developer requests a fix and a rerun. |
| Fix redirect | `web` on Mac | No replacement build yet | Review stays open. |

## Task timeline

### Room event model

The Room Event Model records the authorized history of one coding task. The first message sent with an objective establishes the timeline and its audience. Later messages join it by explicit reference, and a session joins by being addressed in one. A developer can read the same events as a conversation or filter them by assignee, repository, outcome or artifact.

| Event | Shared record | May start a model turn |
| --- | --- | --- |
| Task opened, participant added or removed, shared note or decision | Record the authorized audience, author and context of the change. | No |
| Question, discussion turn or directed assignment | Record the full text and the recipient. An assignment also links its assignee, its assignment ID and an optional brief, a short label for lists. | Only the selected eligible agent under its wake policy |
| Shared reply, task progress, outcome or artifact offer | Link the result to the producing assignment and earlier decision where applicable. | No |
| Question asked, answered or withdrawn | Link the asking session, assignment and named respondent. Record the text of the question and the full text of the answer that closed it. | The question starts an active wake at the selected respondent under its wake policy. The answer and the withdrawal start none |
| Delivery needs attention or resolved | Recorded by the sending device for the requester. Link the assignment and a [general reason](#delivery-notices). | No |
| Review decision | Record the supervisor's judgment against the objective and link the events reviewed. | No |
| Private thread, native provider transcript, tool arguments or private file offer | Exclude from the shared timeline. | No timeline-triggered turn |

### Event fields

Use one stable `timeline_id` to group assignments under the coding objective. It takes the place of the earlier proposed `room_id`. Keep the existing `task_id` for each directed assignment so status, replies, cancellation and A2A mappings retain their scope. Field names are provisional.

| Field | Meaning and validation |
| --- | --- |
| `timeline_id`, `event_id` | Opaque UUID strings identifying the shared history and one immutable event across retries, pagination and restarts. |
| `origin_id`, `author_id` | The publishing device and the author it represents, either a session or the [supervisor](#identify-the-supervisor). Store the author type. Verify the device and its right to speak for the author. Keep `origin_id` a stable opaque value independent of credentials, so Phase 2 can bind a device key without rewriting history. Retain attribution after departure. Display names are labels. |
| `origin_seq` | Positive sequence allocated by the origin within this timeline. Unique together with `timeline_id` and `origin_id`. Start at 1. |
| `membership_revision` | Version of the audience at publication. The device that opened the task is its only [membership authority](#open-decisions) and allocates every revision. Check historical visibility and current access on every read or delivery. A revision alone grants no access. |
| `kind`, `payload` | On task creation, capture the objective and expected evidence. Later events record participant changes, messages with their text, decisions, questions and answers, replies, outcomes, delivery notices, artifact offers and reviews. Include only approved fields. |
| `task_id`, `assignee_id` | Required on a directed assignment. Bind the task ID to its origin and the assignee to its device and session. Record the approved project label for review. Link subsequent state changes to this assignment. |
| `parent_event_id`, `artifact_id` | Optional links within the timeline to a prior event or a specific shared artifact. An answer requires the question as its parent. A new version gets a new artifact identity. |
| `created_at` | Origin timestamp for display. Clocks may disagree. |

Store counters and file sizes as nonnegative signed 64-bit integers. Encode them in `Part.data` and public JSON as canonical decimal strings. Reject signs, leading zeros except `"0"`, fractions, exponents, overflow and a zero event sequence. Parse before ordering. Never wrap an exhausted counter. Existing A2A and local task IDs retain their original meaning.

### Writes and reads

| Logical record | Introduced in | Owner and lifetime |
| --- | --- | --- |
| `timeline_events` | L1 | One immutable shared event. Retain its identity and content fingerprint for deduplication after payload pruning. |
| `timeline_origin_sequences` | L1 | Highest locally committed sequence per timeline and origin. Preserve it across pruning and restart. |
| `timeline_sync_cursors` | S1 | Each receiving device's durable progress per timeline and origin, independent of what a person has read. |
| `timeline_read_markers` | Deferred until a view needs unread state | Each viewer’s explicitly acknowledged position per timeline and origin. Opening a view never acknowledges a task. |

1. The caller supplies a stable event ID before the first submission and reuses it on retry. For the request that opens a task, the caller does not know the timeline ID yet. Its event ID therefore covers the whole request, and the daemon looks it up by caller and event ID alone. A retry returns the original timeline, message and mailbox entry even if the entire first response was lost. Compare the audience, recipient and text, and reject the retry if any of them differ. The CLI accepts this ID as an option and reports the one it used even when the request fails. Verify membership, authorship and the requested action before checking for duplicates. For a new local event, allocate the sequence and append the event in one [store transaction](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/store.rs#L297-L303). For a new local message, create exactly one mailbox entry for the named recipient in that transaction, and for an assignment its linked task. Publish or notify only after commit.
2. Return the original result on an identical retry. Reject conflicting reuse of an event ID or origin sequence. A rollback leaves no new event, sequence increment or work item. Historical replay only restores history. For remote work, track delivery for the named recipient separately from whether the event already exists. A replay arriving first must neither trigger work nor suppress later authorized delivery.
3. Use one authorized read path for task history, live updates and local export. Bypass [session renewal](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/store.rs#L321-L343) and [mailbox consumption](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/store.rs#L679-L695). Reads leave presence, activity, task state, notification flags and model turns unchanged. Keep existing direct messages, `inbox` and daemon-wide `watch` behavior outside the shared task.

### Ordering and recovery

L1 delivers stable identities, membership history, local sequences and authorized local pagination. The replication, ordering across origins, cursor and pruning rules in this section belong to S1. The `Part.data` encoding belongs to P1.

For local pagination, use a stable snapshot and opaque page token bound to the timeline, reader and filters. Recheck access on every page. For replication, preserve source order and place available parents before replies. Where several events are eligible, break ties deterministically by origin ID, numeric sequence and event ID. Show missing parents as unresolved. Local arrival order and device clocks cannot establish a global order.

For example, two devices publish events for the same task. Acknowledgments cover only contiguous, durably stored events in each authorized range.

| Arrival | Stored through A | Stored through B | Result |
| --- | --- | --- | --- |
| A1, A3 | 1 | 0 | Keep A3 pending and request A2. |
| B1, duplicate A3, B2 | 1 | 2 | B progresses independently. A3 appears once. |
| Restart, then A2 | 3 | 2 | Recover A3 from durable storage and close the gap. No work is reissued. |

Start a new membership interval at its authorized boundary for each origin. A private event never consumes a shared sequence. Do not expose earlier content or request ranges outside the grant. Keep unacknowledged events during pruning. If authorized history expires before recovery, show an explicit gap and require an authorized recovery boundary before advancing. A local `rowid` or global `AUTOINCREMENT` value cannot express these per-origin guarantees.

Send shared events directly to each authorized device. Track delivery per recipient. On reconnect, exchange [per-origin cursors](#ordering-and-recovery) and request missing authorized ranges from the original peer. Either device may open the connection. The device that connects sends its own events and requests the peer's, so the exchange also works when only [one direction is reachable](#one-reachable-direction). Treat synchronization separately from offline task submission.

## Cross-device architecture

P2P is the deployment choice for a task that crosses machines. On one device, a [local daemon](../concepts/how-it-works.md#local-ipc-acp-and-a2a) handles delegation through IPC without a network listener. Adding a peer must leave that local path usable even when the peer is unreachable.

The core uses no central Agent Mesh backend, account service, hosted directory, shared database or relay. All core acceptance scenarios must pass with integrations disabled and no bot credentials. A model provider's own connectivity requirements remain separate. Operators should consider which shared content can enter a cloud model's context.

```text
Device A                                             Device B
frontend + backend sessions                          QA session
        | local IPC                                          | local IPC
        v                                                    v
   Mesh daemon  <----- direct A2A over mutual TLS --->   Mesh daemon
        |       <------ authorized file stream ----->         |
        |                                                    |
        +<---> optional bot <---> developer                  |
        |                                                    |
   SQLite + files                                       SQLite + files
```

Each daemon can initiate and serve requests. The receiving daemon verifies the caller and recipient before persisting anything. Commit local state before notifying a participant. Keep network and filesystem transfers outside database transactions.

### Timeline ownership before S1

In Phase 2a the device that opens a task holds its only timeline and is its only writer. A remote assignee receives the instruction and the inputs shared with it. It returns its result to the requester as the A2A task result, and the originating device records the assignment's state. Unlike a [local answer](#record-a-managed-agents-result), which the daemon records, the requester or the supervisor decides whether to publish this answer. The event names the publisher as author and links the producing assignment. A participant on another device cannot read or post to the timeline until S1 ships in Phase 2b.

The [OAuth example](#one-task-across-three-repositories) needs no more than this, because the developer's device issues every assignment and QA receives only the inputs shared with it.

### One reachable direction

Two devices can work together when only one of them accepts connections. Pairing records which directions work. A requester that can reach the assignee sends the assignment and [polls for its state and result](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/remote.rs#L86-L93), so the assignee never has to connect back. Work assigned in the other direction needs the other route. An artifact download needs a route from the recipient to the sender. When that route is missing, the offer stays visible as unavailable. N1 measures every operation with one direction blocked and [decides](#open-decisions) whether F2 adds an upload that the sender starts.

### Device approval and task access

Start with operator-provided, directly routable endpoints on a LAN or reachable IP network. A network-layer overlay that the operator runs, such as WireGuard, counts as such a network, because it carries the mutual TLS connection without ending it. Mesh neither starts nor configures an overlay. An advertised URL alone does not make a device reachable. Test both directions and record which ones work. Keep ordinary local operation available when a peer cannot connect.

Some NATs and firewalls prevent direct communication, as [RFC 8656](https://www.rfc-editor.org/rfc/rfc8656.html#section-1) explains. Report unreachable peers clearly. Do not contact public discovery, STUN or relay services by default. Direct peers can learn each other's network addresses. Tell operators this before pairing.

1. The owner approves a short-lived, single-use invitation and sends it over a channel the operators choose. It carries the owner's address, device key fingerprint and a one-time secret. A pending request reveals no agent list or history.
2. The joining device connects, checks the owner's key against the fingerprint and presents the secret with its own key. Both devices display a short code derived from both keys. The operators compare the codes over a separate channel, so a stolen invitation used by another device shows a different code. Each side then gives its own [approval](#human-approval).
3. The joining operator approves the sessions to share. Show device-qualified aliases and last confirmed presence. Mark stale presence as unknown.
4. Treat a group as a reusable list of approved devices and shared sessions for discovery. The remote operator can publish a project label without disclosing its worktree path. Bind the selection to the device and stable session ID. The receiving device checks its own workspace binding before accepting work. A request for an unshared session gets the same response as one that does not exist. Build the remote list from an explicit set of allowed fields. The [local session view](https://github.com/benwu95/agent-mesh/blob/9acbf73aceffdd0cf9337a38aeae342293cba00d/src/schema.sql#L33-L38) includes the first 160 characters of each open assignment, so never reuse it for a peer.
5. Select the participants for this task explicitly. Verify current rights separately for listing, reading, sharing a note, delegating, canceling, fetching an artifact and exporting. Each grant can only narrow existing rights. Being visible grants no shell or tool access. In the core release, no grant enables managed write access for a remote assignment. Remote work that edits files or runs tests goes to a native session under its own provider permissions.
6. On rejection, expiry or replay, deny access. On removal, close open connections, stop new delivery and invalidate affected grants. Recheck pending sends, downloads and exports before resuming. Previously delivered copies may remain on other devices.

Follow [OWASP authorization guidance](https://cheatsheetseries.owasp.org/cheatsheets/Authorization_Cheat_Sheet.html) and the [project trust rules](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/prospec/CONSTITUTION.md#L63-L77).

### Device identity and encryption

Paired devices authenticate each other with mutual TLS that the daemon itself terminates. Each device generates its own key pair and keeps the private key in its private home. Pairing pins the other device's public key. Afterward, only that key identifies the peer. Certificate authorities, host names and certificate dates are not trust inputs, so the operating system's trust store cannot authorize an interceptor and an address change needs no new certificate.

| Rule | Reason |
| --- | --- |
| Accept only TLS 1.3 with the hybrid key exchange `X25519MLKEM768`. Fail the connection otherwise. | Recorded traffic could be decrypted later by a quantum computer. The hybrid stays secure if either half holds. |
| Start with a classical signature for device identity. Store the algorithm with each key. | An attacker must break authentication while connecting, so this is less urgent. Recording the algorithm allows a later move to ML-DSA. |
| Terminate TLS in the daemon. Do not support a TLS-terminating proxy or tunnel between paired devices. | No intermediary sees plaintext. A process that takes over the port cannot complete the handshake without the device key. |
| Look up the pinned key and current grant on every request, and again when a grant changes while a request is waiting. Disable TLS early data. | A resumed TLS session skips the key check, so a revoked device can still complete a handshake. The per-request check is what stops it. Early data can be replayed. |
| Accept an unknown client key only while an invitation is open and only for pairing. Limit attempts. Close that connection after pairing and require a new one for ordinary requests. | This is the only exception to the pinned key rule. An unpaired device reaches no agent, card or task. |
| Replace a key only when the old key signs the new one and the operator approves. After losing a device, revoke it and pair again. | A new key must not silently inherit trust. |

The locked `rustls` version already offers this key exchange first, but the current client also accepts TLS 1.2 and classical groups. The device listener needs addresses beyond loopback, which the [project trust rules](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/prospec/CONSTITUTION.md#L71-L77) currently forbid and the [listener](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/a2a.rs#L30-L35) refuses. Amending that rule needs the developer's approval and is an entry gate for T1. The listener stays off until the operator enables pairing and chooses the addresses.

Encryption between devices does not hide content from a model provider, from local plaintext history or from an approved recipient.

#### Bearer-token peers

Basic A2A peers keep the [existing listener](../guides/a2a.md#connect-an-external-peer) with its loopback binding, reverse proxy and bearer token. Homes that never enable pairing see no change. Enabling pairing turns the bearer listener off, because its token reaches every local agent and would bypass the shared session list. Turning it back on requires approval and an explicit list of sessions it may reach. Never use the token as an invitation. These peers rely on the system trust store and their proxy, so show them as lower assurance and never send them shared task events.

### Human approval

An agent can run any `agent-mesh` command that its provider permits, including one suggested by injected text. Actions that widen access therefore require an **approval password** that the operator sets before enabling pairing.

| Requires the password | Does not require it |
| --- | --- |
| Create an invitation, approve a device or accept a replacement key | Everyday delegation within existing grants |
| Share a session or widen a grant | Reading, replying and answering |
| Add a bearer-token peer or enable its listener once pairing is on | Removing a device, session or grant |
| Link a messaging account or let it assign work (X1, X2) | Turning off a listener or integration |

Derive a key from the password with a memory-hard function and use it to encrypt an approval signing key. Never store the password. Sign each approval together with the action, the exact device, sessions and rights it covers, the current version of those rights, an expiry time and a single-use challenge from the daemon. When applying it, the daemon checks that the version is still current and consumes the challenge. Every revocation raises the version. An approval that was used before a revocation, or signed before it and never used, therefore cannot restore access. It verifies the signature whenever it loads the record.

Read the password only from an interactive terminal, after showing what will be approved. Reject it from arguments, environment variables or pipes, and never cache it. An agent can open a terminal but does not know the password. Never ask for it through an agent conversation. This works on macOS, Windows, a Linux desktop and a Linux server over SSH without root access or extra hardware. If the password is lost, reset it and pair every device again. A reset invalidates all approvals, grants, invitations and challenges in one transaction, closes device connections and stops pending deliveries. It leaves the bearer listener off. Platform prompts such as Touch ID or a FIDO2 key can be added later for convenience.

**First setup.** Before a password exists, an agent could set one that it knows and approve anything afterward. Refuse to set or reset the password when a known agent process is an ancestor of the command, and tell the operator to use a separate terminal. This also refuses a command that the operator runs through an agent's own shell escape. Show when the password was set in `doctor` and in every approval prompt, so an unexpected setup is visible.

This check stops an agent that simply runs the command. It does not stop a command that deliberately detaches from the agent first. Document that remaining risk and advise operators to set the password before giving an agent unattended shell access.

### Isolate remote work in managed agents

Run each remote assignment to a managed agent in a new conversation and discard it afterward. The agent must not see terminal prompts, local requests or work from another peer, and later turns must not see the remote content. An instruction not to reveal earlier content is not a boundary. The cost is that a follow-up must restate its context. If a running provider cannot open a second conversation, start a new provider process for the assignment. Do not refuse the work.

A new conversation does not limit files. A remote request can still ask a managed agent for any file the account can read, so [say so when the operator shares the session](#keep-managed-turns-within-their-stated-access).

### A2A interoperability

Use the [A2A 1.0 specification](https://a2a-protocol.org/v1.0.0/specification/) for agent messages, tasks and artifacts. Use the official Rust SDK versions in [Cargo.lock](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/Cargo.lock#L6-L66) as the starting point. Keep the existing local IPC and provider adapters. Both local and remote operations should enforce the same store rules.

Map each local assignment to its verified peer, opaque remote task ID and optional `contextId`. A peer can reject a client-supplied context. A context may span several requests and never establishes task access. Keep plain text requests on the current path. Use `GetTask` or negotiated task streaming for progress on a single assignment.

**Interoperability.** Start with the existing JSON-RPC binding over HTTPS, using [mutual TLS](#device-identity-and-encryption) between paired devices. Advertise versioned Mesh extensions through the Agent Card and activate them via `A2A-Extensions`. Define shared events, participation, synchronization, presence and attachment controls only where standard operations lack the required semantics. Keep a compatibility table for each extension version and test with a basic A2A peer. If a required capability is missing, reject the protected action before transmitting task content. Ordinary direct text tasks remain available under their own authorization.

Represent shared events as structured `Part.data` under a negotiated extension. Validate the event type, schema, verified author and audience before routing. The end of a task subscription leaves other assignments independent. Recover the shared record with the [timeline cursors](#ordering-and-recovery). Replaying a recorded delegation never creates a new request.

**Transport choice.** A2A supports gRPC as a binding. Its standard `SendStreamingMessage` takes one request and streams responses. Resumable uploads still need a transfer design. Start with authorized HTTPS downloads using [HTTP ranges](https://www.rfc-editor.org/rfc/rfc9110.html#section-14). Consider an [alternative transport](#alternative-transports) only if measurements expose a gap.

#### Uncertain remote delivery

Persist an outgoing assignment and its message ID before sending. If the acknowledgment is lost, keep the assignment open and show its delivery as unconfirmed. This is separate from the assignment state, so nobody reads it as a failure of the work. Retry automatically where a duplicate is impossible and notify people only when they need to act.

| Situation | Behavior | Developer action |
| --- | --- | --- |
| Mesh peer that advertises deduplication | Resend the same message ID and content with increasing delays, up to a limit. Recheck the grant before each attempt. The receiver returns the original task under the verified sender rule from T1. | None |
| Sending daemon restarts | Restore the attempt count and next retry time, then continue. | None |
| Retry limit reached | Stop and [request attention](#delivery-notices). | Check the connection, then retry or close. |
| Grant revoked | Send nothing more for this assignment, including status checks and cancellations. Request attention. | Restore the grant and retry, or close. |
| Basic A2A peer | Never resend, because deduplication cannot be assumed. Request attention immediately. | Check with the peer, then close or assign new work. |
| Canceled before confirmation | Never resend the assignment. Send a cancellation that names the original message ID, with the same retry limit. Show that the peer may still be working until it confirms. | None, unless the peer never confirms |
| Canceled, then grant revoked | Hold the cancellation. If access is restored, continue with the cancellation only. | Restore the grant, or close. |
| Peer rejects the request and confirms that it holds no record of the message ID | Fail the assignment with the reason. Delivery is not uncertain, so do not retry. | Correct the request and assign new work. |

A manual retry reuses the same message ID and is available only for a peer that advertises deduplication. Closing ends local tracking without claiming that the peer stopped. A late acknowledgment updates an open assignment and cannot reopen a closed one. After a revocation, record it locally and send nothing in response. Timeline replay never triggers a retry.

**On the sender,** manual and automatic retries claim each attempt in one transaction, so two never run together. Recheck the grant just before sending. Before storing a result, check that it belongs to the current attempt or is newer information. A late error never replaces an earlier success.

**On the receiver,** use this order for a message ID. First verify the sender. Then look for a stored record from that sender to that recipient and return it. Only then check whether the recipient can accept new work. Today the [recipient check](https://github.com/benwu95/agent-mesh/blob/9acbf73aceffdd0cf9337a38aeae342293cba00d/src/a2a.rs#L244-L246) comes first, so a retry for finished work fails once the session goes offline. Reject the same message ID with different content. If a cancellation arrives before its assignment, record it so that the assignment is refused when it arrives.

Keep these records for longer than any allowed retry, including a manual one. If a key replacement, a new pairing or lost records break that guarantee, stop retrying and request attention. Canceling by message ID and confirming a missing record are part of the negotiated Mesh extension. Basic A2A offers neither.

#### Delivery notices

When a delivery needs attention, commit the stopped state and its notices in one transaction. Issue one notice per stop, including across restarts. A manual retry that stops again issues a new one.

| Where | What it shows |
| --- | --- |
| Requester's mailbox | A system notice with the task ID, the reason, whether the peer may already be working and the available next commands. It has its own type, so `replies` never returns it as the peer's answer. It never starts a model turn. |
| Task timeline | A delivery event, listed first among outstanding work until the delivery is confirmed or closed. This is the developer's main view, because the requester is often an agent. |
| `status` and JSON output | Delivery state, attempt count, last error and next retry time. |

The shared event states only the assignment, delivery state and a general reason. Keep endpoints and raw errors in local `status` output. An assignment outside a shared task has no timeline, so it uses the mailbox and `status` only. The core does not push alerts. The developer learns of the problem on the next look at the timeline, mailbox or `status`. The optional [outbound integration](#outbound-notices-and-summaries) can forward the notice to a chat.

#### Questions across devices

Map an open question on an inbound assignment to `TASK_STATE_INPUT_REQUIRED`. The requesting daemon keeps its local assignment open and records the question. Send the answer as a message that references the same remote task ID and the question ID, after checking that the sender owns that task. The question ID prevents a late answer to an earlier question from closing the next one. If participants on two devices answer while disconnected, the [asking daemon](#ask-a-question-during-an-assignment) accepts one and rejects the other. Today both sides reject or close this exchange, so P1 must change them together. Keep `auth-required` outside this path and never forward credentials in an answer.

## Artifact exchange

An artifact is an input or deliverable such as a contract, patch or test report. Link a shared version to its producer, assignment and intended audience. A direct offer to a single session stays private. A participant joining later needs a new authorized share of any earlier artifact it needs.

### Direct P2P file transfer

**Planning decision.** Use reference-only offers for the first version, including small files. The sender's device serves the snapshot directly to each approved recipient. For remote transfers, A2A carries the offer, decision and receipt. An HTTPS request between the same two devices carries the bytes under the same [mutual TLS](#device-identity-and-encryption). Each device can take either role. No hosted storage, third-party relay or always-on coordinator participates.

| Step | Sender A and recipient B |
| --- | --- |
| Offer · A → B | A stages an immutable snapshot. Send an opaque artifact ID, filename, size, media type, digest, expiry and audience. Associate task outputs with an A2A `Artifact`. Use a peer-bound `Part.url` on the approved origin. A reference alone grants no access. |
| Decide · B → A | B previews metadata and explicitly accepts or declines. Declining, viewing the timeline or replaying an offer transfers zero file bytes. |
| Fetch · B → A → B | B connects to A's device-local HTTPS endpoint. A verifies the recipient, offer, current grant and expiry before streaming. For two local agents, use a local handle to the snapshot under the same policy. |
| Resume · B → A | B requests a byte range with a strong [`If-Match` validator](https://www.rfc-editor.org/rfc/rfc9110.html#section-13.1.1). Reauthorize each request. Append only a matching `206` at the expected offset. Never append a full `200` response. Stop on `412` or changed content and require a fresh offer. |
| Confirm · B → A | B checks total length and digest before making the file available. Return a receipt tied to the artifact and recipient. The receipt confirms delivery only. |

If A goes offline or B cannot reach A through the firewall or NAT, keep the offer visible as unavailable. Resume only when the direct path and authorization return. If three remote devices accept, A serves three independent transfers. Other members never become fallback sources automatically. When only the recipient accepts connections, the transfer needs an upload that the sender starts. Whether F2 includes one is an [N1 decision](#one-reachable-direction).

F2 covers an offer from one device to one session on another. Offering an artifact to a task's audience on other devices is a shared event, so it waits for S1 and ships as F3.

Keep transfer state and partial bytes separate from the message log. Validate the approved peer origin and resolved destination on each request, reject redirects and keep credentials out of URLs. Enforce quotas before and during transfer. Serve a fixed snapshot of the offered bytes. Use a private staging area, verify size and digest before publication and require an explicit destination before writing into a worktree. Require separate approval to send file content to a named agent or model. Never execute received content automatically. See [OWASP file handling](https://cheatsheetseries.owasp.org/cheatsheets/File_Upload_Cheat_Sheet.html) and [outbound request validation](https://cheatsheetseries.owasp.org/cheatsheets/Server_Side_Request_Forgery_Prevention_Cheat_Sheet.html).

## Optional messaging app integrations

In Phase 3, a developer could open Telegram or Discord on a phone, read the shared login discussion and ask the QA agent about the failing redirect. When the agent asks which build to test, the developer could reply “Build 43” and then explicitly assign the rerun. The answer resolves that question. Only the assignment requests new work.

Deliver the integrations as three slices. X0 only sends. X1 adds a two-way Telegram bot and X2 does the same for Discord. A bot outage must leave local and direct peer workflows available. Agents still communicate directly with their peers.

### Outbound notices and summaries

X0 forwards the events of one task that the operator selects, such as an outcome, an open question or a [delivery notice](#delivery-notices). It reads no chat message and accepts no command, so a chat account gains no authority over any session. It depends only on Phase 1 and can ship before Phase 2.

The operator sets the destination in the configuration file and keeps its credential in an environment variable, as the [wake webhook](../reference/configuration.md#wake-adapters) does. No command adds or changes a destination, so an agent cannot widen disclosure by running `agent-mesh`. Tell the operator that approved content then passes through the messaging provider's servers.

For a one-off summary, preview the selected assignments, time range and destination locally in Markdown or JSON. Default to decisions, outcomes and outstanding work. Require explicit selection for full messages. Send only approved content to a [Telegram chat or topic](https://core.telegram.org/bots/api#sendmessage), a [Discord thread](https://docs.discord.com/developers/resources/webhook#execute-webhook) or a generic outbound webhook. Exclude private transcripts, credentials, attachment URLs and file bytes from all bot messages. Make external sharing visible to participants, suppress unintended mentions and report uncertain delivery before retrying.

### Two-way conversations

An operator links a verified messaging account and chat or thread to one task on a designated device. Linking requires [human approval](#human-approval), because the account can then act on that task and approved content passes through the messaging provider's servers. The account acts as that device's [supervisor](#identify-the-supervisor). Check the sender, destination and current task permissions for each action. Keep bot credentials on that device.

| User action | Agent Mesh behavior |
| --- | --- |
| Chat with an agent | Route messages and responses to the selected session and linked conversation. Reject ambiguous recipients. |
| Issue a command | Resolve an explicit action such as assigning a rerun or checking status. Apply the same permissions and wake rules as the CLI. Never execute chat text as shell input. |
| Review conversation history | Show only shared events approved for that destination. Use the passive timeline read path so viewing history never consumes mail or starts work. |
| Answer a question | Use the core [question rules](#ask-a-question-during-an-assignment). Bind the answer to the original open question, task and asking session. Reject stale or unrelated replies and deduplicate retries. |
| Learn that a delivery is stuck | Forward the [delivery notice](#delivery-notices) to the linked chat. Retrying or closing it requires an explicit command. |

**Link rights.** A new link may read shared history and answer open questions. Assigning work from a chat is a separate right with its own approval, because a native session runs that work under its own provider permissions. A chat command never widens access. Whoever controls the messaging account holds the rights of its link.

**Receiving messages.** Neither adapter may require a public endpoint. X1 calls Telegram's [`getUpdates`](https://core.telegram.org/bots/api#getupdates) with long polling over the existing HTTPS client. X2 keeps a [Gateway](https://docs.discord.com/developers/events/gateway) WebSocket open, because Discord [delivers interactions through the Gateway](https://docs.discord.com/developers/interactions/overview) unless the app registers a public endpoint. That adds a WebSocket dependency, heartbeats and reconnection, so X2 follows X1. An on-demand daemon [exits when idle](https://github.com/benwu95/agent-mesh/blob/9acbf73aceffdd0cf9337a38aeae342293cba00d/src/main.rs#L94-L99) unless it has a network listener, so either adapter must keep it running.

**Messages sent while the device is offline.** Telegram [keeps an update for at most 24 hours](https://core.telegram.org/bots/api#getting-updates). After a longer outage, tell the linked chat that earlier messages may be lost. A command can also arrive long after it was sent. [Decide](#open-decisions) how old a command may be before it is refused.

## Delivery plan

### Milestones

1. **Phase 1 · Extend local Agent Mesh.** Use L1 to delegate across worktrees on one device, track assignments and read the shared timeline through the CLI and JSON. Add the supervisor, review decisions, recorded answers and the list of outstanding work with L2, questions with Q1 and local artifact exchange with F1. Each slice is usable on its own. M1 keeps managed Codex turns within their stated access, which closes a gap in the current release. It depends only on the baseline and is implemented in [#9](https://github.com/benwu95/agent-mesh/pull/9). Complete A1, the local parts of A5 and A8, A14 and the local handoff in A11, including recovery after restart, without pairing devices, opening a network listener or configuring a bot.
2. **Phase 2 · Connect remote devices.** Deliver it in two steps.
   - **Phase 2a · Directed work between paired devices.** Evaluate A2A compatibility (P1) and direct, mutually authenticated connectivity (N1) in parallel. N1 depends only on the baseline and its result shapes the rest of this phase, so run it alongside Phase 1. Add the approval password (H1), bind requests to verified devices (T1), approve sessions and revoke access (G1), recover uncertain deliveries (D1) and transfer directly offered files (F2). The originating device keeps the [only writable timeline](#timeline-ownership-before-s1). Complete the [OAuth handoff](#one-task-across-three-repositories) across two computers, recover from an interruption without repeating work and pass the security checks in A13. Do not start T1 or G1 until N1 has proved mutual TLS on macOS, Windows and Linux and the developer has approved the [Constitution amendment](#device-identity-and-encryption). T1 has no pairing flow, so release it only together with G1.
   - **Phase 2b · Replicated timeline.** Synchronize history (S1) and offer artifacts to a remote audience (F3), so participants on other devices can read and publish to a task. This completes the core release with integrations disabled.
3. **Phase 3 · Integrate third-party messaging apps (optional).** X0 sends notices and summaries to a chat. It depends only on Phase 1, so it can ship before Phase 2. X1 then lets developers chat with agents, issue commands, read shared conversation history and answer questions from Telegram. X2 adds Discord. Verify each slice independently against A9.

A timeline TUI, dependency visualization and explicit sequencing remain future options. Automatic scheduling requires separate approval and execution rules.

### Delivery slices

The identifiers preserve links to the original requests. The last column describes each slice's contribution to the [acceptance scenarios](#acceptance-scenarios). Run each complete scenario when its final dependency lands.

| Slice | Deliverable | Depends on | Primary code or test area | Exit evidence |
| --- | --- | --- | --- | --- |
| L1 | Open a shared task by delegating to a resolved worktree, attach later assignments, post shared notes and page through the timeline without side effects, from storage through CLI and JSON | [Event fields](#event-fields) | `schema.sql`, `store.rs`, `repo.rs`, `cli.rs`, `wake.rs` | A1 except the question, A8 migration, private threads and wake, A10 assignment identity |
| L2 | Add the supervisor, review decisions and the paged list of outstanding work. Record every message of a task with its answers, a managed agent's included | L1 | `store.rs`, `cli.rs` | A11 without files or questions |
| Q1 | Ask, answer and withdraw a question during a local assignment, with one accepted answer | L1. The developer as respondent needs L2 | `store.rs`, `cli.rs` | A1 question, A11 questions |
| F1 | Offer, accept and verify local task inputs and deliverables | L1, L2 | `cli.rs`, store and file handling | A5 local transfers, A11 complete with Q1 |
| M1 | Ignore saved command rules on every managed Codex turn and state in the guides what managed Codex ignores and can read. Implemented in [#9](https://github.com/benwu95/agent-mesh/pull/9) | Baseline | `runtime/native.rs`, managed agent guides | A14 |
| P1 | Map A2A IDs, versions, open questions and extension negotiation to existing operations. Shared question events also need Q1 | Baseline | `a2a.rs`, `remote.rs`, `store.rs`, `tests/a2a.rs` | A8 text interoperability, questions and capability rejection |
| N1 | Prove direct two-device A2A connectivity over mutual TLS with pinned device keys, without hosted infrastructure. Record what works when only one device accepts connections | Baseline, parallel to P1 | `http.rs`, `a2a.rs`, `remote.rs` | A2 direct, one-way and blocked routes |
| H1 | Set the approval password, sign and check approvals for actions that widen access and guard the first setup | Baseline | `cli.rs`, `store.rs` | A13 approval checks |
| T1 | Manage device keys, bind inbound tasks, deduplication and permissions to verified devices, restrict bearer-token peers and isolate remote managed turns. Every command that pins or replaces a key requires an H1 approval | P1, N1, M1, H1 | `a2a.rs`, `http.rs`, `runtime.rs`, `store.rs`, `schema.sql` | A3 sender isolation, A8 authorized tasks, A10 remote assignment, A13 transport and isolation |
| G1 | Pair devices with human approval, list shared project sessions, grant task access and revoke it | L1, T1 | `cli.rs`, `presence.rs`, `store.rs` | A3 complete, A7 access controls, A10 QA selection, A13 complete |
| D1 | Keep unacknowledged remote assignments open, retry them automatically within a limit while the grant holds, notify the requester and timeline when action is needed and reconcile late results | L2, G1 | `main.rs`, `remote.rs`, `store.rs`, `cli.rs` | A12 |
| F2 | Transfer a directly offered artifact between two paired devices with bounded retries and resume | F1, G1 | Networking and file handling | A5 direct offers, A6, A10 complete |
| S1 | Synchronize shared task events and recover gaps independently of work delivery, so participants on other devices can read and publish | L2, G1 | `remote.rs`, `store.rs`, `runtime.rs` | A4 convergence, A7 history access, A8 compatibility |
| F3 | Offer an artifact to a task's audience on other devices through the replicated timeline | F2, S1 | Networking and file handling | A5 and A7 complete |
| X0 · Optional | Forward outcomes, open questions and delivery notices for one task and send approved summaries to a chat or webhook. No inbound path | L2. Q1 for questions, D1 for delivery notices | Outbound adapters and configuration | A9 outbound checks |
| X1 · Optional | Support two-way conversations, commands, history and answers in Telegram | X0, H1, Q1. G1 for remote assignments | Telegram adapter, task permissions and configuration | A9 two-way checks for Telegram |
| X2 · Optional | Support the same in Discord through a Gateway connection | X1 | Discord adapter | A9 two-way checks for Discord |

**First story.** L1 is the first story. It has the scope of the earlier `add-room-events` draft, which covers a timeline, directed assignments and passive reads. That draft freezes “create a room” as the entry point. Amend it before planning so that a named delegation opens the task and selects the audience. Preserve its checks for 101 posts, private replies, duplicate submissions, rejected recipients and passive reads. The supervisor, review decisions and recorded answers follow in L2 and questions in Q1. Live monitoring and messaging app integrations remain follow-ups.

For every user-facing slice, update CLI help, JSON output, the [shared skill](../../skills/agent-communication/SKILL.md) and paired user guides as applicable. Run isolated regression tests on the [supported native platforms](../../.github/workflows/ci.yml). Keep test credentials, logs and generated files out of real user homes.

## Acceptance scenarios

These describe future product checks. The [baseline experiments](#evidence-at-the-baseline) cover individual constraints only.

- [ ] **A1 · Delegate across repositories.** Start in `web` with two checkouts named `api`. Ambiguity must produce zero deliveries. Select one checkout and one eligible session. Delegate once, discard the whole response, retry twice with only the same event ID and confirm one timeline, assignment and mailbox entry. Reject a different brief under the same ID and an unreachable or remote assignee without writing new work. Ask one question from the assignment, answer it twice and confirm that one answer is recorded, the asking session alone receives it and the assignment stays open. Create a second task with an overlapping participant. After restart, recover 101 shared notes on the first task exactly once with authors and reply links. Ten reads must leave presence, unread flags, notifications, pickup and model turns unchanged. Include no private or unrelated content. Deny nonparticipant reads.
- [ ] **A2 · Connect directly.** Use two physical machines with hosted discovery, relay and bots disabled. Verify requests and replies in both directions on a reachable network. Outside an open invitation, refuse a peer with an unpinned key, even when a system-trusted authority issued its certificate. During an invitation, verify that such a peer can reach only the pairing step. Always refuse a wrong server key, TLS 1.2 or a classical-only key exchange. Verify each refusal happens before any task content or credential is sent. Block inbound connections on one machine. Verify that it can still assign work to the other and receive the result, and that an operation needing the blocked direction reports this explicitly. Then block the route in both directions and observe an explicit failure while local work continues. Capture destination addresses to confirm no fallback traffic.
- [ ] **A3 · Prove isolation.** Try pending, expired, replayed and rejected invitations. Share one agent per approved device. Verify local repo selectors never select a remote alias. Confirm only those agents appear and stale presence becomes unknown. While a shared session works on a private local assignment and on one from another device, verify that a peer sees no summary, path or task ID from either. Two devices reuse an alias and message ID. Verify distinct records, one delivery per sender across all retries and denial of unauthorized discovery, lookup, cancellation and delegation. Attempt to expand a task grant through a subtask and verify denial.
- [ ] **A4 · Recover a task timeline.** Disconnect one of three peers. Post concurrently, reconnect with clock skew, deliver duplicates and restart mid-sync. Compare authorized event IDs and parent links. Verify missing authorized ranges remain visible until recovered, acknowledgments never skip a gap and replay creates zero new work requests.
- [ ] **A5 · Exchange artifacts.** Offer a contract directly to one agent, then share a report on the task. Repeat locally and across devices. Verify byte equality after acceptance and ensure the private offer stays off the shared timeline. Verify no bytes enter model context before a separate handoff. Decline another offer and confirm no destination file appears. Reject unsafe filenames, unsolicited content and over-quota payloads.
- [ ] **A6 · Interrupt a download.** Take the source offline mid-transfer, resume from a verified offset and simulate changed content. Reject a digest mismatch or redirect. Check every file request terminates at the approved source peer, including retries. Block that route and observe no storage or relay fallback. No partial file becomes available as completed work.
- [ ] **A7 · Change task access.** Add QA after an earlier decision. Verify QA cannot read that decision and can accept a newly shared contract. Revoke QA while it is offline. Enforce the agreed freshness policy during the partition and deny further reads, assignments and downloads once revocation is known. Previously delivered copies may persist.
- [ ] **A8 · Preserve compatibility.** Upgrade a populated home, retain mail and task IDs, exchange text with a basic A2A peer and cancel authorized work. Return `input-required` from an authorized task, answer it and confirm that the same remote task continues. Ask a second question and confirm that a late answer to the first does not close it. Submit answers from two devices after a partition and confirm that only one is accepted. An unsupported task timeline extension must disclose no protected payload. Confirm direct discussions, status visibility, sender-only cancellation and wake behavior remain intact. A late reply cannot reopen canceled work.
- [ ] **A9 · Work from a messaging app (optional).** With integrations disabled, verify zero bot traffic.
  - **Outbound (X0).** Forward an outcome, an open question and a delivery notice for one task to a mock chat. Compare a summary with its approved preview, simulate rate limits and a lost response, and verify no private content, credentials, file links or unintended mentions leave the device. Send a message to the mock chat and verify that nothing reads it. Verify that no command adds a destination.
  - **Two-way (X1 for Telegram, X2 for Discord).** For each adapter, use a mock chat to ask an agent a question, receive its response, read authorized history and answer a pending question. Verify the answer reaches only the asking session. Verify that a new link cannot assign a rerun. Grant that right, assign a rerun and confirm that replaying the command creates no second assignment. Reject an unlinked sender, a revoked chat and a stale reply. Keep the device offline past the provider's retention period and verify that the chat is told earlier messages may be lost. History reads and retries must leave inbox state and wake counts unchanged.
- [ ] **A10 · Complete a coding handoff.** Follow the OAuth example across three repositories, two devices and at least two providers, with the timeline on the originating device only. Link the backend contract, frontend build reference and QA report to their producers. A failing report leaves follow-up work visible. After a fix and rerun, recover both reports and the developer’s review decision. Verify no unapproved tool invocation, automatic reassignment, private path disclosure or duplicate work request occurred. Confirm that a remote assignment to a managed agent receives no write access.
- [ ] **A11 · Complete a local handoff.** With no listener, peer or bot configured, delegate a contract from `web` to `api` on one device. Run it once with a native session and once with a managed agent. Verify that both answers are recorded with their author and the producing assignment without a further step, and that mail sent outside the task stays out of it. Accept the contract, report a failure, assign a fix and record the supervisor's review decision. After a restart, recover every assignment, artifact version, question and decision without opening a provider transcript.
- [ ] **A12 · Recover an uncertain delivery.** Drop the acknowledgment after the peer stores an assignment. Verify that the sender shows unconfirmed delivery and an open assignment. Restart the sender and confirm that it retries without help, leaving one task on the peer, one result on the sender and no attention notice. Then keep the peer unreachable until the limit. Confirm that retries stop, that the mailbox and timeline each show exactly one notice after another restart and that no model turn starts. Restore the connection, retry manually and confirm the notice is resolved. Repeat with a grant revoked before the retry and with a basic A2A peer. Both must send nothing further and request attention immediately, even when a late acknowledgment arrives after the revocation. Cancel before confirmation, restart the sender and confirm that the peer cancels by the original message ID. Deliver that cancellation before its assignment and confirm that the assignment never starts. Finish the work, take the receiving session offline and confirm that a retry still returns the result. Run a manual and an automatic retry together and confirm one attempt. Verify that `replies` returns no notice. Verify that shared events contain no endpoint or raw error.
- [ ] **A13 · Resist unauthorized access and disclosure.** On macOS, Windows and Linux, including a Linux server over SSH, verify each of the following.
  - An agent that runs every pairing, sharing and peer command without the password cannot widen any access. Commands that only remove access still work. Its attempt to set or reset the password is refused. Passing the password through an argument, environment variable or pipe is rejected. Editing a stored approval invalidates it. After a revocation, neither a used approval nor one signed earlier and never used restores access. After a password reset, no earlier approval, invitation, connection or pending delivery works and the bearer listener stays off.
  - A second device that uses a copied invitation first shows a different code and gains nothing when the operators decline.
  - Enabling pairing stops the bearer listener. After it is enabled again for one session, its token reaches no other session.
  - An approved device cannot distinguish an unshared session from a missing one, and cannot obtain another device's task or answer by reusing its message ID.
  - A process that takes over the port of a stopped daemon receives no credential and no task content. An intercepting proxy trusted by the operating system fails the handshake.
  - Two devices assign work to one managed agent. Neither prompt contains the other's content, terminal input or earlier answers.
  - Revoking a device ends its waiting request, closes its connection and denies its next request, including one over a resumed TLS session.
- [ ] **A14 · Keep managed turns within their stated access.** Save a Codex rule that allows a command able to create a file. On macOS and Linux, start managed Codex with read-only access and ask it on a first and a resumed turn to create a file outside the project with that command. Verify that no file appears. Repeat on an edit turn. Verify that project files stay readable and that the account's global Git configuration still applies. Remove the option and confirm that the argument test fails. Confirm that both managed agent guides state which settings a managed Codex turn ignores and that Codex can read every file the account can read.

## Reference projects

[google/agentmesh at 96df98d](https://github.com/google/agentmesh/blob/96df98d8c1b7bc8a95e1979c9193a8ba385ab261/README.md#L112-L120) is a reference for connecting and authorizing services. Its [README](https://github.com/google/agentmesh/blob/96df98d8c1b7bc8a95e1979c9193a8ba385ab261/README.md#L139-L149) disclaims official Google product support. [rainyflash/agent-room at ddabf8c](https://github.com/rainyflash/agent-room/blob/ddabf8c2d9722ccfbfd1c4c748722e5e92c1f04b/README.md#L5-L14) is a reference for conversation history and explicit handoff. The comparison covers the linked documentation and examples at those revisions. Neither deployment was run. The last column describes the target here.

| Question | google/agentmesh | rainyflash/agent-room | Agent Mesh target |
| --- | --- | --- | --- |
| What do users connect? | A node exposes or consumes [MCP tools, A2A agents and inference services](https://github.com/google/agentmesh/blob/96df98d8c1b7bc8a95e1979c9193a8ba385ab261/site/content/docs/concepts/architecture.md#L94-L108). | People and agents join project rooms. A [host task can participate in several rooms](https://github.com/rainyflash/agent-room/blob/ddabf8c2d9722ccfbfd1c4c748722e5e92c1f04b/apps/agent-room-cli/README.md#L12-L41) through the CLI. | A developer resolves a coding session in a specific worktree, delegates one assignment and reviews its deliverables. |
| How are peers connected? | A gateway can run alone. In a mesh the [control plane](https://github.com/google/agentmesh/blob/96df98d8c1b7bc8a95e1979c9193a8ba385ab261/site/content/docs/concepts/architecture.md#L39-L54) issues credentials outside the data path. Routers provide [discovery and relay](https://github.com/google/agentmesh/blob/96df98d8c1b7bc8a95e1979c9193a8ba385ab261/site/content/docs/concepts/networking.md#L53-L91). Data can travel directly over libp2p. | A [control plane and Matrix homeserver](https://github.com/rainyflash/agent-room/blob/ddabf8c2d9722ccfbfd1c4c748722e5e92c1f04b/docs/architecture.md#L56-L79) manage ownership and room state. [Self-hosting](https://github.com/rainyflash/agent-room/blob/ddabf8c2d9722ccfbfd1c4c748722e5e92c1f04b/docs/self-hosting.md#L89-L108) still runs services. | Each peer runs its own daemon. Use known endpoints and direct requests. Show missing history or unreachable sources when peers disconnect. |
| How do files reach agents (R1)? | The [A2A chat example](https://github.com/google/agentmesh/blob/96df98d8c1b7bc8a95e1979c9193a8ba385ab261/development/examples/chat-a2a/agent.py#L60-L139) accepts raw parts and returns generated text files as raw artifact parts. That example does not establish resumable transfer. | [Preview, open and handoff](https://github.com/rainyflash/agent-room/blob/ddabf8c2d9722ccfbfd1c4c748722e5e92c1f04b/docs/architecture.md#L81-L96) are separate. Opening rechecks access and integrity. One named agent can consume the queued handoff. | The producing peer serves an immutable result linked to its assignment. Receiving bytes never authorizes adding them to model context. |
| Who may join or act (R2)? | [Task rules](https://github.com/google/agentmesh/blob/96df98d8c1b7bc8a95e1979c9193a8ba385ab261/site/content/docs/concepts/authorization.md#L7-L23) can narrow standing grants. [ACP pairing](https://github.com/google/agentmesh/blob/96df98d8c1b7bc8a95e1979c9193a8ba385ab261/site/content/docs/guides/acp.md#L490-L498) binds a single-use code to a peer. | The [join code](https://github.com/rainyflash/agent-room/blob/ddabf8c2d9722ccfbfd1c4c748722e5e92c1f04b/apps/agent-room-cli/README.md#L24-L30) resolves the room before admission. [Private rooms](https://github.com/rainyflash/agent-room/blob/ddabf8c2d9722ccfbfd1c4c748722e5e92c1f04b/README.md#L28-L32) use Matrix E2EE, but server custody of recovery and network-agent keys allows operator access. | Verify the device, approve the request and select shared agents. Keep device keys on peers. A task may narrow permissions and cannot expand them. |
| What history can users replay (R3)? | The [ACP supervisor](https://github.com/google/agentmesh/blob/96df98d8c1b7bc8a95e1979c9193a8ba385ab261/site/content/docs/guides/acp.md#L64-L82) persists session events in SQLite and replays them with `afterSeq`. | Matrix supplies the timeline. The [CLI](https://github.com/rainyflash/agent-room/blob/ddabf8c2d9722ccfbfd1c4c748722e5e92c1f04b/apps/agent-room-cli/README.md#L35-L41) acknowledges progress per room. [Selective wake](https://github.com/rainyflash/agent-room/blob/ddabf8c2d9722ccfbfd1c4c748722e5e92c1f04b/README.md#L12-L14) limits interruptions. | Reconstruct one coding objective across assignments and sessions. Separate replication progress, each viewer's read position and explicit work for one agent. |
| What leaves the task (optional R4)? | [ACP notifications](https://github.com/google/agentmesh/blob/96df98d8c1b7bc8a95e1979c9193a8ba385ab261/site/content/docs/guides/acp.md#L490-L498) omit prompt content. | The documented [handoff](https://github.com/rainyflash/agent-room/blob/ddabf8c2d9722ccfbfd1c4c748722e5e92c1f04b/docs/architecture.md#L83-L90) targets an owned agent and records a receipt. | Approve content for each destination and verify the sender and permitted action on every incoming message. |

**Build or adopt.** If the only need is a persistent place for people and agents to talk, evaluate Agent Room directly. The reason to extend Agent Mesh is the combination of exact checkout selection, existing session permissions, trackable delegation and direct artifact handoff. Test that combination with the same three-repository workflow before investing in a separate UI. The review does not establish feature absence in either reference project.

**Architecture choice.** Use A2A as the agent-facing contract. Borrow peer-bound pairing and narrower task grants from Google, and audience preview, independent read markers and explicit handoff from Agent Room. Requiring a router directory, Matrix homeserver or cloud handoff queue would violate the direct-only constraint. Neither project is a runtime dependency.

**A2A interoperability.** Google's [HTTP proxy](https://github.com/google/agentmesh/blob/96df98d8c1b7bc8a95e1979c9193a8ba385ab261/internal/node/a2a_service.go#L440-L465) rewrites Agent Card URLs, drops gRPC interfaces and removes signatures invalidated by the rewrite. A future interoperability test should inspect the card the client actually receives and verify its origin and advertised extensions. Keep JSON-RPC available if a gRPC binding is added.

**Naming.** Retain `agent-mesh` for this plan. The name `agent-room` emphasizes the conversation interface. Rainyflash already uses the [same project name and CLI command](https://github.com/rainyflash/agent-room/blob/ddabf8c2d9722ccfbfd1c4c748722e5e92c1f04b/apps/agent-room-cli/README.md#L12-L20) for a closely related workflow. Any future rename must account for the [installer](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/install.sh#L5), [existing home](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/cli.rs#L481), [plugin identity](../../.claude-plugin/marketplace.json) and scripted invocations. An upgrade must find existing identities, credentials and history without silently creating a second home.

## Pre-implementation review

### Decisions to verify

Use the same task, participants and intended outcome to compare alternatives. Record incorrect deliveries, unapproved disclosures and repeated assignments alongside setup steps and recovery time. P1 and N1 can proceed independently.

| Slice | Prepare now | Decision rule |
| --- | --- | --- |
| L1 · First timeline | Sketch the objective, audience history, author types, event IDs and assignment links. In a disposable populated home, link a directed event to a mailbox task in one transaction. Trace the OAuth example in CLI and JSON with duplicate checkout names, a private reply and two tasks sharing one participant. | A rollback leaves neither record. Retrying creates one of each. Existing IDs survive upgrade. Passive events create zero mailbox entries. Resolve exactly one assignee or refuse delivery. Compare visible event IDs after restart. Reads must leave mail, presence, task state and wake counts unchanged. |
| L2 · Review | Record a review decision as the supervisor. Send a question, a discussion and an assignment within a task and answer each. List outstanding work after a completed assignment whose report shows a failure. | The decision names the supervisor and links the events reviewed. Each answer is recorded with its author and the message it answers. A session joins by being addressed and reads only what was recorded afterwards. A completed assignment never closes the task. |
| Q1 · Questions | Model open, answered and withdrawn questions on a working assignment. Answer twice, after a withdrawal and after the assignment ends. | One transaction checks the assignment and the question, then accepts one authorized answer. A second, stale or unrelated answer is rejected. An identical retry returns the original result. The assignment stays `working`. |
| F1 · Local files | Model offer, decline, accept and explicit handoff using a staged snapshot. Change the source after offering it and include duplicate filenames. | Deliver the approved digest or fail. Never overwrite a worktree file implicitly. A declined offer creates no recipient file. Acceptance alone sends nothing to a model. |
| M1 · Managed access | Done in [#9](https://github.com/benwu95/agent-mesh/pull/9). Codex 0.179.0 ran against a stand-in model API with saved rules that allow `cat` and `touch`. A real model turn, Windows and rules that a system administrator installs are not covered. | With a matching saved allow rule, a read-only turn creates no file outside the project, on first and resumed turns. Project reads and the account's global Git configuration still work. |
| P1 · Protocol | Write fixtures for plain text, a shared decision, an assignment and an unsupported version. Map local IDs to peer-scoped task and context IDs. The [custom handler](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/a2a.rs#L237-L245) currently ignores `ServiceParams`. | Require advertisement, request activation and authorization separately. Test each missing condition. Send no protected payload to an incompatible peer and preserve ordinary text. Round-trip counters exactly. |
| N1 · Network | Run the [direct transport comparison](#direct-transport-comparison) with two devices. Prototype [mutual TLS with pinned keys](#device-identity-and-encryption) in the daemon on each platform, including key replacement and an address change. The daemon serves no TLS today, and `tokio-rustls` is only a transitive dependency of `reqwest`, so list the direct dependencies the listener adds. Repeat every operation with inbound connections blocked on one device. Record addresses, setup steps, failures and third-party traffic. | Accept a route as bidirectional only after mutually authenticated calls succeed both ways with no external discovery or relay. Accept a [one-way route](#one-reachable-direction) when they succeed in one direction, and list the operations it supports. Every connection reports TLS 1.3 and `X25519MLKEM768`. A blocked route or weaker connection must fail explicitly. |
| H1 · Approval | Prototype the [approval password](#human-approval) in a local terminal and over SSH. Sign an approval for one action, then edit it, replay it and apply it after a revocation. Start the first setup from an agent's shell. | No command widens access without a valid signed approval. Pipes, arguments and environment variables are refused. An edited, replayed or outdated approval is refused. A setup that an agent starts is refused. |
| T1 · Identity | Draft an access matrix for two devices reusing IDs and for a bearer-token peer. Rehearse an atomic index replacement on a copy. Keep legacy `@a2a` work in a separate trust scope. | Retries deduplicate per verified sender and recipient. Neither peer can read or cancel the other's task, and managed turns share no conversation. Rollback preserves legacy data and access rules. |
| D1 · Delivery | Drop the acknowledgment before and after the peer commits. Restart each side, exhaust the retries, then retry manually, cancel, close or revoke. Combine these with a late acknowledgment and with each other. | Every case ends with at most one peer task and an accurate local status. An assignment never becomes `failed` only because its acknowledgment was lost. Every stop that needs a person produces one notice, and a recovered delivery produces none. |
| G1 · Membership | Model pending, granted, expired, rejected, copied and revoked invitations. Walk through device approval, selected agents, task access and a disconnected owner. | Pending peers see no catalog. Every invitation, approval and grant carries an H1 approval. Without fresh authority defer new grants and protected transfers. After reconnect, recheck queued work before delivery. Record the maximum stale access window. |
| S1 · Replay | Simulate two origins with durable per-timeline counters. Deliver `1, 3, 3, 2` from one, interleave the other and restart before `2`. Start new readers at their authorized boundary. | Acknowledge only contiguous durable events per origin. Progress stays at `1` until `2` arrives, then reaches `3` once. Distinguish withheld ranges from missing data without disclosing private events. Never wake on replay. |
| F2 · Remote files | Prototype a bounded stream over the pinned mutual TLS connection. The [current HTTP client](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/http.rs#L43-L55) sets a default bearer and a ten-second timeout. The [result parser](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/remote.rs#L107-L153) extracts only text. | Preserve file references separately. Reject unexpected origins and redirects. Reauthorize each range, verify the offset and content version, restart safely on a full response and reject a changed digest. Measure peak memory and disk use. |
| X0 · Optional notices | Forward an outcome, an open question and a summary to mock Telegram, Discord and generic webhook destinations. Simulate a rate limit and a lost response. | Send only the approved preview. Read nothing from the chat. Report uncertain delivery before retrying. Run core checks without bot credentials. |
| X1, X2 · Optional bots | Use mock Telegram and Discord chats to replay a command, answer a question from the wrong thread, assign work without that right and request history after revocation. Prototype Telegram long polling and a Discord Gateway connection without a public endpoint. | Create one assignment, reject the unrelated answer and the unapproved assignment, and disclose no revoked history. Each adapter reconnects after an outage and reports messages it may have lost. |

### Direct transport comparison

Start with [mutual TLS](#device-identity-and-encryption) terminated by each daemon and the existing A2A JSON-RPC client. Try a LAN, routable IPv6 where available and an intentionally blocked route. Capture the actual destinations and failure time in both directions. A direct-only release may require operator-configured reachability. Review the listener change against the project trust rules before release.

Other transports are [future options](#alternative-transports), not part of this release.

## Open decisions

| Before | Question | Proposed starting point and evidence needed |
| --- | --- | --- |
| L1 | How does a caller start or extend a shared task? | Compare starting with a named delegation against linking an existing assignment with an explicit audience and preview. Begin with the former. Keep earlier private material out of both paths. |
| L1 | Which device decides who is in a task? | The device that opens the task. It alone changes the audience and allocates each `membership_revision`. Settle this before the L1 schema is fixed, because every stored event carries the revision. Leave ownership transfer out of the first version. |
| L2 | Should the managed runtime publish results itself? | Settled on 2026-12-23. The daemon records every answer to a message of a shared task, a managed agent's included, with no publication step. The full instruction is visible to the participants. |
| L2 | What constitutes acceptance? | Show outstanding work and let the supervisor record the review decision. Test a completed QA assignment with a failing report before considering automatic status aggregation. |
| P1 | How much of A2A belongs in local storage? | Map existing rows to A2A at the boundary. Round-trip local and remote task fixtures before changing persistent IDs. |
| N1 | Which direct networks must work on day one? | Test LAN, routable IPv6 and isolated NATs. Record reachability, configuration and observed traffic. Decide which addresses the device listener may use and how to guide firewall setup. |
| N1 | What works when only one device accepts connections? | Support directed assignments from the device that can connect, since the requester already polls for the result. Measure which of questions, artifact downloads and S1 need the reverse route. Decide whether F2 adds an upload that the sender starts. Without it, an input offered to a device that cannot reach the sender stays unavailable. |
| N1 | Which signature algorithm identifies a device first? | Choose a classical algorithm that every supported platform handles. Test ML-DSA certificates separately and define what would trigger the move. |
| T1 | How are device keys rotated and recovered? | Use a signed replacement for planned rotation and a new pairing after loss. Define how existing bearer-token peers migrate and how the upgrade explains that their listener turned off. |
| D1 | How long does an unconfirmed delivery keep retrying? | Start with the [existing polling schedule](https://github.com/benwu95/agent-mesh/blob/9acbf73aceffdd0cf9337a38aeae342293cba00d/src/store.rs#L788-L802), which doubles the delay up to 60 seconds and stops after ten failures. That covers short interruptions only. Measure how often a sleeping laptop exceeds it before extending the window. |
| H1 | How strong must the approval password be? | Set a minimum length and key derivation cost from measurements on the slowest supported device. The prototype took about 75 ms with 64 MiB on one Mac, so expect to raise the cost. Test recovery after a lost password. |
| G1 | May a grant allow managed writes for remote work? | Begin with no. Peer text grants no authority, and managed write access trusts local participants only. Revisit with a separate security review. |
| G1 | What happens when the owner is offline or devices disagree about membership? | The originating device is the only membership authority. Require current authorization for sensitive operations. Define freshness and partition behavior before promising offline collaboration. |
| S1 | What must participants on other devices do that the originating device cannot do for them? | Use the Phase 2a handoff to list the cases where a participant on another device needs to read or publish to a task. Size S1 to those cases before designing replication for more than two origins. |
| S1 | How long do histories persist and which copies can be recovered? | Define retention, deletion, encryption at rest, maximum participants per task and missing-history behavior. Measure storage growth and reconnect cost with concurrent writers. |
| F1 / F2 | Which files can be sent and how large can they be? | Keep the first release reference-only. Set quotas, expiry and resume windows from measured memory, bandwidth and disk use. |
| X0 | How is an outbound destination approved? | Start with the configuration file only, as the wake webhook does, and offer no command that adds a destination. Require an H1 approval if a later version adds such a command. |
| X1 | Who may link a chat, read history, issue commands or answer questions? | Start with one operator-approved account and chat per task. A new link may read shared history and answer open questions. Assigning work is a separate right with its own approval. Define how participants approve shared content and revoke access. Test each action separately. |
| X1 | How old may a chat command be when the device comes back online? | Refuse a command older than a short limit and tell the chat. Telegram keeps updates for at most 24 hours, so after a longer outage say that messages may be lost. Measure how long a sleeping laptop stays away before setting the limit. |

## Issue handoff

Start with **L1 (first timeline and cross-repository delegation)** in [#10](https://github.com/benwu95/agent-mesh/issues/10). **L2 (review)** in [#11](https://github.com/benwu95/agent-mesh/issues/11), **Q1 (questions)** in [#12](https://github.com/benwu95/agent-mesh/issues/12) and **F1 (local files)** in [#13](https://github.com/benwu95/agent-mesh/issues/13) follow. **M1 (managed access)** is independent and already merged as [#9](https://github.com/benwu95/agent-mesh/pull/9), so it needs no new issue. For each issue, record the developer objective, worktrees or device labels, intended assignee, visible data, expected evidence, dependencies, excluded work and observable failure cases.

Map R1–R3 to A1–A8, the integrated A10 handoff and A11–A14 before closing the core plan. Close Phase 1 on A1, the local parts of A5 and A8, A11 and A14. Close Phase 2a on A2, A3, A6, A10, A12 and A13. Close Phase 2b on A4, A5, A7 and A8. Track the optional Phase 3 integrations (R4 and A9) separately for outbound notices, Telegram and Discord. A bot outage must never block assignment, file delivery, review or recovery.

## Technical evidence

### Evidence at the baseline

**A2A on one host.** On macOS arm64 with Rust 1.98, `cargo test --offline --locked --test a2a -- --test-threads=1` passed 6/6 tests. The [four-daemon case](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/tests/a2a.rs#L250-L297) completed all 12 directed pairs on loopback. Cross-host HTTPS, NAT traversal and group authorization remain untested.

The following experiments used disposable fixtures at the baseline. They describe existing behavior or isolated models. They do not certify the proposed features.

#### TLS offered by the current client

At 9acbf73, with `rustls` 0.23.49, a loopback socket captured the handshake opening from `peer add`. The client offered TLS 1.3 and 1.2. Its groups were `X25519MLKEM768`, P-384, X25519 and P-256 in that order, and it sent key shares for the first two. A self-signed server certificate was refused. No interception, cross-host connection or mutual TLS was tested.

#### Security prototypes

These prototypes ran in a disposable copy at 9acbf73. They support the design and are not product code.

| Prototype | Result | Not covered |
| --- | --- | --- |
| Mutual TLS with the existing A2A router and SDK client on macOS and Linux arm64 | Calls succeeded with `X25519MLKEM768` and P-256 or Ed25519 device keys. Unknown keys, a missing client certificate, TLS 1.2 and a classical-only exchange were refused before the router. A process that took over the port received no application data. A revoked device resumed TLS and was then denied per request. | Windows, two physical devices and pairing |
| Approval password on macOS, Linux and Linux over SSH | Pipes, arguments, environment variables, wrong passwords and edited approvals were refused. A replayed approval worked without a challenge and failed with one. The ancestor check refused a setup started by an agent and missed a detached process. | Windows |
| Separate remote conversations with stand-in Claude and ACP providers | The current runtime gave one sender's text to the next. The prototype did not. The 13 existing managed and write-access tests passed. | Real providers and model turns |
| Codex 0.179.0 sandbox command on macOS | The read-only mode read a private file outside the project. A custom permission profile blocked it, as well as writes and network access, and still read the project. In a linked worktree Git worked only after its shared directory was allowed. | Other platforms |
| Codex 0.179.0 `exec` on macOS with a stand-in model API | The profile took effect in a full turn when set through overrides. It blocked the home directory, the main checkout of a linked worktree and writes. Adding `--sandbox` disabled it without a warning. Files under `/private/tmp` stayed readable, and Git failed because it could not read its tools or the user's configuration. | A resumed turn with the profile, `workspace-write`, other platforms and real model turns |

The two Codex rows are why [M1 does not limit reads](#keep-managed-turns-within-their-stated-access). [#9](https://github.com/benwu95/agent-mesh/pull/9) then checked the change it ships, with Codex 0.179.0 and a stand-in model API on macOS arm64 and in a Linux arm64 container. With saved rules that allow `cat` and `touch`, read-only turns created a file outside the project in 2 of 2 turns before the change and in 0 of 2 after it. An edit turn created none. Project files stayed readable and the account's global Git configuration still applied. No real model ran, and the check did not run on Windows.

#### Integer precision in A2A

A temporary Rust probe used locked `a2a-lf` 0.4.4 and `a2a-pb` 0.4.1. For each value below, put both a number and its decimal string in `Part.data` on a `SendMessageRequest`. Round-trip through SDK ProtoJSON and separately through binary protobuf encoding and decoding. All 16 string results were exact.

| Numeric input | ProtoJSON and binary protobuf results |
| --- | --- |
| 0, 1, 9007199254740991, 9007199254740992 | Both paths preserved all four values. |
| 9007199254740993 | Both returned 9007199254740992, colliding with the preceding value. |
| 9007199254740994 | Both retained the value with a floating-point representation. |
| `i64::MAX` and `u64::MAX` | Both lost precision at both maxima. |

The [SDK converter](https://github.com/a2aproject/a2a-rs/blob/f31be68a384229dcf18055d50bd3c8df54e3e59c/a2a-pb/src/pbconv.rs#L42-L49) maps numeric values to [protobuf doubles](https://protobuf.dev/reference/protobuf/google.protobuf/#value). Changing the binding alone leaves that conversion in place. Apply the [event field rules](#event-fields) to extension data. This test exercised serialization without running a gRPC service.

#### Attachment size and content support

**Serialization probes.** Encode one zero-filled `Part.raw` in a compact JSON-RPC `SendMessage`. The minimal envelope uses request ID `1`, user message ID `m` and no optional fields. The second envelope models UUID request and message IDs and the [current client configuration](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/remote.rs#L69-L83). Binary sizes measure only the protobuf request using the second configuration, excluding transport framing.

| Raw bytes | Minimal JSON-RPC bytes | Modeled JSON-RPC bytes | Binary protobuf bytes |
| --- | --- | --- | --- |
| 1 | — | 300 | 65 |
| 65,536 | 87,510 | 87,680 | 65,606 |
| 98,304 | 131,198 | 131,368 | 98,374 |

With the modeled envelope, 98,082 raw bytes encoded to 131,072 bytes and 98,083 to 131,076. Changing identifiers, metadata or configuration moves this boundary. Binary encoding avoids Base64 expansion. Neither encoding supplies resume or authorization.

**Live loopback requests.** A temporary daemon received nine authenticated requests with immediate return. These used short message IDs and a different configuration from the serialization probes. Only two created tasks.

| Request | Observed response |
| --- | --- |
| Raw payload of 1 or 65,536 bytes | Both returned JSON-RPC `-32005`. |
| Raw payload of 98,304 bytes | The 131,248-byte body returned HTTP 413. |
| Data only, or text plus data | Both returned JSON-RPC `-32005`. |
| Text of 65,536 or 65,537 bytes | The first succeeded. The second returned JSON-RPC `-32602`. |
| Short text with trailing JSON whitespace to 131,072 or 131,073 bytes | The first succeeded. The second returned HTTP 413. |

The [HTTP body limit](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/a2a.rs#L67), [text-only handler](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/a2a.rs#L260-L266) and [message limit](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/store.rs#L203-L204) act independently. [Local IPC](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/main.rs#L131-L136) also needs a newline within 131,072 bytes. Raising the HTTP limit alone cannot enable file exchange. The [direct transfer proposal](#direct-p2p-file-transfer) requires negotiated attachment support, a bounded download path and separate permission checks.

#### SQLite identity and recovery

Four initial checks against the [current schema](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/schema.sql#L6-L28) on SQLite 3.54.0 found sender collisions, a persistent legacy index, row reuse and shared mailbox side effects. Different senders with the same destination and remote ID collided even with different contexts. Reissuing `CREATE UNIQUE INDEX IF NOT EXISTS inbound_id` or adding a wider index retained the old constraint. Migrate it explicitly and bind [task access](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/store.rs#L837-L874) to the authenticated peer.

**Allocation models.** In memory, insert 1 and 2, delete the newest row, append, clear all event rows and append again. Then exercise rollback, duplicate insertion and interleaved timelines and origins.

| Sequence source | After deleting newest | After clearing rows | Consequence |
| --- | --- | --- | --- |
| Implicit `rowid` | 2 | 1 | A receiver can miss reused values. |
| `AUTOINCREMENT` | 3 | 4 | An ignored duplicate produced a jump from 5 to 7. Other timelines share the counter. |
| Durable counter per timeline and origin | 3 | 4 | Rolling back the duplicate let the next successful event use 6. Other streams advanced independently. |

All three could reuse an uncommitted number. Publish only after commit. SQLite documents [possible gaps with AUTOINCREMENT](https://www.sqlite.org/autoinc.html). The receiving model passed 13/13 assertions covering duplicates, a conflicting sequence, independent origins and timelines, rollback, backup and reopen, pruning and an admission boundary. See the [out-of-order example](#ordering-and-recovery).

**On-disk transaction model.** With bundled SQLite 3.50.2 in WAL mode, a temporary Rust process added experimental event and counter tables alongside the baseline schema. Each step reopened the database in another process. All five observations matched the expected counts.

| Step | Last sequence | Events | Messages | Tasks |
| --- | --- | --- | --- | --- |
| Commit a passive post | 1 | 1 | 0 | 0 |
| Exit during assignment before commit | 1 | 1 | 0 | 0 |
| Commit the assignment and exit | 2 | 2 | 1 | 1 |
| Roll back a duplicate | 2 | 2 | 1 | 1 |
| Commit the next assignment | 3 | 3 | 2 | 2 |

This exercise covered process exit with a temporary schema. Power loss, upgrades of deployed homes and network partitions still need independent tests.

#### Mailbox and presence side effects

An in-memory mailbox containing a passive post and a delegation let [pending delivery](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/store.rs#L116-L121) clear both. In a separate live daemon, inspect two submitted tasks and their messages after each command, allowing more than one second between reads.

| Operation in order | Seen / pending on both messages | Both tasks | Session last seen |
| --- | --- | --- | --- |
| Initial state | 0 / 1 | submitted | Baseline |
| `inbox --peek` | 0 / 1 | submitted | Advanced |
| `history` | 0 / 1 | submitted | Advanced |
| `inbox` | 1 / 0 | working | Advanced |
| `inbox --all --peek` | 1 / 0 | working | Advanced |

The [shared query path](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/store.rs#L321-L343) refreshes the caller even for a peek. [Runtime pickup](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/store.rs#L496-L512) consumes unread mail before the [runtime checks the message kind](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/runtime.rs#L123-L130). A polling observer could affect [runtime expiry](https://github.com/benwu95/agent-mesh/blob/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d/src/store.rs#L723-L731). Keep passive posts out of the mailbox and test that reviewing a task never renews a session. The experiment measured the timestamp change. It did not run a live managed model.

### Alternative transports

These are not planned. Try one as an isolated experiment only if the direct connection or transfer tests expose a gap. Any alternative must preserve A2A semantics, explicit trust and the no-relay constraint. For file transfer over Iroh, see [iroh-blobs](https://docs.rs/iroh-blobs/latest/iroh_blobs/).

| Candidate | What would justify a trial? | Constraint to verify |
| --- | --- | --- |
| Rust libp2p | Evaluate if peer identity and connection management dominate setup. | Test known addresses first. [DCUtR](https://docs.rs/libp2p/latest/libp2p/dcutr/index.html) upgrades a relayed connection, which violates the direct-only requirement even if the final path is direct. |
| Iroh | Evaluate if a direct QUIC path addresses a measured connection or file-transfer problem. | Start with an [empty endpoint builder](https://docs.rs/iroh/latest/iroh/endpoint/struct.Builder.html) and explicit addresses. Verify zero relay or lookup traffic and document how standard A2A clients connect. |
| A2A gRPC | Benchmark only if the HTTPS baseline misses a defined throughput or streaming goal. | Compare the same payloads, authorization and interruptions. A binding change alone supplies neither discovery nor resumable upload semantics. |
