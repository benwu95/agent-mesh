# preserve-claude-workspace — Archive Summary

- **Archived**: 2026-12-21
- **Original Created**: 2026-12-21T17:21:21.404Z
- **Quality Grade**: S
- **Plan Decision**: option-a (graded_by: in-session)

## User Story

As a developer coordinating multiple repositories in one native Claude conversation, I want prompts and compaction to keep the launch workspace so routing, Skills and reminders stay with that conversation.

## Affected Modules

| Module | Impact | Description |
|---|---|---|
| runtime | High | Resolve the launch workspace from project or host evidence before discovering Skills. |
| sessions | High | Expose eligible native bindings to hooks and recheck them before updating presence or claiming reminders. |
| tests | High | Exercise directory changes, compaction, expiry, startup policy and conflicting bindings in isolated homes. |

## Requirements

| REQ ID | Status | Description |
|---|---|---|
| REQ-HOOKS-AND-NOTIFICATIONS-003 | MODIFIED | Keep the native Claude launch workspace across verified continuations and reject conflicts without consuming reminders. |

## Completion

- **Tasks** 7/7 code tasks (100%) and 1/1 verification task.
- **Acceptance Criteria** 5/5 scenarios.

## Review & Verify

- **Review** Two full rounds found 0 critical and 1 distinct major issue. An enclosing Claude process could mask project-only recovery in tests. The second reviewer verified that the fixtures start without an inherited host.
- **Verify** Grade S. Tasks, delta spec, all 12 Constitution rules, Knowledge and tests passed. Design was inapplicable. All 105 Rust tests and the isolated terminal fixture passed on macOS arm64.
- **Quality Log** Planning narrowed stale-binding detection to observable eligibility, workspace and host changes. The first review flagged inherited host evidence. Both warnings were resolved with no failures.
