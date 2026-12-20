# Setup and daemon lifecycle — Archive Summary

- **Archived** 2026-12-20
- **Original Created** 2026-12-20
- **Quality Grade** A

## User Story

- **US-001** As a developer setting up Agent Mesh, I want to preview and apply selected settings so that I can keep existing provider configuration and control how agents become visible.
- **US-002** As a local operator, I want to inspect effective settings and service availability so that I can diagnose setup without exposing private provider arguments.
- **US-003** As a desktop user, I want login startup tied to my account and Mesh home so that I can enable or remove it without replacing unrelated services.
- **US-004** As an agent operator, I want concurrent clients to reach the same local service so that a first request works without a separately managed terminal.
- **US-005** As a CLI user, I want a bounded request and predictable shutdown so that I can resume work with the same home.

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
| REQ-SETUP-AND-DAEMON-001 | ADDED | US-001 — Interactive setup |
| REQ-SETUP-AND-DAEMON-002 | ADDED | US-001 — Configuration choices |
| REQ-SETUP-AND-DAEMON-003 | ADDED | US-001 — Declined changes and previews |
| REQ-SETUP-AND-DAEMON-004 | ADDED | US-001 — Confirmed configuration writes |
| REQ-SETUP-AND-DAEMON-005 | ADDED | US-001 — Running daemon guidance |
| REQ-SETUP-AND-DAEMON-006 | ADDED | US-002 — Home selection |
| REQ-SETUP-AND-DAEMON-007 | ADDED | US-002 — Configuration inspection |
| REQ-SETUP-AND-DAEMON-008 | ADDED | US-002 — Diagnostic checks |
| REQ-SETUP-AND-DAEMON-009 | ADDED | US-003 — Unix login startup |
| REQ-SETUP-AND-DAEMON-010 | ADDED | US-003 — Windows login startup |
| REQ-SETUP-AND-DAEMON-011 | ADDED | US-004 — On-demand startup |
| REQ-SETUP-AND-DAEMON-012 | ADDED | US-004 — Single daemon ownership |
| REQ-SETUP-AND-DAEMON-013 | ADDED | US-004 — Unix socket access |
| REQ-SETUP-AND-DAEMON-014 | ADDED | US-004 — Windows named pipe access |
| REQ-SETUP-AND-DAEMON-015 | ADDED | US-005 — IPC request handling |
| REQ-SETUP-AND-DAEMON-016 | ADDED | US-005 — Idle shutdown |
| REQ-SETUP-AND-DAEMON-017 | ADDED | US-005 — Explicit stop |

## Completion

- **Code tasks** Not applicable to a backfill.
- **Acceptance criteria** 17/17 passed. All 17 requirements were assessed.

## Review & Verify

- **Review** 2 full rounds. No critical findings and one major finding. The required corrections passed a subsequent review. Changing a key can drop a preceding comment. Socket replacement checks file type.
- **Verify** Grade A. Specification fidelity not-adjudicated, Constitution PASS, Knowledge PASS, tests PASS. Code tasks and design were not applicable.
- **Test scope** The macOS Rust suite passed 87/87. The backfill adds no runtime code.
- **Quality log**
  - Settings preservation must distinguish inline value comments from key annotations.
  - Review amended the acceptance baseline after implementation. Existing behavior is observable, but the original pre-implementation intent cannot be independently established.
- **Baseline** The local archive retains the original and revised acceptance scenarios (late capture).
- **Existing code findings** Setup can discard a comment above a changed key.
