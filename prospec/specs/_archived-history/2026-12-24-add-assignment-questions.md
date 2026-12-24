# add-assignment-questions — Archive Summary

- **Archived**: 2026-12-24
- **Original Created**: 2026-12-24T06:06:13.562Z
- **Quality Grade**: A
- **Issue**: https://github.com/benwu95/agent-mesh/issues/12
- **Plan Decision**: hybrid (graded_by: in-session)

## User Story

As an agent working on an assignment,
I want to ask the requester or another named participant a question bound to that assignment,
So that I get the fact I need without ending the assignment or losing track of the answer.

Four further stories cover one authorized answer per question, withdrawal and closing with the assignment, the record on the timeline of a shared task across a restart, and the supervisor as respondent.

## Affected Modules

| Module | Impact | Description |
|--------|--------|-------------|
| sessions | High | New `src/question.rs` and `questions` table; `src/store.rs` routes the question requests, lets `reply` answer a question, closes questions when a task ends and adds `question` to the kinds that authorize an active wake; `src/timeline.rs` records question events |
| cli-daemon | Medium | `question ask`, `answer`, `withdraw`, `show` and `list`; `--supervisor` admitted for answer, show and list; guides and CLI reference with their zh-TW mirrors |
| distribution | Low | The `agent-communication` Skill gains the section on asking during an assignment |
| tests | Medium | Unit tests in `src/question.rs`, process tests in `tests/local.rs` |

## Requirements

| REQ ID | Status | Description |
|--------|--------|-------------|
| REQ-TASK-DELEGATION-024 | ADDED | Ask a question from a working assignment |
| REQ-TASK-DELEGATION-025 | ADDED | Accept one answer to a question |
| REQ-TASK-DELEGATION-026 | ADDED | Withdraw a question or close it with its assignment |
| REQ-TASK-DELEGATION-027 | ADDED | Record the questions of a shared task |
| REQ-TASK-DELEGATION-028 | ADDED | Answer a question as the supervisor |
| REQ-TASK-DELEGATION-029 | ADDED | Read questions without side effects |
| REQ-TASK-DELEGATION-017 | MODIFIED | Read a shared task without side effects |
| REQ-TASK-DELEGATION-019 | MODIFIED | The supervisor takes part in every shared task |
| REQ-HOOKS-AND-NOTIFICATIONS-014 | MODIFIED | Wake claims |

## Completion

- **Tasks**: 23/23 (100%), 2/2 [M]/[V] (not counted)
- **Acceptance Criteria**: 23/24 frozen scenarios met as written. US-2.1 holds except for its last sentence, "No wake or model turn results from the answer": a passive reminder such as the Claude Monitor announces the answer. The developer decided on 2026-12-24 that an answer starts no active wake and no managed turn; the scenario could not be amended because the change was already verified.

## Review & Verify

- **Review**: 2 rounds, 0 critical / 0 major. Round 1 filed four minors; three were fixed (a named respondent was sent to `status TASK_ID`, the Skill said only a joined session asks, four guards of `question::ask` survived single mutations) and round 2 confirmed them. Open minors: `question list` scans by row ID (`src/question.rs`), and two sentences name with an unrestricted "only" which messages start a turn (`prospec/ai-knowledge/modules/runtime/README.md`, `docs/plans/p2p-agent-collaboration.md`).
- **Verify**: Grade A, verified twice. Final run: task-completion PASS, knowledge PASS, tests PASS (`cargo test`, exit 0), delta-spec-compliance WARN (9/9 requirements pass, one scenario finding on US-2.1), constitution PASS (12/12), design not-applicable. The late amendment of the scenarios (revision 2) caps the grade at A.
- **Quality Log**: story WARN (INVEST advice); plan WARN three times (advice on pinned strings, query plans and document statements; after the wake statements were narrowed, one mandatory correction of three plan sentences, confirmed fixed); tasks WARN twice (advice); implement WARN (four notes, among them that `replies QUESTION_ID` does not know a question asked of the supervisor); no FAIL.

## Knowledge Update

Module documentation to check:
- `prospec/ai-knowledge/modules/sessions/README.md` and `prospec/ai-knowledge/modules/sessions/questions.md`
- `prospec/ai-knowledge/modules/cli-daemon/README.md`
- `prospec/ai-knowledge/modules/tests/README.md`
