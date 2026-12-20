# Native hooks and notifications — Archive Summary

- **Archived** 2026-12-20
- **Original Created** 2026-12-20
- **Quality Grade** A

## User Story

- **US-001** As a developer using a native coding CLI, I want its hooks to identify my current conversation so that the agent can address its own inbox from the right workspace.
- **US-002** As a native agent user, I want hooks to report turn transitions so that my peers can see work in progress without seeing my prompts or tool arguments.
- **US-003** As a developer with multiple sessions open, I want to choose how each session receives notices so that a pending request reaches the intended conversation without silently starting a new model turn.
- **US-004** As an operator integrating a CLI or service, I want to bind a trusted wake adapter so that existing registrations keep their selected adapter source and name when configuration changes.
- **US-005** As a recipient, I want notification failure to remain visible separately from message consumption so that I can recover my mail manually.

## Affected Modules

| Module | Impact | Description |
| --- | --- | --- |
| cli-daemon | Documentation | Command parsing, output and daemon dispatch |
| sessions | Documentation | Session identity, persistence and transaction rules |
| networking | Documentation | A2A transport or shared HTTP policy |
| runtime | Documentation | Provider lifecycle and wake behavior |
| distribution | Documentation | Provider integration and packaging |
| tests | Documentation | Isolated fixtures and behavioral checks |

## Requirements

| REQ ID | Status | Description |
| --- | --- | --- |
| REQ-HOOKS-AND-NOTIFICATIONS-001 | ADDED | US-001 — Native event bindings |
| REQ-HOOKS-AND-NOTIFICATIONS-002 | ADDED | US-001 — Registration exclusions |
| REQ-HOOKS-AND-NOTIFICATIONS-003 | ADDED | US-001 — Conversation identity |
| REQ-HOOKS-AND-NOTIFICATIONS-004 | ADDED | US-001 — Post-join checks |
| REQ-HOOKS-AND-NOTIFICATIONS-005 | ADDED | US-002 — Turn activity reporting |
| REQ-HOOKS-AND-NOTIFICATIONS-006 | ADDED | US-002 — Stop events |
| REQ-HOOKS-AND-NOTIFICATIONS-007 | ADDED | US-003 — Default notification mode |
| REQ-HOOKS-AND-NOTIFICATIONS-008 | ADDED | US-003 — Pending mail reminders |
| REQ-HOOKS-AND-NOTIFICATIONS-009 | ADDED | US-003 — Claude monitor behavior |
| REQ-HOOKS-AND-NOTIFICATIONS-010 | ADDED | US-004 — Wake adapter selection |
| REQ-HOOKS-AND-NOTIFICATIONS-011 | ADDED | US-004 — Command invocation |
| REQ-HOOKS-AND-NOTIFICATIONS-012 | ADDED | US-004 — tmux pane selection |
| REQ-HOOKS-AND-NOTIFICATIONS-013 | ADDED | US-004 — Webhook delivery |
| REQ-HOOKS-AND-NOTIFICATIONS-014 | ADDED | US-005 — Wake claims |
| REQ-HOOKS-AND-NOTIFICATIONS-015 | ADDED | US-005 — Recovery after a failed wake |

## Completion

- **Code tasks** Not applicable to a backfill.
- **Acceptance criteria** 15/15 passed. All 15 requirements were assessed.

## Review & Verify

- **Review** 3 full rounds. 0 critical and 3 major findings. The required corrections passed a subsequent review. Pending mail controls reminders. Commands expand per argument. The registered source and name persist across configuration changes, while destinations can change.
- **Verify** Grade A. Specification fidelity not-adjudicated, Constitution PASS, Knowledge PASS, tests PASS. Code tasks and design were not applicable.
- **Test scope** The macOS Rust suite passed 87/87. The backfill adds no runtime code.
- **Quality log**
  - Pending reminder eligibility and command argument expansion need narrower conditions.
  - The selected adapter name and source persist, but an endpoint may change on restart.
  - Review amended the acceptance baseline after implementation. Existing behavior is observable, but the original pre-implementation intent cannot be independently established.
- **Baseline** The local archive retains the original and revised acceptance scenarios (late capture).
- **Existing code findings** The autonomous wake path can start a model turn for a reply or broadcast.
