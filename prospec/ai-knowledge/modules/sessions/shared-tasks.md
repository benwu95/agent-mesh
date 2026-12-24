# Shared Tasks
> A shared task records the messages of one piece of work, their answers, notes and review decisions for its participants.

<!-- prospec:module-readme-format 2026-09-01 -->
<!-- prospec:auto-start -->
## Key Files
| File | Purpose |
|------|---------|
| `src/timeline.rs` | Events, membership intervals, retries, the supervisor guard, reviews and the paged reads. |
| `src/store.rs` | The delivery arm records a message of a task, and the reply arm and `finish` record its answers. |
| `src/schema.sql` | `timelines`, `timeline_members`, `timeline_events` and `timeline_messages`, which links mail to its event. |

## Public API
- `Recorded::record(c, me, to, kind, text, message)` opens or joins a task and appends the event of a stored message.
- `timeline::answer(c, parent, message, me, to, kind, text)` records an answer when the answered message has a link row.
- `timeline::guard(request)` rejects the supervisor outside its listed operations and as a session ID.
- `timeline::passive(c, op, request)` serves `timeline-read`, `timeline-list` and `timeline-work`.
- `timeline::open`, `note`, `review` and `change_audience` are the shared writes.

## Dependencies
**Depends on:** the mailbox and task rows of the [Sessions](./README.md) store.

**Used by:** `Store::execute` and `handle` in `src/main.rs`.

## Modification Guide
1. To add a shared write, follow `note`. Check the caller's right, then `replay`, then resolve and append. Append new submitted fields to the fingerprint in `Request::parse` only when present, so stored fingerprints still match. Never hash fields added by `dispatch`.
2. To record another kind of mail, call `Recorded::record` after `message` in the delivery arm and return the original on a replay.
3. To let the supervisor run an operation, list it in `guard` and make sure the arm reads no caller profile.
4. To page another list, seal its token with `seal` over a scope that begins with the command name, and take a snapshot when later writes could move an entry.

## Pitfalls
- `passive` returns before the caller prelude in `Store::execute`, so reads renew no presence and must check identity and membership themselves. Keep them to `SELECT`.
- Notes and reviews never enter `messages`, where unread requests can wake a session. Members keep revision intervals and events stay immutable.
- The supervisor has no `agents` row. `guard` runs first in `Store::execute` and in `handle`, before `stop` is answered.
- `answer` checks no membership on purpose. An answer is recorded for the audience at the time it is stored, also when its author was removed.
- `WORK` takes marks and counts from the snapshot of the first page and the state from `tasks` as it is now. A review counts through the task of the event it names, also when the reader cannot see that event. Keep its `CROSS JOIN` and the step test beside it: with the planner's join order a page costs the square of the assignments.
- The work list shows only the first line of an answer. The managed prompt in `src/runtime.rs` asks for the conclusion there, and the fixture in `tests/workspace_write.rs` pins that sentence.
- A test that follows page tokens bounds its loop, or a broken bound hangs it.
- `src/question.rs` appends the events of a question without a task ID. See [Questions](./questions.md).
- `timeline_members` and `timeline_messages` have no row ID. `timelines` has one, is never deleted from and orders `timeline list`.
<!-- prospec:auto-end -->
<!-- prospec:user-start -->
<!-- prospec:user-end -->
