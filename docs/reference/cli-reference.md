# Agent Mesh CLI Reference
[繁體中文](./cli-reference.zh-TW.md) • [Documentation](../README.md) • [Configuration](./configuration.md)

```text
agent-mesh [GLOBAL OPTIONS] COMMAND [ARGS]
```

Use `agent-mesh --help` to list commands, `agent-mesh COMMAND --help` for arguments and `agent-mesh --version` for the CLI version. Brackets indicate optional arguments. Use full IDs from JSON output.

## Global options

| Option | Effect |
| --- | --- |
| `--home DIR` | Override `AGENT_HOME`. Each private directory has its own daemon, configuration and database. The default is `~/.agent-mesh`. |
| `--as ID` | Override `AGENT_ID` to act as a local session. Use the identity assigned to your session. This selects a sender within the same OS account. |
| `--supervisor` | Act on shared tasks and answer questions as the supervisor, the person who directs the sessions. Works only with `timeline` commands and with `question answer`, `question show` and `question list`. Takes precedence over `AGENT_ID` and fails together with `--as`. See [Shared tasks](#shared-tasks) and [Questions](#questions). |
| `--no-start` | Fail if a request needs a daemon and none is running. Useful with `list` to check a running service. |
| `--json` | Print the result as JSON. `watch` and `start` emit one JSON value per snapshot or event. `skill` and `shell init` return JSON strings. |

Command failures write diagnostics to stderr and return a nonzero exit code. Ordinary CLI requests wait up to 60 seconds for the daemon. If delivery is uncertain, check `history` or `tasks` before retrying.

## Setup and plugins

| Command | Effect |
| --- | --- |
| `setup [--scope S] [--notifications M] [--startup S] [--yes]` | In a terminal, choose plugins and settings, then confirm. Without a terminal, omit `--yes` to preview. `--yes` applies the settings without prompting or selecting plugins. |
| `install PROVIDER... [--source DIR] [--yes]` | Preview native plugin installation. `--yes` checks existing marketplace registrations and installs or updates the selected plugins. |
| `uninstall PROVIDER... [--yes]` | Preview removal. `--yes` removes plugins and keeps the shared CLI, configuration and inbox. |
| `config` | Validate `config.toml` and show the path, effective settings and configured provider names. |
| `doctor` | Also check CLI version, available provider executables, home privacy, daemon connectivity and whether the configured listener needs a token. Leaves a stopped daemon stopped. |
| `skill` | Print the bundled [agent-communication Skill](../../skills/agent-communication/SKILL.md) without contacting a daemon. |

For `install` and `uninstall`, name one or more of `claude`, `codex` and `agy` on `PATH`, or replace the names with `--all` to select every detected CLI. `available_cli` and `providers` do not verify plugin installation. The default source is GitHub on macOS and Linux and the bundled `marketplace` directory on Windows. For `--source` use a clean packaged directory. See [Upgrading](../guides/upgrading.md).

```sh
agent-mesh install --all
agent-mesh setup --scope workspace --notifications notify --startup on-demand --yes
agent-mesh --json doctor
```

## Daemon and peers

| Command | Effect |
| --- | --- |
| `daemon [--listen IP:PORT] [--public-url ORIGIN]` | Run in the foreground. `--listen` enables loopback HTTP and overrides TOML. Set `AGENT_TOKEN` first. `--public-url` requires `--listen` and advertises the HTTPS origin of a reverse proxy. |
| `stop` | Stop the daemon for this home. Wait for outstanding work to finish first. |
| `peer add ID URL [--token-env NAME]` | Register a local alias for an [A2A peer](../guides/a2a.md) using its Agent Card URL. Supply the name of a daemon environment variable such as `AGENT_PEER_RIGHT_TOKEN`. |
| `peer remove ID` | Remove a peer after all pending outbound tasks to it have closed. |

## Sessions

| Command | Effect |
| --- | --- |
| `register ID [--provider NAME]` | Register a persistent identity in the current directory. The provider defaults to `manual`. Status `registered` gives no evidence of liveness. |
| `join PROVIDER SESSION` | Create or resume `PROVIDER-SESSION`. Reuse requires the same provider, session and working directory. |
| `whoami` | Show the calling session's profile. |
| `heartbeat` | Refresh presence. An `unknown` session can return online. An `offline` native session must rejoin. |
| `activity STATE [SUMMARY]` | Report `working`, `idle` or `unknown`. Only `working` accepts a public summary of 1–160 printable characters. |
| `leave` | Mark a joined session offline and keep its inbox. |
| `unregister` | Remove the caller from routing. Finish incoming tasks or ask the sender to cancel them first. Reusing a manual ID retains its history. |
| `wait --as ID` | Block once in the matching native host until pending unread `send`, `delegate`, `discuss` or `question` mail arrives. Print inbox instructions (`--json` returns a `notice` string in an object), leaving mail unread. Retry daemon outages silently. Host exit or mismatch ends the wait. |
| `monitor` | Watch for inbox notices in the Claude Code session bound by `CLAUDE_CODE_SESSION_ID`. |
| `start PROVIDER [--acp] [--headless]` | Launch a new [managed agent](../guides/managed-agents.md) in the foreground. Use `agy`, `claude`, `codex` or `copilot`, or opt into a trusted custom `NAME acp` executable with `start NAME --acp`. `--headless` ignores stdin. |
| `shell init SHELL [--provider NAME]` | Print functions for `bash`, `zsh` or `powershell` without editing startup files. Wrap one or all four built-ins. Only calls without arguments invoke `start`. |

To enable agy guidance, put the CLI on PATH and set [the wait adapter](./configuration.md#wake-adapters). Each launch prompts when approval is required and the command is not allowed. Manage permissions in agy with `/permissions`. Waking and one additional Stop turn to rearm can incur charges. Check `waiting` with `list` or `inspect`.

Session IDs and peer aliases must start with an ASCII letter or digit. Use up to 64 ASCII letters, digits, dots, underscores or hyphens, including the provider prefix for `join`. `remote` is reserved as a provider name.

Both `register` and `join` accept repeated `--skill NAME` declarations, `--wake NAME` and `--target VALUE`. Only declared Skills appear alongside the built-in chat skill on an Agent Card. See [wake adapters](./configuration.md#wake-adapters) for target requirements.

## Discovery

| Command | Effect |
| --- | --- |
| `list` | Show active sessions and peers visible to the caller. Without an identity, list all active registrations. See [Sessions](../guides/sessions.md) for presence and activity. |
| `inspect ID [--repo REPO [--provider NAME]]` | Show one active profile or a peer's Agent Card. A repo selector restricts lookup to local sessions. |
| `discover [--repo REPO] [--provider NAME]` | List unmatched local provider processes. These are candidates only. Windows cannot report their working directory, so `--repo` excludes them there. |
| `watch [--once]` | Show activity across the home every second until Ctrl-C. `--once` prints one snapshot. JSON includes up to 25 recent messages and 10 tasks. The dashboard shows up to six of each. |

`list` accepts `--repo REPO`, `--provider NAME` and `--skill NAME`. Skill matching uses exact declared or discovered names. Pick at most one of `--all`, `--offline` or `--unknown` to query local records across workspaces, excluding peers. `--all` includes inactive identities.

`list --activity STATE` accepts `working`, `idle`, `away` or `unknown`. It filters active local sessions, even with `--all`. It cannot be combined with `--offline` or `--unknown`, which filter presence.

## Messages and discussions

Set `--as ID` or `AGENT_ID` for messaging and task commands. Text must contain a non-whitespace character and fit in 65,536 UTF-8 bytes. The entire serialized local request, including the final newline, must fit in 128 KiB.

| Command | Effect |
| --- | --- |
| `send TO TEXT` | Send a direct message. Keep the returned `id` to query replies. A remote destination creates a task. |
| `discuss TO TEXT` | Start a private discussion with one local session. |
| `follow-up RECEIVED_ID TEXT` | Continue an unanswered discussion message with its original sender. |
| `reply RECEIVED_ID TEXT` | Answer a received message or question, conclude a discussion or complete a delegation using the ID from your inbox. |
| `replies MESSAGE_ID` | List direct responses to a message you sent, oldest first. Preserves read flags. JSON returns `[]` if none exist. An unknown or another sender's ID gives `unknown sent message`. |
| `thread MESSAGE_ID` | Either participant can read the discussion in order from any message ID in it. |
| `broadcast TEXT` | Notify other visible active local sessions. Broadcasts and replies do not trigger active wake. |
| `inbox [--peek] [--all]` | Read unread messages oldest first and mark them read. `--peek` preserves unread flags and task states. `--all` includes previously read messages. |
| `history` | Show the last 100 sent and received messages, newest first. |

### Worktree routing

`send`, `discuss` and `delegate` also accept `--repo REPO [--provider NAME] [TO] TEXT`. Supply the exact, case-sensitive worktree directory name or a path inside it. Delivery resolves one checkout before filtering by provider. If several checkouts share a name, use a path. Without `TO`, exactly one active local match other than yourself is required. No fallback agent starts.

```sh
agent-mesh list --repo api --provider codex
agent-mesh --as writer --json send --repo api --provider codex 'What is the page size limit?'
agent-mesh --as writer --json replies MESSAGE_ID
```

For an `offline` or `unknown` resumable local session, pass its exact ID, optionally with `--repo`. `delivery = queued` and `recipient_status` confirm storage only. Unregistered IDs and stopped `start` runtimes cannot receive offline mail.

## Tasks

| Command | Effect |
| --- | --- |
| `delegate TO TEXT` | Assign work and return a task. Its local `id` is the original message ID. |
| `tasks` | List your 100 most recent incoming and outgoing tasks, newest first. |
| `status TASK_ID` | Either participant can inspect state and result. While a local task is `working`, `questions` lists its open [questions](#questions). |
| `cancel TASK_ID` | Only the sender can cancel an open task. For remote work, request cancellation from the peer after it assigns an ID. |

A local delegation begins as `submitted`. Reading the inbox without `--peek` moves submitted tasks to `working`. A reply completes the task as `completed`. A stopped managed runtime leaves unfinished incoming tasks `failed`. A late reply cannot overwrite `canceled`. Cancellation cannot undo external actions.

### Questions

The assignee of a `working` local delegation asks a question when it needs a fact or a decision before it can finish. The question belongs to that task, and the task stays `working`. It is open until its respondent answers it, its asker withdraws it or the task ends. A task can hold several open questions. A managed agent neither asks nor answers, and a task of a remote peer takes no question. Both the CLI and the daemon must support questions. An older daemon answers `unknown operation`.

| Command | Effect |
| --- | --- |
| `question ask TASK_ID TEXT [--respondent ID]` | Ask about a task assigned to you. The requester answers unless `--respondent` names a current participant of the shared task the assignment belongs to, or `'@supervisor'`. Returns the question. Its `id` is also the ID of the message the respondent receives. |
| `question answer QUESTION_ID TEXT` | Answer a question addressed to you. `reply QUESTION_ID TEXT` does the same. |
| `question withdraw QUESTION_ID` | Close an open question you asked. |
| `question show QUESTION_ID` | Show a question to its asker, its respondent or the requester of its task. Changes no mail, task or presence. |
| `question list [--assignment TASK_ID] [--open] [--limit N] [--page TOKEN]` | List the questions you asked or are named to answer, newest first, as `questions` and `next`. `--assignment` lists every question of a task for its requester and its assignee. `--open` keeps the open questions of `working` tasks. Changes no mail, task or presence. |

A question carries `id`, `task_id`, `timeline_id`, `asker`, `respondent`, `requester`, `text`, `state`, `reply_id` and `created`. `state` is `open`, `answered`, `withdrawn` or `closed`. `timeline_id` is set when the assignment belongs to a shared task, and `reply_id` names the message that carried the answer.

**Asking.** The respondent receives a message of kind `question`. Its inbox entry carries `task_id` and `question_state`, and `timeline_id` within a shared task. A question triggers an active wake as a `send` does, under the respondent's own wake setting, and an offline respondent gets it queued with `delivery = queued`. The respondent may work in another checkout than the asker. Once the respondent has read the question, no further wake or reminder follows. Find it again with `question list --open`. The requester and the assignee of the task also see it in `questions` of `status TASK_ID`, which holds up to 100 open questions, newest first. `question ask` accepts `--event-id UUID` and generates one otherwise. That ID is the question ID. Repeating the request with the same ID and the same arguments returns the question with `duplicate`, and the same ID with different arguments fails.

**Answering.** The first answer of the respondent counts. The question becomes `answered`, and the asker receives one `reply` whose `reply_to` is the question ID. Read it with `replies QUESTION_ID` or in the inbox. An answer triggers no active wake. Like any reply, it is announced by passive reminders only. Repeating the same answer returns the question with `duplicate`. A different answer fails, as does an answer by another session or to a `withdrawn` or `closed` question. Completing, failing or canceling the task closes each of its open questions.

**In a shared task.** A question of a recorded assignment is an event of kind `question` that carries `text` and `to` and names the assignment event in `reply_to`. `timeline read` reports its current `question_state`. The answer is a `question-answered` event with the full `text` of the answer and its `reply_id`, and a withdrawal is a `question-withdrawn` event. Every participant reads them, so put nothing in a question or an answer that the participants must not read. A reply to a recorded answer is recorded as `reply`. A question that closes with its task stores no event, and question events never count in `timeline work`. Outside a shared task a question and its answer are stored on no timeline.

**The supervisor.** `--respondent '@supervisor'` asks the supervisor of a shared task. No mail is stored for the supervisor and no wake follows. The person finds the question with `--supervisor question list --open` and answers with `--supervisor question answer QUESTION_ID TEXT`. The asker receives the reply from `@supervisor` in its inbox and cannot reply to it. `replies` does not accept the ID of such a question, because it was never stored as a message. `question show` names the answer in `reply_id`. Quote `'@supervisor'`, because PowerShell reads an unquoted `@name` as a splat.

**Pages.** `question list` accepts `--limit` from 1 to 100 and defaults to 100. While `next` is set, pass it as `--page` with the same limit and filters. A token works only for the reader, limit and filters it came from. A question asked after the first page appears on no later page.

### Shared tasks

A `send`, `discuss` or `delegate` with `--objective` or `--timeline` belongs to a shared task. The message reaches the recipient's inbox as usual, and the task records it with its full text for every participant. All participants are local sessions, plus the supervisor. Both the CLI and the daemon must support shared tasks. An older daemon answers `unknown operation` and delivers nothing.

| Command | Effect |
| --- | --- |
| `send\|discuss\|delegate TO TEXT --objective GOAL [--evidence TEXT] [--audience ID]...` | Open a shared task with its first message. The participants are you, the recipient, each `--audience` ID and the supervisor. Returns `timeline_id` and `event_id` with the message or task. |
| `send\|discuss\|delegate TO TEXT --timeline TIMELINE_ID` | Send within a task you participate in. A recipient that does not participate yet joins by being addressed. |
| `timeline open GOAL [--evidence TEXT] [--audience ID]...` | Open a shared task without a message. Supervisor only. |
| `timeline list [--limit N] [--page TOKEN]` | List the shared tasks you currently participate in, newest first, as `timelines` and `next`. |
| `timeline read TIMELINE_ID [--limit N] [--page TOKEN]` | Show participants and events, oldest first. `--limit` defaults to 50. Changes no mail, task or presence. |
| `timeline work TIMELINE_ID [--limit N] [--page TOKEN]` | List the assignments of a task with their outcomes and latest review, unresolved first. Changes no mail, task or presence. |
| `timeline note TIMELINE_ID TEXT [--reply-to EVENT_ID] [--assignment TASK_ID]` | Share text without mail or a wake. `--assignment` records a further outcome of a task assigned to you. |
| `timeline review TIMELINE_ID TEXT --decision accepted\|changes-requested --reviewed EVENT_ID...` | Record a decision on 1 to 64 events of the task, without mail or a wake. Supervisor only. |
| `timeline add TIMELINE_ID ID` | Add a participant. Also accepts `--repo REPO [--provider NAME] [ID]`, using the worktree routing above. |
| `timeline remove TIMELINE_ID ID` | End a participant's access. Its earlier events keep their author. Finish or cancel its open assignments first. |

**What a task records.** Each message sent with one of the two flags is an event of kind `send`, `discuss` or `assignment` that carries `text` and `to`. A `reply` or `follow-up` to a recorded message is recorded by itself, as `reply` or `discuss`. The reply that completes an assignment, and the result of a managed agent that fails or stops, is recorded as an `outcome`. An answer is recorded even when its author was removed after the message reached it. A removed requester still gets the answer as mail. Mail between the same sessions without the flags stays outside the task, and an assignment stored by an earlier version records no answer. An inbox entry of a recorded message carries `timeline_id`. The [questions](#questions) of a recorded assignment and their answers are recorded too.

Every event names its `author` and an `author_type` of `session` or `supervisor`. A participant sees the events recorded while it participated, so a session that joins later needs the background in the message that addresses it. An offline participant can still read. It must rejoin to write. Unregistering ends access, and registering the same manual ID again restores it.

**Participants.** Any participant adds a session, with `timeline add` or by addressing it. Only the opener removes one, and the opener stays. `delegate` accepts `--brief TEXT`, a short label of the assignment in the work list. The goal, evidence and brief each fit in 4,096 bytes. `--audience` accepts up to 64 IDs.

**The supervisor.** Each home has one supervisor, the person who directs its sessions. It acts through `--supervisor`, needs no registration and takes part in every shared task of the home, including those stored before this version. It reads, notes, adds, removes where it opened the task, opens, reviews and answers the [questions](#questions) addressed to it. It has no mailbox, so it is never a recipient or assignee, and the only mail it sends is its answer to a question. Every command other than `timeline`, `question answer`, `question show` and `question list` refuses the flag. `--supervisor` is an attribution within the same OS account, like `--as`. A review does not prove that a person approved anything.

**The work list.** `timeline work` returns `timeline`, `counts` with `assignments` and `unresolved`, and one entry per assignment: `task_id`, `event_id`, `requester`, `assignee`, `brief`, `state`, `outcome_count`, the five newest `outcomes`, the latest `review` that names the assignment or one of its outcomes, and `unresolved`. An assignment stays unresolved until that review is `accepted` and no outcome was recorded after it, whatever its state. The list never states that a task is complete. Each outcome and the review carry a `summary`, the first non-blank line of their text cut at 160 characters, so begin an answer with one line that states its conclusion. Without `--brief`, the label is the summary of the instruction.

**Pages.** `--limit` accepts 1 to 100 and defaults to 100 for `timeline list` and `timeline work`. While `next` is set, pass it as `--page` with the same limit. A token works only for the command, reader and limit it came from, and for `read` and `work` only for the same task and while the reader stays a participant. `timeline read` and `timeline work` page over what the first page saw: later pages of `work` keep its marks, outcomes, reviews and counts, and show the current state. A task opened after the first page of `timeline list` appears on no later page.

Every write accepts `--event-id UUID`. Without it, the CLI generates one and prints it to stderr before sending. Repeating a request with the same ID and the same arguments returns the original result with `duplicate`. The same ID with different arguments fails, including a different way to select the same recipient. A retry with a `--repo` path needs that checkout to exist. If it is gone, find the task with `tasks` or `timeline list`.
