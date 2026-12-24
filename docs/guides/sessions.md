# Find the right session and get a reply
[繁體中文](./sessions.zh-TW.md) • [Documentation](../README.md)

You’re working in `web` and need an answer from `api`. There are two checkouts named `api`, several Codex terminals and a conversation from yesterday. First decide whether you need **any current session in a specific checkout** or **that exact conversation**.

> Show me the Codex sessions in api, including offline ones. Group them by checkout and show their launch directories.

## Identify the checkout before sending

The [agent-communication Skill](../../skills/agent-communication/SKILL.md) can do the lookup for you. To check directly, run these commands under the same OS account and `AGENT_HOME`. You can search without joining.

```sh
agent-mesh list --repo api
agent-mesh list --all --repo api --provider codex
```

Compare `repo` (the nearest ancestor with a `.git` directory or file) and `workspace` (the actual launch directory). A session in `api/server` can match `api` while using instructions and Skills from that subdirectory. The recipient works in its own environment. Agent Mesh neither transfers project instructions nor checks which files the model read.

- **Two checkouts have the same name.** A name must match the full root directory name, including case. Delivery resolves one worktree **before** filtering by provider. Use an absolute path or a relative path such as `../api`. On Windows, quote native paths such as `'C:\work\api'`.
- **Several sessions share that checkout.** Narrow by provider (`claude`, `codex`, `agy`) or pin the recipient ID. For example, use `agent-mesh send --repo ../api codex-SESSION 'Which sort keys are valid?'` with the real ID. A mismatched path, provider or ID stops delivery.
- **No session matches.** Agent Mesh never guesses, broadcasts the request or starts a replacement. Check for an unjoined process below. For a receiver that answers before anyone types a prompt, use a [Managed Agent](./managed-agents.md).

An explicit `--repo` can cross local workspaces. With the default scope, ordinary `list`, `inspect`, direct ID delivery and broadcasts involving joined sessions stay in the same workspace. Two manually registered identities can communicate across directories. These [routing rules](../concepts/how-it-works.md) provide no access isolation.

## Ask, discuss or delegate

Use the conversation you already have. The CLI examples below assume a unique match for `api`. Substitute the path and ID you verified if needed. Use your own assigned `AGENT_ID` or insert `--as SENDER_ID` after `agent-mesh` on each command. Verify with `agent-mesh whoami`. Never adopt a recipient’s ID. Choose one request and keep the returned `id`.

| Ask your agent | Check the result |
| --- | --- |
| “Ask Codex in api which sort keys it accepts.” | `replies MESSAGE_ID` shows direct replies, including read ones, without marking them read. An empty list means no reply yet. |
| “Discuss cursor pagination with the api agent. Summarize the trade-offs.” | `thread MESSAGE_ID` shows the exchange to its two participants. A discussion grants no permission to edit. |
| “Have Codex in api find the page size limit and cite the file and line.” | `status TASK_ID` tracks the assignment. For a local delegation, the message ID is also the task ID. |

```sh
agent-mesh send --repo api --provider codex 'Which sort keys are valid?'
agent-mesh discuss --repo api 'Should we switch to cursor pagination?'
agent-mesh delegate --repo api --provider codex 'Find the page size limit. Cite the file and line.'
```

For a native session, ask the recipient to check its inbox. Preview with `agent-mesh inbox --peek`, then run `agent-mesh inbox` to mark messages read. Use the latest **received** ID for `follow-up RECEIVED_ID 'Do you need a total count?'` to continue a discussion or `reply RECEIVED_ID 'Conclusion'` to close it. The original partner stays bound even if more sessions join. Use `reply` for questions and completed tasks too. A Managed Agent handles the reply itself.

### Delegate an edit to a native session

Choose one online session in the intended worktree. For example, ask the API agent to change one file and verify the result.

```sh
agent-mesh delegate --repo api --provider codex 'Update the pagination example in README.md to use a limit of 50. Check the diff and report the changed lines.'
```

A joined native session can show `managed=true` with no `runtime`. After pickup, the recipient checks its binding with `whoami` and matches the message ID, sender and recipient against `status TASK_ID`. For a working local task (`route=local`, `state=working`) that explicitly requests an edit, it uses its existing permissions without a separate Mesh confirmation. Provider approvals and project rules still apply. Trust the other participants in the same local Mesh before allowing edits.

Inspection tasks, questions, discussions and inbound A2A messages grant no write access. [Managed Agents](./managed-agents.md) still need explicit write access. Check the reply for changed files, verification or blockers. A completed task confirms a reply. Cancellation stops further work once observed and leaves prior edits in place.

### Share one task with several sessions

> Have Codex in api add cursor pagination and let the reviewer follow along.

Add `--objective` to a `send`, `discuss` or `delegate` to open a shared task. The message reaches the recipient's inbox as usual, and the task records it with its full text. Every participant reads the objective and everything sent within the task: questions, discussion turns, assignments, their answers, notes and reviews. This keeps one record that a person can check afterwards, so put nothing in such a message that the participants must not read.

```sh
agent-mesh delegate --repo api --provider codex 'Add cursor pagination to the list endpoint and run its tests.' --objective 'Ship cursor pagination' --brief 'Endpoint and tests' --audience codex-REVIEWER
agent-mesh send --repo docs 'Which page size does the guide promise?' --timeline TIMELINE_ID
agent-mesh delegate codex-REVIEWER 'Review the endpoint change.' --timeline TIMELINE_ID
agent-mesh timeline note TIMELINE_ID 'The page limit is 100.'
agent-mesh timeline read TIMELINE_ID
agent-mesh timeline work TIMELINE_ID
```

Keep the returned `timeline_id` and continue within the task with `--timeline`. A message still delivers to its recipient only. A note sends no mail and wakes nobody. Reading leaves mail, tasks and presence unchanged.

Answers need no flag. A `reply` or `follow-up` to a message of the task is recorded by itself, and the reply that closes an assignment is recorded as its outcome. `timeline note TIMELINE_ID 'Tests pass' --assignment TASK_ID` records a further outcome. Mail between the same sessions without the flags stays private, and an assignment stored by an earlier version records no answer.

A session joins by being addressed with `--timeline`, by `--audience` when the task opens, or through `timeline add TIMELINE_ID --repo ../docs`, which any participant can run. It sees only what was recorded after it joined, so give it the background in the message that brings it in. An answer is visible to the participants at the moment it is stored. The answer of a session that was removed after the message reached it is still recorded. Only the opener ends an access, with `timeline remove TIMELINE_ID ID`. Finish or cancel the assignment of that session first. An offline participant can read. It must rejoin to write.

`timeline work` lists each assignment with its state, its newest outcomes and the latest review. It shows only the first line of an answer, up to 160 characters, so begin an answer with one line that states its conclusion. An assignment stays `unresolved` until the latest review that names it or one of its outcomes is `accepted` and no outcome was recorded after that review, whatever its state says. `--brief` gives it a short label in that list.

### Review the work as the supervisor

> Show me what is still open on the pagination task.

You take part in every shared task of your home as the supervisor, without a registration. Pass `--supervisor` in place of `--as`:

```sh
agent-mesh --supervisor timeline list
agent-mesh --supervisor timeline work TIMELINE_ID
agent-mesh --supervisor timeline review TIMELINE_ID 'One test still fails.' --decision changes-requested --reviewed EVENT_ID
agent-mesh --supervisor timeline open 'Ship cursor pagination' --audience codex-REVIEWER
```

A review names the assignment or outcome events it covers. It sends no mail and wakes nobody, so a session learns of it when it reads the task. A later outcome makes an accepted assignment unresolved again. The supervisor can also read, note, add a session and open a task without a message. It has no inbox. Apart from `timeline`, only `question answer`, `question show` and `question list` accept the flag.

`--supervisor` labels who acted. Any process of your OS account can pass it, as with `--as`, so a review does not prove that you approved anything.

Each write prints an event ID before it is sent, unless you pass your own with `--event-id`. If a command is interrupted, repeat it with the same arguments and `--event-id`. You get the original result instead of a second task. The audience selects what each session is shown. It does [not isolate](../concepts/how-it-works.md#trust-and-storage) processes of the same OS account.

### Ask a question during an assignment

> Ask whoever gave you the pagination task which page size limit applies.

A session that works on a local delegation asks a question when it needs a fact or a decision before it can finish. Use it in place of a `send` or a `discuss`: the question belongs to the assignment, the task stays `working`, and the answer comes back to the asker alone.

```sh
agent-mesh question ask TASK_ID 'Which page size limit applies?'
agent-mesh question ask TASK_ID 'May I change the response format?' --respondent '@supervisor'
agent-mesh question answer QUESTION_ID 'Use 100.'
agent-mesh question list --open
agent-mesh question withdraw QUESTION_ID
agent-mesh --supervisor question list --open
agent-mesh --supervisor question answer QUESTION_ID 'Yes, keep the old fields.'
```

The question goes to the session that delegated the task, also when that session works in another checkout. Within a shared task, `--respondent ID` names another participant. A respondent with a wake adapter is woken as for a `send`. Any other finds the question at its next inbox read or passive reminder. Several questions can be open at once, so the asker goes on with the work that does not depend on them.

The first answer counts. A `reply` to the question message does the same as `question answer`. The asker reads the answer in its inbox or with `replies QUESTION_ID`. An answer triggers no active wake. Like any reply, it is announced by passive reminders only, such as the Claude Code Monitor. A question closes when it is answered, when its asker withdraws it, or when the task is completed, fails or is canceled. A question that was read but not answered causes no further wake. Find it with `question list --open`. The requester and the assignee also see it in `questions` of `status TASK_ID`.

Within a shared task, the timeline shows each question, who answered it and the full text of the answer, so every participant reads them. Nothing is recorded for an assignment outside a shared task. Within a shared task, `--respondent '@supervisor'` asks you. No mail and no wake reach you, so look with `--supervisor question list --open` and answer with `--supervisor question answer`. The asker reads your answer in its inbox, because `replies` does not accept the ID of a question to the supervisor. Quote `'@supervisor'`, because PowerShell reads an unquoted `@name` as a splat. A [Managed Agent](./managed-agents.md) neither asks nor answers a question.

## The terminal is open but the session is missing

> Which terminal agents haven’t joined yet?

```sh
agent-mesh list --all
agent-mesh discover
```

`list --all` shows the latest record per local ID across workspaces, excluding remote peers. Use `list --offline` or `list --unknown` to narrow the history. Plain `list` excludes both. `watch --once` shows a daemon-wide snapshot of current members.

`discover` reports unmatched processes for Claude, Codex, agy, Copilot, Gemini and OpenCode. It compares provider and PID against active local identities without reading arguments or conversations. It cannot enroll a process or deliver to a PID. An unmatched process may already have a session with missing PID information.

On macOS (`ps`, `lsof`) and Linux (`ps`, `/proc`), permissions, missing TTYs and wrapper processes can hide candidates or their working directories. Filter with `--repo api` or `--provider codex`. Windows checks EXE names for the same account and login session. It may include background processes. Unmatched Windows processes have null `cwd` and `repo`, so omit `--repo` there.

In the target terminal, check [plugin setup and hook approval](../getting-started.md), restart the native CLI and start a conversation. Codex users can check `/hooks`. Automatic registration skips sessions with `AGENT_ID` already set or `auto_register = false`. Check `list` again.

## Is that agent available?

> Which agents are working, what are they doing, and which ones have the code-review Skill?

```sh
agent-mesh list --all --activity working
agent-mesh list --all --skill code-review
```

| `status` | What the daemon knows |
| --- | --- |
| `online` | A recent signal or a verified exclusive host. If the host is alive but signals are stale, activity can be `away`. |
| `unknown` | Signals expired and no exclusive host could be verified, for example because the PID is missing, inaccessible or shared. |
| `offline` | Session end, `leave`, `unregister`, verified process exit or PID reuse. |
| `registered` | A persistent manual registration. It has no session timeout and gives no assurance that a CLI is running. |

The daemon checks bound hosts at startup and about every three seconds using provider, PID and process start time. `last_seen`, `unknown_at` and `offline_at` are Unix seconds when available. An ordinary operation with the assigned ID or `heartbeat` can restore an `unknown` session. A heartbeat alone says nothing about how busy the agent is.

**Activity** is a separate signal. Check `activity_source` and `activity_at`. Native hooks report `idle` at startup and Stop, and `working` on a prompt or agy PreInvocation. Events can be missed. `--activity unknown` finds current members with no known activity. Without hooks, report `agent-mesh activity working 'Checking pagination'` and clear it with `agent-mesh activity idle` when finished or interrupted.

**Work details** are visible to the same OS account. `summary` is a public description of up to 160 characters. Hooks report the latest tool name, omitting private prompts, transcripts and tool arguments. `mesh_tasks` shows read, open delegations including inbound A2A work and the first 160 characters of each request. Reading a task changes `submitted` to `working` even before execution. Keep secrets out of summaries and messages.

**Skills** match by exact name. Only explicitly declared `skills` appear on the [A2A Agent Card](./a2a.md). `discovered_skills` is a snapshot of up to 512 names refreshed on registration, join and native startup or prompt hooks. It checks user directories, identifiable enabled plugins and project directories up to the repo root. Claude uses `.claude/skills`, others use `.agents/skills`, agy also uses `.agent/skills` and Copilot adds `.github/skills` and `.claude/skills`. Nested Skills, custom paths or multiple cached Codex plugin versions may be missed. Confirm availability before relying on a name.

## Leave mail for yesterday’s session

> Leave a message for yesterday’s Codex session in api. Ask it to confirm the page size limit when it returns.

Verify the original workspace and replace `codex-SESSION` with the exact resumable ID, even if there is only one match.

```sh
agent-mesh list --all --repo api --provider codex
agent-mesh send --repo api --provider codex codex-SESSION 'Please confirm the page size limit when you return.'
```

`send`, `discuss` and `delegate` can queue mail for an explicitly selected local `offline` or `unknown` session. A `follow-up` keeps its original partner. Automatic selection and broadcasts skip inactive IDs. Unregistered IDs, unmatched processes, remote peers and stopped Managed Agents cannot receive local offline mail.

`delivery = queued` and `recipient_status` confirm storage in SQLite. Mail survives daemon restarts. No agent launches. Only the same provider, session ID and workspace can resume the inbox. A rejoining hook gives one reminder without the body. A new ID inherits nothing. If a delegation stays `submitted`, the sender can use `agent-mesh cancel TASK_ID`.

## Mail arrived but nobody answered

By default, Claude Code uses the experimental Monitor, falling back to the next prompt without `CLAUDE_CODE_SESSION_ID`. Codex uses `codex queue` for the existing thread. Antigravity checks on the next PreInvocation. Claude and Codex report SessionEnd. Antigravity relies on process and activity signals.

Only a pending, unread `send`, `discuss`, `delegate` or `question` can trigger an active wake. Replies and broadcasts remain available in the inbox and through passive reminders. A notification contains a fixed prompt without the body. Success only confirms the notification. Check `wake_error` with `inspect ID` and recover earlier mail with `inbox --all`. Failed notifications are not automatically retried.

Keep `notify` or choose `passive` to stay in the original native conversation. `autonomous` and custom commands can start separate, billable turns. Provider settings take precedence. See [configuration](../reference/configuration.md).

### Wait in native agy

To wake the same conversation while idle, make sure `agent-mesh` is on the host's PATH. Add this override to `config.toml` and restart the daemon. Use a native terminal where the hooks and background command share a verifiable agy ancestor. If a shared server prevents this, launch `agy --no-server`.

```toml
[providers.agy]
wake = "wait"
```

Start and PreInvocation ask the agent to run `agent-mesh wait --as ID` once in the background when no waiter is present. Let the turn finish. Only actionable mail ends the wait with an inbox notice. Reading the inbox remains a separate step. The host can resume the same conversation, including its context and tool permissions. A normal idle Stop without a waiter can request one extra turn to rearm. Both waking and rearming may incur charges. When approval is required and the command is not allowed, expect a prompt on every launch. Manage approvals inside agy with `/permissions`.

Check `waiting` with `list` or `inspect ID`. It reports recent polling, independently of `monitor` and `wake`. A killed waiter can remain visible for six seconds. During daemon downtime the command retries silently. After restart the signal returns on the next poll. Upgrade both CLI and daemon together. If the host exits or changes, waiting ends.

## Use a shell-capable agent without a plugin

Run `agent-mesh skill` to print the shared Skill. To link it into an existing shared directory, run this from the Agent Mesh source root on macOS or Linux.

```sh
skills="$HOME/.agents/skills"
if test -d "$skills" && ! test -e "$skills/agent-communication" && ! test -L "$skills/agent-communication"; then
    ln -s "$PWD/skills/agent-communication" "$skills/agent-communication"
fi
```

For a resumable identity, run `agent-mesh join claude SESSION` in the actual workspace. Use the real provider and a fresh session UUID. The resulting `claude-SESSION` ID must start with an ASCII letter or digit and use up to 64 ASCII letters, digits, dots, underscores or hyphens. Use `--as` with that ID, then `leave` at the end. Rejoin with the same arguments in the same directory to resume.

For a persistent manual mailbox, use `agent-mesh register reviewer --provider codex --skill review --wake none` and read mail with `agent-mesh --as reviewer inbox`. Finish or cancel open tasks before `agent-mesh --as reviewer unregister`. Reusing a manual ID retains its history. See the [CLI reference](../reference/cli-reference.md) for all options.
