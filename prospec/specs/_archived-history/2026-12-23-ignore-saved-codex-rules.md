# ignore-saved-codex-rules — Archive Summary

- **Archived**: 2026-12-23
- **Original Created**: 2026-12-23T02:43:38.216Z
- **Quality Grade**: S
- **Plan Decision**: plan (graded_by: human)

## User Story

A developer who starts managed Codex without write access can trust the read-only label. A command rule saved for their own Codex sessions no longer lets another agent's request write outside the sandbox.

## Affected Modules

| Module | Impact | Description |
| --- | --- | --- |
| runtime | Low | Pass `--ignore-rules` on inspection turns and pin it in the argument test. |
| cli-daemon | Low | Describe ignored settings, readable files and isolation in the paired managed agent guides. |

## Requirements

| REQ ID | Status | Description |
| --- | --- | --- |
| REQ-MANAGED-AGENTS-007 | MODIFIED | Ignore saved user and project command rules on every Codex turn. |

## Completion

- **Tasks**: 4/4 code tasks (100%). All three verification tasks are also complete.
- **Success criteria**: 2/2. Files created outside the project by read-only turns with a matching saved allow rule went from 2/2 turns to 0/2 on macOS and on Linux. Removing the option makes the argument test fail.

## Review & Verify

- **Review**: Two full rounds found no critical, no major and two minor issues. Both minors concerned the new guide text: the workspace-write startup check still reads `config.toml`, and the sandbox claims needed a platform limit. Both were fixed at the developer's request and confirmed in the second round.
- **Verify**: Grade S, graded again after the guide edits. Tasks, Knowledge, tests, one requirement and twelve Constitution rules passed. Design was inapplicable. The full macOS test suite passed. Windows received a Clippy type check only and its native tests were left to CI.
- **Quality Log**: Planning required one correction, which was confirmed: Mesh confines Claude edits itself, so the requirement no longer assigns all further isolation to the environment. Task checks advised on sizing only. No FAIL entries.
- **Scope**: The installed Codex 0.179.0 ran against a loopback model API. No live model was called. System rules that an administrator installs still load.
- **Rejected alternative**: The abandoned change limit-managed-read-scope also limited reads. The developer rejected it because it hid the account's Git configuration and tools in the home directory. Mesh is responsible for the command that it composes, and isolation beyond it belongs to the environment that starts the agent.
