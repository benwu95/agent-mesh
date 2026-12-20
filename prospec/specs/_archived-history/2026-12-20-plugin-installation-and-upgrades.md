# Plugin installation and upgrades — Archive Summary

- **Archived** 2026-12-20
- **Original Created** 2026-12-20
- **Quality Grade** A

## User Story

- **US-001** As a macOS or Linux developer, I want to select the install source separately from the components so that I can use a published release or test a checkout before release.
- **US-002** As a first-time user, I want to review detected integrations or select a batch mode so that I can install just the components I use.
- **US-003** As an agent user, I want the plugin to find the shared executable so that I can start a session without a separate setup wizard.
- **US-004** As an operator with an extracted release, I want to install a checked binary and its bundled integrations so that I can use native host commands without building Rust locally.
- **US-005** As a user of multiple provider CLIs, I want to control each native installation so that I can update or remove plugins without losing Mesh state.
- **US-006** As an existing plugin user, I want repeat installs to reuse unchanged files so that my provider registrations and approved Codex hooks remain undisturbed when content matches.
- **US-007** As a release maintainer, I want the shipped CLI, Skill and provider manifests checked together so that users receive compatible artifacts for their platform.

## Affected Modules

| Module | Impact | Description |
| --- | --- | --- |
| cli-daemon | Documentation | Command parsing, output and daemon dispatch |
| distribution | Documentation | Provider integration and packaging |
| tests | Documentation | Isolated fixtures and behavioral checks |

## Requirements

| REQ ID | Status | Description |
| --- | --- | --- |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-001 | ADDED | US-001 — Release artifact selection |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-002 | ADDED | US-001 — Download integrity checks |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-003 | ADDED | US-001 — Local source builds |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-004 | ADDED | US-002 — Interactive component selection |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-005 | ADDED | US-002 — Unattended installation |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-006 | ADDED | US-002 — CLI-only installation |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-007 | ADDED | US-003 — Unix launcher resolution |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-008 | ADDED | US-003 — Startup bootstrap |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-009 | ADDED | US-003 — Missing CLI outside startup |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-010 | ADDED | US-003 — Standalone Skill output |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-011 | ADDED | US-004 — Unix archive installation |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-012 | ADDED | US-004 — Windows archive installation |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-013 | ADDED | US-004 — Archive validation |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-014 | ADDED | US-005 — Provider change preview |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-015 | ADDED | US-005 — Explicit source validation |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-016 | ADDED | US-005 — Fresh provider registration |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-017 | ADDED | US-005 — In-place marketplace updates |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-018 | ADDED | US-005 — Provider removal |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-019 | ADDED | US-006 — Bundled plugin publication |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-020 | ADDED | US-006 — Legacy marketplace migration |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-021 | ADDED | US-006 — Unchanged installation |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-022 | ADDED | US-006 — Publication failure recovery |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-023 | ADDED | US-006 — Post-publication cleanup |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-024 | ADDED | US-007 — Unix release packaging |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-025 | ADDED | US-007 — Windows release packaging |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-026 | ADDED | US-007 — Tagged release checks |

## Completion

- **Code tasks** Not applicable to a backfill.
- **Acceptance criteria** 26/26 passed. All 26 requirements were assessed.

## Review & Verify

- **Review** 2 full rounds. 0 critical and 3 major findings. The required corrections passed a subsequent review. Windows package hooks invoke the binary directly. Legacy cleanup recognizes literal directory references only.
- **Verify** Grade A. Specification fidelity not-adjudicated, Constitution PASS, Knowledge PASS, tests PASS. Code tasks and design were not applicable.
- **Test scope** The macOS Rust suite passed 87/87. The backfill adds no runtime code.
- **Quality log**
  - Document Unix launcher scope, manifest checks and literal reference detection.
  - Review amended the acceptance baseline after implementation. Existing behavior is observable, but the original pre-implementation intent cannot be independently established.
- **Baseline** The local archive retains the original and revised acceptance scenarios (late capture).
- **Existing code findings** Publication can replace edits to expected files. A literal search can miss escaped references to a legacy directory.
