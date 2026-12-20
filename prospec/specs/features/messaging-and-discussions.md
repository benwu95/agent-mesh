---
feature: messaging-and-discussions
status: active
last_updated: 2026-12-20
story_count: 5
req_count: 15
---

# Messages and discussions

## Who & Why

**Target users** — Agents and developers collaborating across terminals.

Participants need to ask questions and follow the right conversation without losing unread work. A sender can distinguish a linked answer from unrelated mail and deliberately leave a request for an inactive identity.

## User Stories & Behavior Specifications

### US-001: Exchange a direct message or broadcast [P0]

As a registered sender, I want to reach one collaborator or my visible local group so that I can coordinate across terminals.

#### REQ-MESSAGING-AND-DISCUSSIONS-001: Direct delivery

- WHEN a local sender addresses a distinct eligible local mailbox with `send`, THEN the store assigns a message ID and inserts an unread, pending message. It rejects missing or remote caller identities, self-delivery, whitespace-only text and bodies over 65,536 bytes.

#### REQ-MESSAGING-AND-DISCUSSIONS-002: Broadcast recipients

- WHEN the sender broadcasts, THEN each other visible active local session receives a separate message. The sender, remote peers and inactive sessions receive none. The result is an empty array if nobody qualifies.

#### REQ-MESSAGING-AND-DISCUSSIONS-003: Reply linkage

- WHEN the recipient replies to an ordinary local message, THEN the original becomes read, its notice is cleared and a new reply points to the received ID. Other sessions cannot forge that reply. Ordinary messages can receive multiple direct responses.

### US-002: Read privately and distinguish inspection from consumption [P0]

As a recipient, I want to preview and consume mail separately so that checking for work preserves unread requests until I take them.

#### REQ-MESSAGING-AND-DISCUSSIONS-004: Inbox consumption

- WHEN the recipient uses `inbox`, THEN unread mail arrives in insertion order. A consuming read clears unread and pending flags in the same transaction. Concurrent readers cannot both consume the same unread item.

#### REQ-MESSAGING-AND-DISCUSSIONS-005: Unread and historical views

- WHEN the caller adds `--all`, THEN previously read mail is included. Adding `--peek` preserves read flags and task pickup. The mailbox survives a daemon restart.

#### REQ-MESSAGING-AND-DISCUSSIONS-006: History access

- WHEN a caller opens `history`, THEN the store returns at most 100 sent or received messages, newest first, without consuming them. This is a participant query. The separate operator dashboard in `session-discovery` has a wider view.

### US-003: Check only the responses to one request [P0]

As the original sender, I want to check one message without reading unrelated mail so that I can wait for a specific answer without claiming other work.

#### REQ-MESSAGING-AND-DISCUSSIONS-007: Direct response queries

- WHEN the sender calls `replies MESSAGE_ID`, THEN only direct children from the original recipient to that sender appear in insertion order, including previously read responses. Before any answer, the result is empty.

#### REQ-MESSAGING-AND-DISCUSSIONS-008: Response ownership

- WHEN the caller did not send that message, THEN the lookup reports the same error as a missing ID. Querying replies leaves unread mail and unrelated tasks untouched.

### US-004: Continue a discussion with the original participant [P0]

As a collaborator, I want to exchange follow-up questions with the same session so that later arrivals cannot change the audience.

#### REQ-MESSAGING-AND-DISCUSSIONS-009: Discussion creation

- WHEN a caller opens `discuss`, THEN a local discussion root is created without creating a task. A remote recipient is rejected.

#### REQ-MESSAGING-AND-DISCUSSIONS-010: Follow-up routing

- WHEN the recipient uses `follow-up` on an unanswered discussion turn, THEN the store checks the original sender in the same transaction. A stopped foreground runtime is rejected without changing the parent, adding a message or redirecting delivery. Otherwise the next message targets the eligible previous sender and links to that turn. A later session in the same checkout cannot substitute itself.

#### REQ-MESSAGING-AND-DISCUSSIONS-011: Discussion closure

- WHEN a participant closes a turn with `reply`, THEN the store rejects additional answers to that turn and continuation or reply to its closing answer. The Skill separately instructs agents to avoid reply loops.

#### REQ-MESSAGING-AND-DISCUSSIONS-012: Thread visibility

- WHEN a participant opens `thread` from any member including the closing reply, THEN the store finds the discussion root and returns the exchange in order. Unrelated IDs and third-party access fail.

### US-005: Leave mail for a known inactive session [P0]

As a sender, I want to leave work for an unavailable collaborator so that the intended conversation can resume later.

#### REQ-MESSAGING-AND-DISCUSSIONS-013: Explicit inactive recipients

- WHEN a sender pins an eligible offline or unknown local session for a send, discussion or delegation, THEN the receipt contains `delivery=queued` and `recipient_status`. A follow-up on an unanswered discussion turn returns the same receipt if the inactive partner has an eligible resumable mailbox. A stopped foreground runtime is ineligible.

#### REQ-MESSAGING-AND-DISCUSSIONS-014: Ineligible destinations

- WHEN a recipient is unregistered, absent, or a stopped foreground runtime, THEN it cannot receive a new direct offline request. Pending mail alone cannot start a wake for an inactive identity.

#### REQ-MESSAGING-AND-DISCUSSIONS-015: Queue continuity across restarts

- WHEN the daemon restarts and another ID joins first, THEN that ID does not inherit the queue. The original identity can rejoin its workspace and read surviving messages in order.

## Edge Cases

- A stopped foreground runtime cannot reclaim its original identity. Its old mailbox cannot accept a follow-up, and the original turn stays unanswered.

## Success Criteria

A recipient can preview unread mail, consume it once and reply to the original message. Another identity cannot take over the thread or inherit the queue.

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
| 2026-12-20 | fix-delivery-and-upgrade-guards | MODIFIED REQ-MESSAGING-AND-DISCUSSIONS-010; MODIFIED REQ-MESSAGING-AND-DISCUSSIONS-013 | REQ-MESSAGING-AND-DISCUSSIONS-010, REQ-MESSAGING-AND-DISCUSSIONS-013 |
| 2026-12-20 | messaging-and-discussions | Created from archive | REQ-MESSAGING-AND-DISCUSSIONS-001, REQ-MESSAGING-AND-DISCUSSIONS-002, REQ-MESSAGING-AND-DISCUSSIONS-003, REQ-MESSAGING-AND-DISCUSSIONS-004, REQ-MESSAGING-AND-DISCUSSIONS-005, REQ-MESSAGING-AND-DISCUSSIONS-006, REQ-MESSAGING-AND-DISCUSSIONS-007, REQ-MESSAGING-AND-DISCUSSIONS-008, REQ-MESSAGING-AND-DISCUSSIONS-009, REQ-MESSAGING-AND-DISCUSSIONS-010, REQ-MESSAGING-AND-DISCUSSIONS-011, REQ-MESSAGING-AND-DISCUSSIONS-012, REQ-MESSAGING-AND-DISCUSSIONS-013, REQ-MESSAGING-AND-DISCUSSIONS-014, REQ-MESSAGING-AND-DISCUSSIONS-015 |
