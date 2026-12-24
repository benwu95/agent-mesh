# Questions
> A question lets the assignee of a working local assignment ask one respondent and accept exactly one answer while the assignment stays working.

<!-- prospec:module-readme-format 2026-09-01 -->
<!-- prospec:auto-start -->
## Key Files
| File | Purpose |
|------|---------|
| `src/question.rs` | The lifecycle of a question, its reads and its unit tests with a two-checkout fixture. |
| `src/schema.sql` | `questions`, one row per question, and one index each on its task, asker and respondent. |
| `src/store.rs` | Dispatches the `question-*` operations. `INBOX` adds `task_id` and `question_state`, and `finish` closes the open questions of a task. |
| `src/timeline.rs` | `question_event` and `link` append the events of a question inside a shared task. `EVENTS_PAGE` reports `question_state`. |

## Public API
- `question::ask(c, me, own, request)` stores a question, its mail and its event, and returns the original on a retry.
- `question::answer(c, me, id, text)` accepts the first answer of the respondent and sends the asker one `reply`.
- `question::withdraw(c, me, id)` closes an open question of its asker.
- `question::close(c, task)` closes the open questions of a task that ends, without an event.
- `question::open_for(c, task)` lists the open questions `status` shows.
- `question::passive(c, op, request)` serves `question-show` and `question-list`.

## Dependencies
**Depends on:** `message`, `mailbox`, `receipt` and `check_text` of the [Sessions](./README.md) store, and the events, membership and page tokens of [Shared Tasks](./shared-tasks.md).

**Used by:** `Store::execute`, the reply arm and `finish` in `src/store.rs`.

## Modification Guide
1. To add a way a question ends, change `state` in one guarded `UPDATE` that requires `state='open'` and a working local task, as `answer` does. Report the reason from the row when no row changed.
2. To change who may answer, edit the respondent checks in `ask`. They apply to the default requester too.
3. To add a field, extend the `QUESTION` projection. `show`, `list`, `status` and every write return it.
4. To record another event of a question, call `timeline::question_event` only when the task has an assignment event. Pass no task ID, so the work list never counts it.

## Pitfalls
- The question ID is the ID of its mail and of its `question` event. `ask` refuses an ID that a message or an event of the asker already uses.
- A question to `@supervisor` stores no mail, so nothing wakes and `replies` does not know its ID. The asker reads the answer in its inbox.
- A retry is answered before the state checks. An identical answer returns the question with `duplicate`, also after the assignment ended.
- `passive` runs before the caller prelude, as `timeline::passive` does. Keep it to `SELECT` and let it check the reader itself.
- `timeline::guard` lists `question-answer`, `question-show` and `question-list`. The supervisor never asks or withdraws.
- `wake_candidates` lists `question`. The answer is a `reply` and starts no active wake. The `notice` operation counts it as any unread mail, so passive reminders announce it. A read question causes no further wake.
- `INBOX` and `EVENTS_PAGE` join `questions` by primary key. Tests in `src/store.rs` and `src/timeline.rs` pin both query plans.
- `question::page` walks one index per filter, newest first. A new list filter needs its own index and a line in the plan test.
- `status` lists the 100 newest open questions. Nothing limits how many one assignment holds.
<!-- prospec:auto-end -->
<!-- prospec:user-start -->
<!-- prospec:user-end -->
