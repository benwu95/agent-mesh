# Delivery and upgrade guards — Archive Summary

- **Archived** 2026-12-20
- **Original Created** 2026-12-20
- **Quality Grade** S
- **Plan Decision**: option-b (graded_by: human)

## User Story

- **US-001** As a session owner, I want only actionable work to start an active wake so that a reply or broadcast cannot start a paid turn.
- **US-002** As a discussion participant, I want a failed follow-up to leave my turn intact so that I can choose how to proceed.
- **US-003** As an A2A caller, I want usable remote identifiers and terminal failure responses so that abandoned work does not wait indefinitely.
- **US-004** As a plugin user, I want cleanup to respect escaped configuration paths so that an upgrade cannot delete a still-referenced package.

## Affected Modules

| Module | Impact | Description |
| --- | --- | --- |
| sessions | High | Check wake eligibility, protect discussion turns and recover outbound tasks. |
| networking | High | Carry validated task IDs and expose terminal failures through the SDK. |
| cli-daemon | Medium | Pass typed outcomes through exchange, polling and cancellation. |
| runtime | Low | Clarify active wake behavior and passive inbox access in the shared Skill. |
| distribution | Medium | Check decoded references before removing legacy packages. |
| tests | High | Exercise isolated stores, authenticated task requests and temporary package copies. |

## Requirements

| Requirement | Change | Behavior |
| --- | --- | --- |
| REQ-HOOKS-AND-NOTIFICATIONS-014 | MODIFIED | Wake claims |
| REQ-MESSAGING-AND-DISCUSSIONS-010 | MODIFIED | Follow-up routing |
| REQ-MESSAGING-AND-DISCUSSIONS-013 | MODIFIED | Explicit inactive recipients |
| REQ-A2A-INTEROPERABILITY-012 | MODIFIED | Immediate and blocking responses |
| REQ-A2A-INTEROPERABILITY-013 | MODIFIED | Task lookup and cancellation |
| REQ-A2A-INTEROPERABILITY-017 | MODIFIED | Direct peer responses |
| REQ-A2A-INTEROPERABILITY-020 | MODIFIED | Initial exchange failure |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-023 | MODIFIED | Post-publication cleanup |

## Completion

- **Tasks** 15/15 code tasks (100%) and 3/3 verification checks.
- **Acceptance Criteria** 11/11 frozen scenarios.

## Review & Verify

- **Review** Two full rounds found no critical issues and one major performance issue. The second round confirmed that a claim uses the destination index to avoid scanning other recipients' pending messages.
- **Verify** Grade S. Task completion, Knowledge, tests, all eight requirements and all twelve Constitution principles passed. Visual design was inapplicable. The locked Rust suite passed 98/98 on macOS arm64. Native Linux and Windows were not run.
- **Quality Log** The plan warned about duplicate JSON keys hiding references. The collector visits every member and a regression covers repeated keys. The initial review warned about per-claim scans. Both concerns were addressed. No failed stations.
