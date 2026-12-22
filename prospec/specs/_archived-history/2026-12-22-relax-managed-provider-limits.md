# relax-managed-provider-limits — Archive Summary

- **Archived**: 2026-12-22
- **Original Created**: 2026-12-22T12:57:22.441Z
- **Quality Grade**: S

## User Story

A developer running managed Claude or Codex can upgrade the provider without losing edits. Startup observes the write sandbox before the agent becomes ready. Codex keeps its own subagent default and both providers can search the web in every access mode.

## Affected Modules

| Module | Impact | Description |
| --- | --- | --- |
| runtime | High | Require a minimum version, observe the write boundary, allow web search and keep one signal listener. |
| tests | High | Cover versions, sandbox failures, cleanup, interrupted startup and provider arguments. |
| cli-daemon | Low | Update the paired managed agent guides. |

## Requirements

| REQ ID | Status | Description |
| --- | --- | --- |
| REQ-RUNTIME-001 | MODIFIED | Check a minimum version and an observed write boundary before readiness. |
| REQ-MANAGED-AGENTS-007 | MODIFIED | Offer web search in both modes and leave subagents to Codex. |
| REQ-MANAGED-AGENTS-010 | MODIFIED | Limit query disclosure and contact with other Mesh agents. |

## Completion

- **Tasks**: 11/11 code tasks (100%). All four verification tasks are also complete.
- **Success criteria**: 4/4. Accepted versions went from 2/6 to 6/6, detected sandbox failures from 0/5 to 5/5, web search from 1/4 to 4/4 and Codex subagents from 0/2 to 2/2.

## Review & Verify

- **Review**: Three full rounds found one critical, two major and two minor issues. The critical was a stop request lost during registration. The majors were unpinned startup check inputs and an intermittent new test. All were fixed except one minor that predates the change: old_or_mismatched_daemon_cannot_enable_writes can fail intermittently on macOS.
- **Verify**: Grade S. Tasks, Knowledge, tests, three requirements and twelve Constitution rules passed. Design was inapplicable. All 126 macOS tests passed. In a Linux container 7 runtime and 12 write mode tests passed. Changed modules passed Clippy for the Windows target. The full Windows build was left to CI.
- **Quality Log**: Planning advised on Landlock and /dev/null, silent sandbox fixtures, cleanup after a timeout, version errors and Spec wording. Task checks required two corrections, which were confirmed. No FAIL entries.
- **Scope**: The installed Codex 0.179.0 and Claude Code 2.1.355 ran against loopback model APIs. No live model was called. The startup check samples locations and cannot prove the full policy of a later turn.
