# A2A interoperability — Archive Summary

- **Archived** 2026-12-20
- **Original Created** 2026-12-20
- **Quality Grade** A

## User Story

- **US-001** As a daemon operator, I want to opt into authenticated access to local agents so that trusted clients can discover the Skills I explicitly publish.
- **US-002** As a Mesh operator, I want a local alias for a validated remote interface so that local agents can exchange work without handling the peer's bearer value.
- **US-003** As an A2A client, I want retries to recover the same task so that a repeated request does not duplicate work in the recipient's inbox.
- **US-004** As a remote caller, I want either a blocking result or a task handle so that I can follow asynchronous work and withdraw an unfinished request.
- **US-005** As a local agent, I want to use familiar message and task commands with a peer so that I can track results under my own daemon's ID.
- **US-006** As a requester, I want ambiguous delivery and lost contact to remain visible so that I can check with the peer before retrying.

## Affected Modules

| Module | Impact | Description |
| --- | --- | --- |
| cli-daemon | Documentation | Command parsing, output and daemon dispatch |
| sessions | Documentation | Session identity, persistence and transaction rules |
| networking | Documentation | A2A transport or shared HTTP policy |
| runtime | Documentation | Provider lifecycle and wake behavior |
| tests | Documentation | Isolated fixtures and behavioral checks |

## Requirements

| REQ ID | Status | Description |
| --- | --- | --- |
| REQ-A2A-INTEROPERABILITY-001 | ADDED | US-001 — Listener opt-in |
| REQ-A2A-INTEROPERABILITY-002 | ADDED | US-001 — Session card publication |
| REQ-A2A-INTEROPERABILITY-003 | ADDED | US-001 — Card and RPC authentication |
| REQ-A2A-INTEROPERABILITY-004 | ADDED | US-001 — Authenticated card retrieval |
| REQ-A2A-INTEROPERABILITY-005 | ADDED | US-002 — Peer registration |
| REQ-A2A-INTEROPERABILITY-006 | ADDED | US-002 — Outbound endpoint policy |
| REQ-A2A-INTEROPERABILITY-007 | ADDED | US-002 — Credential lookup |
| REQ-A2A-INTEROPERABILITY-008 | ADDED | US-002 — Peer removal |
| REQ-A2A-INTEROPERABILITY-009 | ADDED | US-003 — Inbound message validation |
| REQ-A2A-INTEROPERABILITY-010 | ADDED | US-003 — Task creation and text limits |
| REQ-A2A-INTEROPERABILITY-011 | ADDED | US-003 — Duplicate submission handling |
| REQ-A2A-INTEROPERABILITY-012 | ADDED | US-004 — Immediate and blocking responses |
| REQ-A2A-INTEROPERABILITY-013 | ADDED | US-004 — Task lookup and cancellation |
| REQ-A2A-INTEROPERABILITY-014 | ADDED | US-004 — Unsupported operations |
| REQ-A2A-INTEROPERABILITY-015 | ADDED | US-005 — Remote access from managed sessions |
| REQ-A2A-INTEROPERABILITY-016 | ADDED | US-005 — Outbound submission |
| REQ-A2A-INTEROPERABILITY-017 | ADDED | US-005 — Direct peer responses |
| REQ-A2A-INTEROPERABILITY-018 | ADDED | US-005 — Terminal task responses |
| REQ-A2A-INTEROPERABILITY-019 | ADDED | US-005 — Outbound cancellation |
| REQ-A2A-INTEROPERABILITY-020 | ADDED | US-006 — Initial exchange failure |
| REQ-A2A-INTEROPERABILITY-021 | ADDED | US-006 — Polling acknowledged work |
| REQ-A2A-INTEROPERABILITY-022 | ADDED | US-006 — Poll failure handling |

## Completion

- **Code tasks** Not applicable to a backfill.
- **Acceptance criteria** 21/22 passed. All 22 requirements were assessed.
- **Warnings** 1 of 22 received a warning. The published wording includes the relevant limits.

## Review & Verify

- **Review** 1 full round. 0 critical and 0 major findings. 1 minor wording note remained at review close. The terminal size limit also applies to direct answers. Polling needs a usable remote task ID.
- **Verify** Grade A. Specification fidelity WARN, Constitution PASS, Knowledge PASS, tests PASS. Code tasks and design were not applicable.
- **Test scope** The macOS Rust suite passed 87/87. The backfill adds no runtime code.
- **Quality log**
  - Polling a remote task requires a usable remote ID. Keep the polling condition explicit.
- **Existing code findings** Local delivery can queue a follow-up for a retired runtime. Autonomous adapters can wake on a reply or broadcast.
