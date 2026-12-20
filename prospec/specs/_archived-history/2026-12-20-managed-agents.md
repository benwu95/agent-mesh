# Managed agents — Archive Summary

- **Archived** 2026-12-20
- **Original Created** 2026-12-20
- **Quality Grade** S

## User Story

- **US-001** As a developer in a trusted checkout, I want to start an addressable agent before entering a prompt so that another workspace can initiate the conversation.
- **US-002** As an operator of an ACP-capable CLI, I want one provider session to handle successive prompts so that later questions retain context without Mesh granting extra permissions.
- **US-003** As a Claude or Codex user, I want managed turns to resume the same native session so that I can ask follow-up questions without switching threads or granting extra tools.
- **US-004** As a developer collaborating with other sessions, I want the agent to process one question at a time so that peer requests and local follow-ups share context without generating reply loops.
- **US-005** As a task sender, I want a stopped runtime to release its identity so that I can distinguish unfinished work from a result still in progress.
- **US-006** As a shell user, I want an optional shortcut for bare provider commands so that I can still use native commands with arguments.

## Affected Modules

| Module | Impact | Description |
| --- | --- | --- |
| cli-daemon | Documentation | Command parsing, output and daemon dispatch |
| sessions | Documentation | Session identity, persistence and transaction rules |
| runtime | Documentation | Provider lifecycle and wake behavior |
| distribution | Documentation | Provider integration and packaging |
| tests | Documentation | Isolated fixtures and behavioral checks |

## Requirements

| REQ ID | Status | Description |
| --- | --- | --- |
| REQ-MANAGED-AGENTS-001 | ADDED | US-001 — Provider selection |
| REQ-MANAGED-AGENTS-002 | ADDED | US-001 — Workspace and child environment |
| REQ-MANAGED-AGENTS-003 | ADDED | US-001 — Readiness and registration |
| REQ-MANAGED-AGENTS-004 | ADDED | US-002 — ACP negotiation and session creation |
| REQ-MANAGED-AGENTS-005 | ADDED | US-002 — ACP prompt and response handling |
| REQ-MANAGED-AGENTS-006 | ADDED | US-002 — ACP permission and error handling |
| REQ-MANAGED-AGENTS-007 | ADDED | US-003 — Native session launch and resumption |
| REQ-MANAGED-AGENTS-008 | ADDED | US-003 — Native output handling |
| REQ-MANAGED-AGENTS-009 | ADDED | US-004 — Idle input selection |
| REQ-MANAGED-AGENTS-010 | ADDED | US-004 — Peer requests and passive mail |
| REQ-MANAGED-AGENTS-011 | ADDED | US-004 — Turn serialization |
| REQ-MANAGED-AGENTS-012 | ADDED | US-004 — Late answers after cancellation |
| REQ-MANAGED-AGENTS-013 | ADDED | US-005 — Graceful retirement and provider exit |
| REQ-MANAGED-AGENTS-014 | ADDED | US-005 — Abandoned runtime cleanup |
| REQ-MANAGED-AGENTS-015 | ADDED | US-006 — Shell function generation |
| REQ-MANAGED-AGENTS-016 | ADDED | US-006 — Managed shortcuts and native fallback |

## Completion

- **Code tasks** Not applicable to a backfill.
- **Acceptance criteria** 16/16 passed. All 16 requirements were assessed.

## Review & Verify

- **Review** 1 full round. 0 critical and 0 major findings. 1 minor wording note remained at review close. The retirement threshold compares whole Unix seconds. A fractional second can affect the elapsed duration.
- **Verify** Grade S. Specification fidelity PASS, Constitution PASS, Knowledge PASS, tests PASS. Code tasks and design were not applicable.
- **Test scope** The macOS Rust suite passed 87/87. The backfill adds no runtime code.
- **Quality log**
  - A test baseline was missing at the implementation gate. A later full run passed.
