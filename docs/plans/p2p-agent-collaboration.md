# Task-first collaboration across repositories and devices

**Draft for issue planning · 2026-12-22 · Baseline [ed2201d](https://github.com/benwu95/agent-mesh/commit/ed2201d2a8a4176c07df15e20275fa6ffd8ca47d)**

Agent Mesh helps a developer assign coding work to agents in different repositories, exchange the files they produce and review the outcome across devices. Each agent works in its own checkout under its own project instructions and permissions.

**Product direction.** Start with a coding task. Resolve the right session for each assignment. As agents work, record the decisions, handoffs and results the participants choose to share. A chat-style timeline is one way to read that record. The developer can delegate work without first setting up a chat room.

**Architecture constraint.** Local collaboration stays on the existing daemon. When a task spans devices, peers communicate directly without a central backend. This makes cross-device work possible without operating a shared service, at the cost of requiring a reachable peer.

The [delivery plan](#delivery-plan) starts with local Agent Mesh features, then adds direct connections between devices. An optional third phase lets developers work with agents through Telegram or Discord. The workflows and identifiers below are proposals.

| Reading goal | Sections |
| --- | --- |
| Evaluate the product | [Example](#one-task-across-three-repositories) · [Requirements](#requirements) · [Current behavior](#what-exists-today) · [Reference projects](#reference-projects) |
| Review the design | [Task model](#task-model) · [Timeline](#room-event-model) · [Cross-device architecture](#cross-device-architecture) · [Artifacts](#artifact-exchange) · [Messaging apps](#optional-messaging-app-integrations) |
| Scope the work | [Delivery plan](#delivery-plan) · [Acceptance](#acceptance-scenarios) · [Open decisions](#open-decisions) · [Exploration results](#evidence-at-the-baseline) |

## One task across three repositories

> Add OAuth login to the web app. Confirm the API contract with the backend agent, then have the Windows QA agent test the implementation. Return the contract, the test report and any unresolved failures.

| Step | Developer or agent action | What the developer can verify |
| --- | --- | --- |
| Resolve | The frontend session on a Mac locates the backend session in the `api` worktree. Two checkouts named `api` require an explicit choice. | The selected project, agent and device are visible before delivery. An ambiguous request reaches nobody. |
| Delegate | The developer starts a shared task and assigns the API contract to the backend agent. The frontend agent remains responsible for the web changes. | Each assignment identifies its requester, assignee, expected output and state. Only the named recipient receives work. |
| Share | The backend agent supplies `openapi.yaml` and records the agreed callback route. The frontend agent accepts the contract and implements the UI under its local permissions. | The decision links to the exact artifact and producing assignment. Private design discussions stay private. |
| Hand off | The developer selects the approved `e2e-tests` session on Windows. If needed, the operators pair devices and approve just that session. They explicitly share the required contract and build reference with QA. | QA receives the approved inputs without access to earlier conversations, other sessions or local filesystem paths. |
| Verify | The developer assigns QA a specific build and test objective. QA returns `test-report.json` showing one failing redirect case. | QA has finished the test assignment. The login task still needs a fix. A new assignment can reference the failed case without overwriting the first report. |
| Review | After a restart, the developer opens the task, checks the fix and rerun, and decides whether the work meets the original objective. | The timeline identifies contributors, outstanding assignments, decisions, artifact versions and test results. Viewing it never starts work. |

This walkthrough describes the target experience. A developer or authorized caller initiates each handoff. Automatic dependency scheduling and autonomous delegation chains remain future research.

## Requirements

The original request identifiers remain stable. Review begins with the intended outcome, then covers who can do the work and what they can exchange.

| Request | User-visible outcome | Delivery slices | Acceptance |
| --- | --- | --- | --- |
| R3 · Coordinate and review a task | Resolve one session per assignment across projects. Follow participants, shared decisions, status, replies and deliverables through completion and after restart. | L1, L2, P1, S1 | A1, A4, A7, A8, A10 |
| R2 · Delegate across devices | Approve a device, select the sessions it exposes, assign work by verified identity and revoke access. | N1, T1, G1 | A2, A3, A7, A10 |
| R1 · Exchange artifacts | Offer an input or result directly to another agent or to authorized task participants. Recipients can inspect, accept, decline and verify it. | F1, F2 | A5, A6, A7, A10 |
| R4 · Work with agents from a messaging app **(optional)** | Use Telegram or Discord on a phone or computer to chat with an agent, issue commands, review shared conversation history and answer the agent’s questions. | X1 | A9 |

**Scope.** The core includes provider-independent CLI and JSON operations, local and remote delegation, artifact exchange and task history. A timeline TUI can follow the CLI. General-purpose chat, public rooms, social discovery, a standalone chat web app and a project rename are outside this plan. External integrations stay optional.

## What exists today

| Area | Evidence at the baseline | Consequence |
| --- | --- | --- |
| Recipient selection | [Worktree routing](../../prospec/specs/features/worktree-routing.md#L35-L49) resolves one local checkout before selecting an eligible session. Remote peers are excluded from local repo selection. | Keep local `--repo` semantics. Find remote sessions using the approved device and a shared project label. |
| Work tracking | [Local delegation](../../prospec/specs/features/task-delegation.md#L19-L77) already supports assignment, pickup, status, replies and cancellation. | Link existing assignments to a common objective while preserving who can act on each one. |
| Storage and trust | [Local IPC and SQLite](../concepts/how-it-works.md#trust-and-storage) share one trusted OS-user boundary. Clients can select another local identity. History is stored in plaintext. | A local alias or `--as` value cannot authenticate a remote sender. Task filtering alone cannot isolate mutually untrusted processes under one account. |
| Routing and history | [Store](../../src/store.rs#L552-L608) permits local discussions and participant-scoped threads. [History](../../src/store.rs#L697-L705) returns 100 recent personal messages. [Watch](../../src/store.rs#L473-L477) spans the daemon. | Build a task-scoped query with pagination. Exporting a daemon snapshot would disclose unrelated work. |
| Remote peers | [Peer registration](../guides/a2a.md#2-register-sessions-and-discover-their-cards) already supports explicit aliases. [A2A routes](../../src/a2a.rs#L62-L82) share one bearer credential and cap requests at 128 KiB. | Reuse explicit discovery. Separate credentials and resource permissions before sharing a daemon with more operators. |
| Sender and task identity | [Inbound work](../../src/store.rs#L826-L858) records the sender as `@a2a`. The [inbound index](../../src/schema.sql#L12) deduplicates by recipient and remote message ID. | Bind task ownership, lookup, cancellation and deduplication to the authenticated peer as well. |
| A2A capabilities | [Outbound requests](../../src/remote.rs#L69-L93) ask for text and zero history. The [handler](../../src/a2a.rs#L240-L271) accepts new text requests. [Streaming](../../src/a2a.rs#L305-L315) is unavailable. | Add capabilities incrementally. Preserve interoperability with existing text-only peers. |
| Notifications | The [wake webhook](../../src/wake.rs#L369-L389) sends a fixed inbox notice. [Wake eligibility](../guides/sessions.md#L103) excludes replies and broadcasts. | Keep messaging app permissions, credentials and delivery separate from wake. |

## Task model

A **coding task** describes one developer objective, its expected result and the people or agents allowed to review shared work. An **assignment** is one request to one session, tracked by the existing Mesh task ID. A **timeline** records the approved parts of that collaboration. A task can involve several assignments across repositories.

### Start and route work

1. Keep [one-off questions, discussions and delegations](../guides/sessions.md#ask-discuss-or-delegate) available. To collaborate across assignments, explicitly name the objective, expected evidence and initial audience when delegating. Create the shared record with that request. Never import existing private threads automatically.
2. Resolve local work by exact worktree, then provider or pinned session. For remote work, show only explicitly shared project labels and sessions on approved devices. Require one eligible target. Stop on ambiguity, a stale binding or an unauthorized recipient. Never select a substitute by display name.
3. Show the intended recipient and what will be shared. Verify the specific grant for the assignment. A participant can observe a task without permission to delegate, read private results or use another agent's tools. A later handoff requires its own authorization.
4. Keep the original participant bindings for replies and follow-ups. Share a decision, progress update or artifact deliberately. A private answer can finish a direct assignment without disclosing its text to other participants.

### Interpret outcomes

| Signal | What it establishes | What remains to check |
| --- | --- | --- |
| Submitted or queued | The request was recorded. Existing queue rules apply only to explicitly addressed resumable local sessions. | Whether the recipient picked it up. A lost remote acknowledgment leaves delivery uncertain. |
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

The Room Event Model records the authorized history of one coding task. Starting the first shared assignment establishes the timeline and its audience. Later assignments join it by explicit reference. A developer can read the same events as a conversation or filter them by assignee, repository, outcome or artifact.

| Event | Shared record | May start a model turn |
| --- | --- | --- |
| Task opened, participant added or removed, shared note or decision | Record the authorized audience, author and context of the change. | No |
| Directed assignment | Link the shared brief, assignee and assignment ID. Keep private instructions out of the shared brief. | Only the selected eligible agent under its wake policy |
| Shared reply, task progress, outcome or artifact offer | Link the result to the producing assignment and earlier decision where applicable. | No |
| Private thread, native provider transcript, tool arguments or private file offer | Exclude from the shared timeline. | No timeline-triggered turn |

### Event fields

Use one stable `timeline_id` to group assignments under the coding objective. It takes the place of the earlier proposed `room_id`. Keep the existing `task_id` for each directed assignment so status, replies, cancellation and A2A mappings retain their scope. Field names are provisional.

| Field | Meaning and validation |
| --- | --- |
| `timeline_id`, `event_id` | Opaque UUID strings identifying the shared history and one immutable event across retries, pagination and restarts. |
| `origin_id`, `author_id` | The publishing device and the session it represents. Verify the device and its right to speak for the session. Retain attribution after departure. Display names are labels. |
| `origin_seq` | Positive sequence allocated by the origin within this timeline. Unique together with `timeline_id` and `origin_id`. Start at 1. |
| `membership_revision` | Version of the audience at publication. Check historical visibility and current access on every read or delivery. A revision alone grants no access. |
| `kind`, `payload` | On task creation, capture the objective and expected evidence. Later events record participant changes, assignment briefs, decisions, replies, outcomes and artifact offers. Include only approved fields. |
| `task_id`, `assignee_id` | Required on a directed assignment. Bind the task ID to its origin and the assignee to its device and session. Record the approved project label for review. Link subsequent state changes to this assignment. |
| `parent_event_id`, `artifact_id` | Optional links within the timeline to a prior event or a specific shared artifact. A new version gets a new artifact identity. |
| `created_at` | Origin timestamp for display. Clocks may disagree. |

Store counters and file sizes as nonnegative signed 64-bit integers. Encode them in `Part.data` and public JSON as canonical decimal strings. Reject signs, leading zeros except `"0"`, fractions, exponents, overflow and a zero event sequence. Parse before ordering. Never wrap an exhausted counter. Existing A2A and local task IDs retain their original meaning.

### Writes and reads

| Logical record | Owner and lifetime |
| --- | --- |
| `timeline_events` | One immutable shared event. Retain its identity and content fingerprint for deduplication after payload pruning. |
| `timeline_origin_sequences` | Highest locally committed sequence per timeline and origin. Preserve it across pruning and restart. |
| `timeline_sync_cursors` | Each receiving device's durable progress per timeline and origin, independent of what a person has read. Needed for remote sync. |
| `timeline_read_markers` | Each viewer’s explicitly acknowledged position per timeline and origin. Opening a view never acknowledges a task. |

1. The caller supplies a stable event ID before the first submission and reuses it on retry. Verify membership, authorship and the requested action before checking for duplicates. For a new local event, allocate the sequence and append the event in one [store transaction](../../src/store.rs#L297-L303). For a new local directed assignment, create exactly one linked task and mailbox entry for the named recipient in that transaction. Publish or notify only after commit.
2. Return the original result on an identical retry. Reject conflicting reuse of an event ID or origin sequence. A rollback leaves no new event, sequence increment or work item. Historical replay only restores history. For remote work, track delivery for the named recipient separately from whether the event already exists. A replay arriving first must neither trigger work nor suppress later authorized delivery.
3. Use one authorized read path for task history, live updates and local export. Bypass [session renewal](../../src/store.rs#L321-L343) and [mailbox consumption](../../src/store.rs#L679-L695). Reads leave presence, activity, task state, notification flags and model turns unchanged. Keep existing direct messages, `inbox` and daemon-wide `watch` behavior outside the shared task.

### Ordering and recovery

For local pagination, use a stable snapshot and opaque page token bound to the timeline, reader and filters. Recheck access on every page. For replication, preserve source order and place available parents before replies. Where several events are eligible, break ties deterministically by origin ID, numeric sequence and event ID. Show missing parents as unresolved. Local arrival order and device clocks cannot establish a global order.

For example, two devices publish events for the same task. Acknowledgments cover only contiguous, durably stored events in each authorized range.

| Arrival | Stored through A | Stored through B | Result |
| --- | --- | --- | --- |
| A1, A3 | 1 | 0 | Keep A3 pending and request A2. |
| B1, duplicate A3, B2 | 1 | 2 | B progresses independently. A3 appears once. |
| Restart, then A2 | 3 | 2 | Recover A3 from durable storage and close the gap. No work is reissued. |

Start a new membership interval at its authorized boundary for each origin. A private event never consumes a shared sequence. Do not expose earlier content or request ranges outside the grant. Keep unacknowledged events during pruning. If authorized history expires before recovery, show an explicit gap and require an authorized recovery boundary before advancing. A local `rowid` or global `AUTOINCREMENT` value cannot express these per-origin guarantees.

Send shared events directly to each authorized device. Track delivery per recipient. On reconnect, exchange [per-origin cursors](#ordering-and-recovery) and request missing authorized ranges from the original peer. Treat synchronization separately from offline task submission.

## Cross-device architecture

P2P is the deployment choice for a task that crosses machines. On one device, a [local daemon](../concepts/how-it-works.md#local-ipc-acp-and-a2a) handles delegation through IPC without a network listener. Adding a peer must leave that local path usable even when the peer is unreachable.

The core uses no central Agent Mesh backend, account service, hosted directory, shared database or relay. All core acceptance scenarios must pass with integrations disabled and no bot credentials. A model provider's own connectivity requirements remain separate. Operators should consider which shared content can enter a cloud model's context.

```text
Device A                                             Device B
frontend + backend sessions                          QA session
        | local IPC                                          | local IPC
        v                                                    v
   Mesh daemon  <------ direct A2A over HTTPS ------>    Mesh daemon
        |       <------ authorized file stream ----->         |
        |                                                    |
        +<---> optional bot <---> developer                  |
        |                                                    |
   SQLite + files                                       SQLite + files
```

Each daemon can initiate and serve requests. The receiving daemon verifies the caller and recipient before persisting anything. Commit local state before notifying a participant. Keep network and filesystem transfers outside database transactions.

### Device approval and task access

Start with operator-provided, directly routable endpoints on a LAN or reachable IP network. Preserve the [loopback listener and HTTPS boundary](../guides/a2a.md#connect-an-external-peer) using a reverse proxy on the peer's own machine. An advertised URL alone does not make a device reachable. Test both directions. Keep ordinary local operation available when a peer cannot connect.

Some NATs and firewalls prevent direct communication, as [RFC 8656](https://www.rfc-editor.org/rfc/rfc8656.html#section-1) explains. Report unreachable peers clearly. Do not contact public discovery, STUN or relay services by default. Direct peers can learn each other's network addresses. Tell operators this before pairing.

1. Exchange a short-lived, single-use invitation over a channel chosen by the operators. Verify device identities independently. A pending request reveals no agent list or history.
2. Record the owner's approval and the joining operator's selection of shared agents. Show device-qualified aliases and last confirmed presence. Mark stale presence as unknown.
3. Treat a group as a reusable list of approved devices and shared sessions for discovery. The remote operator can publish a project label without disclosing its worktree path. Bind the selection to the device and stable session ID. The receiving device checks its own workspace binding before accepting work.
4. Select the participants for this task explicitly. Verify current rights separately for listing, reading, sharing a note, delegating, canceling, fetching an artifact and exporting. Each grant can only narrow existing rights. Being visible grants no shell or tool access.
5. On rejection, expiry or replay, deny access. On removal, stop new delivery and invalidate affected grants. Recheck pending sends, downloads and exports before resuming. Previously delivered copies may remain on other devices.

Keep existing trusted A2A connections separate from group enrollment. Never hand out the current daemon-wide token as an invitation. Follow [OWASP authorization guidance](https://cheatsheetseries.owasp.org/cheatsheets/Authorization_Cheat_Sheet.html) and the [project trust rules](../../prospec/CONSTITUTION.md#L63-L77).

### A2A interoperability

Use the [A2A 1.0 specification](https://a2a-protocol.org/v1.0.0/specification/) for agent messages, tasks and artifacts. Use the official Rust SDK versions in [Cargo.lock](../../Cargo.lock#L6-L66) as the starting point. Keep the existing local IPC and provider adapters. Both local and remote operations should enforce the same store rules.

Map each local assignment to its verified peer, opaque remote task ID and optional `contextId`. A peer can reject a client-supplied context. A context may span several requests and never establishes task access. Keep plain text requests on the current path. Use `GetTask` or negotiated task streaming for progress on a single assignment.

**Interoperability.** Start with the existing JSON-RPC binding over HTTPS. Advertise versioned Mesh extensions through the Agent Card and activate them via `A2A-Extensions`. Define shared events, participation, synchronization, presence and attachment controls only where standard operations lack the required semantics. Keep a compatibility table for each extension version and test with a basic A2A peer. If a required capability is missing, reject the protected action before transmitting task content. Ordinary direct text tasks remain available under their own authorization.

Represent shared events as structured `Part.data` under a negotiated extension. Validate the event type, schema, verified author and audience before routing. The end of a task subscription leaves other assignments independent. Recover the shared record with the [timeline cursors](#ordering-and-recovery). Replaying a recorded delegation never creates a new request.

**Transport choice.** A2A supports gRPC as a binding. Its standard `SendStreamingMessage` takes one request and streams responses. Resumable uploads still need a transfer design. Start with authorized HTTPS downloads using [HTTP ranges](https://www.rfc-editor.org/rfc/rfc9110.html#section-14). Consider gRPC if measured throughput or streaming requirements justify another binding. Evaluate [Iroh](https://docs.rs/iroh/latest/iroh/endpoint/struct.Builder.html) and [iroh-blobs](https://docs.rs/iroh-blobs/latest/iroh_blobs/) only if direct connectivity or transfer tests expose a gap. Any alternative must preserve A2A semantics, explicit trust and the no-relay constraint.

## Artifact exchange

An artifact is an input or deliverable such as a contract, patch or test report. Link a shared version to its producer, assignment and intended audience. A direct offer to a single session stays private. A participant joining later needs a new authorized share of any earlier artifact it needs.

### Direct P2P file transfer

**Planning decision.** Use reference-only offers for the first version, including small files. The sender's device serves the snapshot directly to each approved recipient. For remote transfers, A2A carries the offer, decision and receipt. An HTTPS request between the same two devices carries the bytes. Each device can take either role. No hosted storage, third-party relay or always-on coordinator participates.

| Step | Sender A and recipient B |
| --- | --- |
| Offer · A → B | A stages an immutable snapshot. Send an opaque artifact ID, filename, size, media type, digest, expiry and audience. Associate task outputs with an A2A `Artifact`. Use a peer-bound `Part.url` on the approved origin. A reference alone grants no access. |
| Decide · B → A | B previews metadata and explicitly accepts or declines. Declining, viewing the timeline or replaying an offer transfers zero file bytes. |
| Fetch · B → A → B | B connects to A's device-local HTTPS endpoint. A verifies the recipient, offer, current grant and expiry before streaming. For two local agents, use a local handle to the snapshot under the same policy. |
| Resume · B → A | B requests a byte range with a strong [`If-Match` validator](https://www.rfc-editor.org/rfc/rfc9110.html#section-13.1.1). Reauthorize each request. Append only a matching `206` at the expected offset. Never append a full `200` response. Stop on `412` or changed content and require a fresh offer. |
| Confirm · B → A | B checks total length and digest before making the file available. Return a receipt tied to the artifact and recipient. The receipt confirms delivery only. |

If A goes offline or B cannot reach A through the firewall or NAT, keep the offer visible as unavailable. Resume only when the direct path and authorization return. If three remote devices accept, A serves three independent transfers. Other members never become fallback sources automatically. A later experiment could test a sender-initiated upload when only the recipient is reachable.

Keep transfer state and partial bytes separate from the message log. Validate the approved peer origin and resolved destination on each request, reject redirects and keep credentials out of URLs. Enforce quotas before and during transfer. Serve a fixed snapshot of the offered bytes. Use a private staging area, verify size and digest before publication and require an explicit destination before writing into a worktree. Require separate approval to send file content to a named agent or model. Never execute received content automatically. See [OWASP file handling](https://cheatsheetseries.owasp.org/cheatsheets/File_Upload_Cheat_Sheet.html) and [outbound request validation](https://cheatsheetseries.owasp.org/cheatsheets/Server_Side_Request_Forgery_Prevention_Cheat_Sheet.html).

## Optional messaging app integrations

In Phase 3, a developer could open Telegram or Discord on a phone, read the shared login discussion and ask the QA agent about the failing redirect. When the agent asks which build to test, the developer could reply “Build 43” and then explicitly assign the rerun. The answer resolves that question. Only the assignment requests new work.

An operator links a verified messaging account and chat or thread to one task on a designated device. Check the sender, destination and current task permissions for each action. Keep bot credentials on that device. Agents still communicate directly with their peers.

| User action | Agent Mesh behavior |
| --- | --- |
| Chat with an agent | Route messages and responses to the selected session and linked conversation. Reject ambiguous recipients. |
| Issue a command | Resolve an explicit action such as assigning a rerun or checking status. Apply the same permissions and wake rules as the CLI. Never execute chat text as shell input. |
| Review conversation history | Show only shared events approved for that destination. Use the passive timeline read path so viewing history never consumes mail or starts work. |
| Answer a question | Bind the answer to the original open question, task and asking session. Reject stale or unrelated replies and deduplicate retries. |

For a one-off summary, preview the selected assignments, time range and destination locally in Markdown or JSON. Default to decisions, outcomes and outstanding work. Require explicit selection for full messages. Send only approved content to a [Telegram chat or topic](https://core.telegram.org/bots/api#sendmessage), a [Discord thread](https://docs.discord.com/developers/resources/webhook#execute-webhook) or a generic outbound webhook. A one-way webhook supports summaries only. Exclude private transcripts, credentials, attachment URLs and file bytes from all bot messages. Make external sharing visible to participants, suppress unintended mentions and report uncertain delivery before retrying. A bot outage must leave local and direct peer workflows available.

## Delivery plan

### Milestones

1. **Phase 1 · Extend local Agent Mesh.** Use L1 and L2 to delegate across worktrees on one device, track assignments and review the shared timeline through the CLI and JSON. Add F1 for local artifact exchange. Verify that the developer can recover the task after restart and check the delivered file without pairing devices, opening a network listener or configuring a bot.
2. **Phase 2 · Connect remote devices.** Evaluate A2A compatibility (P1) and direct connectivity (N1) in parallel. Bind requests to verified devices (T1), approve sessions and revoke access (G1), synchronize history (S1) and resume direct file transfers (F2). Complete the [OAuth handoff](#one-task-across-three-repositories) across two computers and recover from an interruption without repeating work. This completes the core release with integrations disabled.
3. **Phase 3 · Integrate third-party messaging apps (optional).** Add X1 so developers can chat with agents, issue commands, read shared conversation history and answer questions from Telegram or Discord on their devices. Verify each integration independently against A9.

A timeline TUI, dependency visualization and explicit sequencing remain future options. Automatic scheduling requires separate approval and execution rules.

### Delivery slices

The identifiers preserve links to the original requests. The last column describes each slice's contribution to the [acceptance scenarios](#acceptance-scenarios). Run each complete scenario when its final dependency lands.

| Slice | Deliverable | Depends on | Primary code or test area | Exit evidence |
| --- | --- | --- | --- | --- |
| L1 | Persist the task objective, participants, shared events and assignment links alongside existing work | [Event fields](#event-fields) | `schema.sql`, `store.rs` | A1 storage and isolation, A8 migration, A10 assignment identity |
| L2 | Resolve a worktree, attach directed work, review history and record a decision through CLI and JSON | L1 | `repo.rs`, `cli.rs`, `store.rs`, `wake.rs` | A1 history and routing, A8 private threads and wake, A10 local handoff |
| F1 | Offer, accept and verify local task inputs and deliverables | L1 | Store and file handling | A5 local transfers, A10 contract version |
| P1 | Map A2A IDs, versions and extension negotiation to existing operations | Baseline | `a2a.rs`, `remote.rs`, `tests/a2a.rs` | A8 text interoperability and capability rejection |
| N1 | Prove direct two-device A2A connectivity without hosted infrastructure | Baseline, parallel to P1 | `http.rs`, `a2a.rs`, `remote.rs` | A2 direct and blocked routes |
| T1 | Bind inbound tasks, deduplication and permissions to verified devices | P1, N1 | `a2a.rs`, `store.rs`, `schema.sql` | A3 sender isolation, A8 authorized tasks, A10 remote assignment |
| G1 | Approve devices, list shared project sessions, grant task access and revoke it | L1, T1 | `cli.rs`, `presence.rs`, `store.rs` | A3 complete, A7 access controls, A10 QA selection |
| S1 | Synchronize shared task events and recover gaps independently of work delivery | L2, G1 | `remote.rs`, `store.rs`, `runtime.rs` | A4 convergence, A7 history access, A8 compatibility, A10 timeline |
| F2 | Transfer artifacts directly between authorized peers with bounded retries and resume | F1, G1, S1 | Networking and file handling | A5, A6, A7 and A10 complete |
| X1 · Optional | Support two-way conversations, commands, history and answers in Telegram and Discord | L2 for local tasks, G1 and S1 for remote tasks | Bot adapters, task permissions and configuration | A9 per adapter |

**First story.** L1 and L2 cover starting a shared assignment and reviewing its timeline. The earlier `add-room-events` draft uses “create a room” for this step. Reconcile that frozen entry point with audience selection during delegation before implementation. Preserve its checks for 101 posts, private replies, duplicate submissions, rejected recipients and passive reads. Live monitoring and messaging app integrations remain follow-ups.

For every user-facing slice, update CLI help, JSON output, the [shared skill](../../skills/agent-communication/SKILL.md) and paired user guides as applicable. Run isolated regression tests on the [supported native platforms](../../.github/workflows/ci.yml). Keep test credentials, logs and generated files out of real user homes.

## Acceptance scenarios

These describe future product checks. The [baseline experiments](#evidence-at-the-baseline) cover individual constraints only.

- [ ] **A1 · Delegate across repositories.** Start in `web` with two checkouts named `api`. Ambiguity must produce zero deliveries. Select one checkout and one eligible session. Delegate once, retry twice with the same event ID and confirm one assignment and mailbox entry. Reject a different brief under the same ID and an assignee outside the audience without writing new work. Create a second task with an overlapping participant. After restart, recover 101 shared notes on the first task exactly once with authors and reply links. Ten reads must leave presence, unread flags, notifications, pickup and model turns unchanged. Include no private or unrelated content. Deny nonparticipant reads.
- [ ] **A2 · Connect directly.** Use two physical machines with hosted discovery, relay and bots disabled. Verify requests and replies in both directions on a reachable network. Block the route and observe an explicit failure while local work continues. Capture destination addresses to confirm no fallback traffic.
- [ ] **A3 · Prove isolation.** Try pending, expired, replayed and rejected invitations. Share one agent per approved device. Verify local repo selectors never select a remote alias. Confirm only those agents appear and stale presence becomes unknown. Two devices reuse an alias and message ID. Verify distinct records, one delivery per sender across all retries and denial of unauthorized discovery, lookup, cancellation and delegation. Attempt to expand a task grant through a subtask and verify denial.
- [ ] **A4 · Recover a task timeline.** Disconnect one of three peers. Post concurrently, reconnect with clock skew, deliver duplicates and restart mid-sync. Compare authorized event IDs and parent links. Verify missing authorized ranges remain visible until recovered, acknowledgments never skip a gap and replay creates zero new work requests.
- [ ] **A5 · Exchange artifacts.** Offer a contract directly to one agent, then share a report on the task. Repeat locally and across devices. Verify byte equality after acceptance and ensure the private offer stays off the shared timeline. Verify no bytes enter model context before a separate handoff. Decline another offer and confirm no destination file appears. Reject unsafe filenames, unsolicited content and over-quota payloads.
- [ ] **A6 · Interrupt a download.** Take the source offline mid-transfer, resume from a verified offset and simulate changed content. Reject a digest mismatch or redirect. Check every file request terminates at the approved source peer, including retries. Block that route and observe no storage or relay fallback. No partial file becomes available as completed work.
- [ ] **A7 · Change task access.** Add QA after an earlier decision. Verify QA cannot read that decision and can accept a newly shared contract. Revoke QA while it is offline. Enforce the agreed freshness policy during the partition and deny further reads, assignments and downloads once revocation is known. Previously delivered copies may persist.
- [ ] **A8 · Preserve compatibility.** Upgrade a populated home, retain mail and task IDs, exchange text with a basic A2A peer and cancel authorized work. An unsupported task timeline extension must disclose no protected payload. Confirm direct discussions, status visibility, sender-only cancellation and wake behavior remain intact. A late reply cannot reopen canceled work.
- [ ] **A9 · Work from a messaging app (optional).** With integrations disabled, verify zero bot traffic. For each adapter, use a mock chat to ask an agent a question, receive its response, read authorized history, answer a pending question and assign a rerun. Verify the answer reaches only the asking session and replaying the command creates no second assignment. Reject an unlinked sender, a revoked chat and a stale reply. Compare a summary with its approved preview, simulate rate limits and a lost response, and verify no private content, credentials, file links or unintended mentions leave the device. History reads and retries must leave inbox state and wake counts unchanged.
- [ ] **A10 · Complete a coding handoff.** Follow the OAuth example across three repositories, two devices and at least two providers. Link the backend contract, frontend build reference and QA report to their producers. A failing report leaves follow-up work visible. After a fix and rerun, recover both reports and the developer’s review decision. Verify no unapproved tool invocation, automatic reassignment, private path disclosure or duplicate work request occurred.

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

**Naming.** Retain `agent-mesh` for this plan. The name `agent-room` emphasizes the conversation interface. Rainyflash already uses the [same project name and CLI command](https://github.com/rainyflash/agent-room/blob/ddabf8c2d9722ccfbfd1c4c748722e5e92c1f04b/apps/agent-room-cli/README.md#L12-L20) for a closely related workflow. Any future rename must account for the [installer](../../install.sh#L5), [existing home](../../src/cli.rs#L481), [plugin identity](../../.claude-plugin/marketplace.json) and scripted invocations. An upgrade must find existing identities, credentials and history without silently creating a second home.

## Pre-implementation review

### Decisions to verify

Use the same task, participants and intended outcome to compare alternatives. Record incorrect deliveries, unapproved disclosures and repeated assignments alongside setup steps and recovery time. P1 and N1 can proceed independently.

| Slice | Prepare now | Decision rule |
| --- | --- | --- |
| L1 · Persistence | Sketch the objective, audience history, event IDs and assignment links. In a disposable populated home, link a directed event to a mailbox task in one transaction. | A rollback leaves neither record. Retrying creates one of each. Existing IDs survive upgrade. Passive events create zero mailbox entries. |
| L2 · Routing and review | Trace the OAuth example in CLI and JSON with duplicate checkout names, a private reply and two tasks sharing one participant. | Resolve exactly one assignee or refuse delivery. Compare visible event IDs after restart. Reads must leave mail, presence, task state and wake counts unchanged. |
| F1 · Local files | Model offer, decline, accept and explicit handoff using a staged snapshot. Change the source after offering it and include duplicate filenames. | Deliver the approved digest or fail. Never overwrite a worktree file implicitly. A declined offer creates no recipient file. Acceptance alone sends nothing to a model. |
| P1 · Protocol | Write fixtures for plain text, a shared decision, an assignment and an unsupported version. Map local IDs to peer-scoped task and context IDs. The [custom handler](../../src/a2a.rs#L237-L245) currently ignores `ServiceParams`. | Require advertisement, request activation and authorization separately. Test each missing condition. Send no protected payload to an incompatible peer and preserve ordinary text. Round-trip counters exactly. |
| N1 · Network | Run the [direct transport comparison](#direct-transport-comparison) with two devices. Record addresses, setup steps, failures and third-party traffic. | Accept a supported route only after authenticated calls succeed both ways with no external discovery or relay. A blocked route must fail explicitly. |
| T1 · Identity | Draft an access matrix for two devices reusing IDs. Rehearse an atomic index replacement on a copy. Keep legacy `@a2a` work in a separate trust scope. | Retries deduplicate per verified sender and recipient. Neither peer can read or cancel the other's task. Rollback preserves legacy data and access rules. |
| G1 · Membership | Model pending, granted, expired, rejected and revoked invitations. Walk through device approval, selected agents, task access and a disconnected owner. | Pending peers see no catalog. Without fresh authority defer new grants and protected transfers. After reconnect, recheck queued work before delivery. Record the maximum stale access window. |
| S1 · Replay | Simulate two origins with durable per-timeline counters. Deliver `1, 3, 3, 2` from one, interleave the other and restart before `2`. Start new readers at their authorized boundary. | Acknowledge only contiguous durable events per origin. Progress stays at `1` until `2` arrives, then reaches `3` once. Distinguish withheld ranges from missing data without disclosing private events. Never wake on replay. |
| F2 · Remote files | Prototype a bounded stream with a peer-specific credential. The [current HTTP client](../../src/http.rs#L43-L55) sets a default bearer and a ten-second timeout. The [result parser](../../src/remote.rs#L107-L153) extracts only text. | Preserve file references separately. Reject unexpected origins and redirects. Reauthorize each range, verify the offset and content version, restart safely on a full response and reject a changed digest. Measure peak memory and disk use. |
| X1 · Optional bots | Use mock Telegram and Discord chats to replay a command, answer a question from the wrong thread and request history after revocation. Simulate a lost response. | Create one assignment, reject the unrelated answer and disclose no revoked history. Report uncertain delivery before retrying. Run core checks without bot credentials. |

### Direct transport comparison

Start with two peer-local HTTPS proxies and the existing A2A JSON-RPC client. Preserve the [listener and authentication requirements](../../prospec/CONSTITUTION.md#L71-L77). Try a LAN, routable IPv6 where available and an intentionally blocked route. Capture the actual destinations and failure time in both directions. A direct-only release may require operator-configured reachability. Treat alternative transports as isolated experiments. Changing the HTTPS boundary would require a separate review of the project trust rules.

| Candidate | What would justify a trial? | Constraint to verify |
| --- | --- | --- |
| HTTPS + JSON-RPC and HTTP ranges | Baseline for every run. Measure setup cost and interrupted transfers. | Keep credentials on the approved origin. No hosted rendezvous or fallback. |
| Rust libp2p | Evaluate if peer identity and connection management dominate setup. | Test known addresses first. [DCUtR](https://docs.rs/libp2p/latest/libp2p/dcutr/index.html) upgrades a relayed connection, which violates the direct-only requirement even if the final path is direct. |
| Iroh | Evaluate if a direct QUIC path addresses a measured connection or file-transfer problem. | Start with an [empty endpoint builder](https://docs.rs/iroh/latest/iroh/endpoint/struct.Builder.html) and explicit addresses. Verify zero relay or lookup traffic and document how standard A2A clients connect. |
| A2A gRPC | Benchmark only if the HTTPS baseline misses a defined throughput or streaming goal. | Compare the same payloads, authorization and interruptions. A binding change alone supplies neither discovery nor resumable upload semantics. |

## Open decisions

| Before | Question | Proposed starting point and evidence needed |
| --- | --- | --- |
| L1 | How does a caller start or extend a shared task? | Compare starting with a named delegation against linking an existing assignment with an explicit audience and preview. Begin with the former. Keep earlier private material out of both paths. |
| L2 | What constitutes acceptance? | Show outstanding work and let the developer record the review decision. Test a completed QA assignment with a failing report before considering automatic status aggregation. |
| P1 | How much of A2A belongs in local storage? | Map existing rows to A2A at the boundary. Round-trip local and remote task fixtures before changing persistent IDs. |
| N1 | Which direct networks must work on day one? | Test LAN, routable IPv6 and isolated NATs. Record reachability, configuration and observed traffic. Decide if requiring a device-local HTTPS proxy is acceptable. |
| T1 | How are credentials issued, rotated and recovered? | Evaluate per-device credentials, independent identity verification and loss of a device. Define migration from the existing token before enabling group access. |
| G1 | What happens when the owner is offline or devices disagree about membership? | Begin with a single membership authority. Require current authorization for sensitive operations. Define freshness, ownership transfer and partition behavior before promising offline collaboration. |
| S1 | How long do histories persist and which copies can be recovered? | Define retention, deletion, encryption at rest, maximum participants per task and missing-history behavior. Measure storage growth and reconnect cost with concurrent writers. |
| F1 / F2 | Which files can be sent and how large can they be? | Keep the first release reference-only. Set quotas, expiry and resume windows from measured memory, bandwidth and disk use. |
| X1 | Who may link a chat, read history, issue commands or answer questions? | Start with one operator-approved account and chat per task. Define how participants approve shared content and revoke access. Test each action separately. |

## Issue handoff

Start with **L1 (task records)** and **L2 (cross-repository delegation and review)**. For each issue, record the developer objective, worktrees or device labels, intended assignee, visible data, expected evidence, dependencies, excluded work and observable failure cases.

Map R1–R3 to A1–A8 and the integrated A10 handoff before closing the core plan. Track the optional Phase 3 integrations (R4 and A9) separately for Telegram and Discord. A bot outage must never block assignment, file delivery, review or recovery.

## Technical evidence

### Evidence at the baseline

**A2A on one host.** On macOS arm64 with Rust 1.98, `cargo test --offline --locked --test a2a -- --test-threads=1` passed 6/6 tests. The [four-daemon case](../../tests/a2a.rs#L250-L297) completed all 12 directed pairs on loopback. Cross-host HTTPS, NAT traversal and group authorization remain untested.

The following experiments used disposable fixtures at the baseline. They describe existing behavior or isolated models. They do not certify the proposed features.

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

**Serialization probes.** Encode one zero-filled `Part.raw` in a compact JSON-RPC `SendMessage`. The minimal envelope uses request ID `1`, user message ID `m` and no optional fields. The second envelope models UUID request and message IDs and the [current client configuration](../../src/remote.rs#L69-L83). Binary sizes measure only the protobuf request using the second configuration, excluding transport framing.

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

The [HTTP body limit](../../src/a2a.rs#L67), [text-only handler](../../src/a2a.rs#L260-L266) and [message limit](../../src/store.rs#L203-L204) act independently. [Local IPC](../../src/main.rs#L131-L136) also needs a newline within 131,072 bytes. Raising the HTTP limit alone cannot enable file exchange. The [direct transfer proposal](#direct-p2p-file-transfer) requires negotiated attachment support, a bounded download path and separate permission checks.

#### SQLite identity and recovery

Four initial checks against the [current schema](../../src/schema.sql#L6-L28) on SQLite 3.54.0 found sender collisions, a persistent legacy index, row reuse and shared mailbox side effects. Different senders with the same destination and remote ID collided even with different contexts. Reissuing `CREATE UNIQUE INDEX IF NOT EXISTS inbound_id` or adding a wider index retained the old constraint. Migrate it explicitly and bind [task access](../../src/store.rs#L837-L874) to the authenticated peer.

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

An in-memory mailbox containing a passive post and a delegation let [pending delivery](../../src/store.rs#L116-L121) clear both. In a separate live daemon, inspect two submitted tasks and their messages after each command, allowing more than one second between reads.

| Operation in order | Seen / pending on both messages | Both tasks | Session last seen |
| --- | --- | --- | --- |
| Initial state | 0 / 1 | submitted | Baseline |
| `inbox --peek` | 0 / 1 | submitted | Advanced |
| `history` | 0 / 1 | submitted | Advanced |
| `inbox` | 1 / 0 | working | Advanced |
| `inbox --all --peek` | 1 / 0 | working | Advanced |

The [shared query path](../../src/store.rs#L321-L343) refreshes the caller even for a peek. [Runtime pickup](../../src/store.rs#L496-L512) consumes unread mail before the [runtime checks the message kind](../../src/runtime.rs#L123-L130). A polling observer could affect [runtime expiry](../../src/store.rs#L723-L731). Keep passive posts out of the mailbox and test that reviewing a task never renews a session. The experiment measured the timestamp change. It did not run a live managed model.
