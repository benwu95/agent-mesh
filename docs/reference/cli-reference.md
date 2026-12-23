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
| `monitor` | Watch for inbox notices in the Claude Code session bound by `CLAUDE_CODE_SESSION_ID`. |
| `start PROVIDER [--acp] [--headless]` | Launch a new [managed agent](../guides/managed-agents.md) in the foreground. Use `agy`, `claude`, `codex` or `copilot`, or opt into a trusted custom `NAME acp` executable with `start NAME --acp`. `--headless` ignores stdin. |
| `shell init SHELL [--provider NAME]` | Print functions for `bash`, `zsh` or `powershell` without editing startup files. Wrap one or all four built-ins. Only calls without arguments invoke `start`. |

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
| `reply RECEIVED_ID TEXT` | Answer a received message, conclude a discussion or complete a delegation using the ID from your inbox. |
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
| `status TASK_ID` | Either participant can inspect state and result. |
| `cancel TASK_ID` | Only the sender can cancel an open task. For remote work, request cancellation from the peer after it assigns an ID. |

A local delegation begins as `submitted`. Reading the inbox without `--peek` moves submitted tasks to `working`. A reply completes the task as `completed`. A stopped managed runtime leaves unfinished incoming tasks `failed`. A late reply cannot overwrite `canceled`. Cancellation cannot undo external actions.

### Shared tasks

A delegation with `--objective` or `--timeline` belongs to a shared task. All participants are local sessions. Both the CLI and the daemon must support shared tasks. An older daemon answers `unknown operation` and delivers nothing.

| Command | Effect |
| --- | --- |
| `delegate TO TEXT --objective GOAL [--evidence TEXT] [--audience ID]...` | Open a shared task with its first assignment. The participants are you, the recipient and each `--audience` ID. Returns `timeline_id` and `event_id` with the task. |
| `delegate TO TEXT --timeline TIMELINE_ID` | Add an assignment. You and the recipient must already participate. |
| `timeline list` | List the 100 newest shared tasks you currently participate in. |
| `timeline read TIMELINE_ID [--limit N] [--page TOKEN]` | Show participants and events, oldest first. `--limit` accepts 1–100 and defaults to 50. Pass `next` as `--page` with the same limit to continue. Changes no mail, task or presence. |
| `timeline note TIMELINE_ID TEXT [--reply-to EVENT_ID] [--assignment TASK_ID]` | Share text without mail or a wake. `--assignment` publishes the outcome of a task assigned to you. |
| `timeline add TIMELINE_ID ID` | Add a participant. Also accepts `--repo REPO [--provider NAME] [ID]`, using the worktree routing above. |
| `timeline remove TIMELINE_ID ID` | End a participant's access. Its earlier events keep their author. Finish or cancel its open assignments first. |

Both `delegate` forms accept `--brief TEXT`, a summary for the participants. `TEXT` goes to the recipient's inbox and is left out of the shared task. After pickup, `list` and `inspect` show its first 160 characters under `mesh_tasks`, as for any delegation. The goal, evidence and brief each fit in 4,096 bytes. `--audience` accepts up to 64 IDs. Only the session that opened the task can add or remove participants, and it cannot remove itself.

Every write accepts `--event-id UUID`. Without it, the CLI generates one and prints it to stderr before sending. Repeating a request with the same ID and the same arguments returns the original result with `duplicate`. The same ID with different arguments fails, including a different way to select the same recipient. A retry with a `--repo` path needs that checkout to exist. If it is gone, find the task with `tasks` or `timeline list`.

A participant sees events published while it participated. An offline participant can still read. It must rejoin to write. Unregistering ends access, and registering the same manual ID again restores it.
