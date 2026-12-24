# add-native-wait — Archive Summary

- **Archived**: 2026-12-24
- **Original Created**: 2026-12-24T15:39:55.066Z
- **Quality Grade**: S
- **Issue**: #17
- **Plan Decision**: option-a (graded_by: in-session)

## User Story

As a developer using a native agent, I want to wait for incoming work in the current conversation so that I can retain its context and tool permissions. As an agy operator, I want to opt in and see when the session is waiting.

## Affected Modules

| Module | Impact | Description |
|--------|--------|-------------|
| cli-daemon | High | Run a one-shot command and retry daemon outages. |
| sessions | High | Match the host lifetime, claim eligible reminders and expose recent polls. |
| runtime | High | Guide agy to wait and allow one Stop continuation. |
| networking | Low | Preserve the existing inbound delegation path. |
| distribution | Low | Document rearming and tool approvals in the bundled Skill. |
| tests | High | Cover mixed mail, restart, adapter changes and native hooks. |

## Requirements

| REQ ID | Status | Description |
|--------|--------|-------------|
| REQ-HOOKS-AND-NOTIFICATIONS-016 | ADDED | Wait for actionable mail without reading it. |
| REQ-HOOKS-AND-NOTIFICATIONS-017 | ADDED | Opt into background waiting in agy. |
| REQ-SESSION-DISCOVERY-017 | ADDED | Show a recent waiter separately from Monitor. |
| REQ-HOOKS-AND-NOTIFICATIONS-004 | MODIFIED | Request a missing waiter on start and prompt. |
| REQ-HOOKS-AND-NOTIFICATIONS-006 | MODIFIED | Allow one continuation after a normal idle Stop. |

## Completion

- **Tasks**: 12/12 code tasks (100%), 1/1 manual and 2/2 verification tasks.
- **Acceptance Criteria**: 10/10 scenarios across five requirements.

## Review & Verify

- **Review**: Two full rounds. Two critical findings and no majors. Regression tests confirmed both fixes. A saved command binding cannot claim a reminder after switching to wait, and the wait adapter rejects extra fields.
- **Verify**: Grade S. Tasks, requirements, Constitution, Knowledge and tests passed. Design was not applicable. All 205 Rust tests passed on macOS arm64. Native agy 1.6.4 with `--no-server` resumed the original conversations and retained tool approvals.
- **Quality Log**: Plan warnings covered transport loss, timestamp freshness and configuration tests. Poll expiry uses monotonic time. A lost response after a committed claim can suppress the notice while leaving the mail unread. The first review warned about the two defects above. The second verified both fixes.
