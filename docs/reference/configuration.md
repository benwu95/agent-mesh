# Agent Mesh Configuration Reference
[繁體中文](./configuration.zh-TW.md) • [Documentation](../README.md) • [CLI reference](./cli-reference.md)

Agent Mesh reads `config.toml` from the selected home. The file is optional. Use `agent-mesh setup` for discovery, notifications and startup, or edit the file for the other settings. Copy only the sections you need from [advanced.toml](../../examples/advanced.toml) and the [wake examples](../../examples/config.toml).

```sh
agent-mesh --json config
agent-mesh --json doctor
```

`config` validates the file and prints a summary. `doctor` also checks the current environment and daemon connection. Unknown settings, invalid values and missing configured webhook tokens can prevent startup. After a change, let outstanding tasks finish, run `agent-mesh stop` if the daemon is running, then reconnect or start `agent-mesh daemon`. Keep any required environment variables and listener flags. See [Upgrading](../guides/upgrading.md).

## Paths and environment

| Name | Purpose |
| --- | --- |
| `AGENT_HOME` | Defaults to `~/.agent-mesh` on Unix or `%USERPROFILE%\.agent-mesh` on Windows. `--home DIR` takes precedence. The home holds `config.toml`, `mesh.sqlite3` and the daemon and startup locks. IPC uses `agent.sock` on Unix or a local named pipe on Windows. |
| `AGENT_ID` | Local session identity. `--as ID` overrides it. Setting `AGENT_ID` in the host environment suppresses automatic registration by hooks. |
| `PATH` | The CLI looks for installed providers here. The daemon needs its own access to wake executables and `agent-mesh`. Login services may have a different environment from your shell. |
| `CLAUDE_CONFIG_DIR`, `CODEX_HOME` | Absolute paths override `~/.claude` and `~/.codex` for provider Skill discovery. |
| `CLAUDE_CODE_SESSION_ID` | Binds the Claude Code Monitor to a session. When missing, use the next prompt hook for reminders. |
| `AGENT_TOKEN` | Required in the daemon environment for inbound A2A HTTP. |
| `AGENT_PEER_*_TOKEN`, `AGENT_WAKE_*_TOKEN` | Optional outbound bearer credentials for peers and webhooks. Configure a variable name with `peer add --token-env` or `token_env`. |

Token variable names accept ASCII letters, digits and underscores with the prefixes and suffixes above. Use nonempty token values containing only visible ASCII characters without spaces. Keep the values out of TOML and Git. Set them before starting the daemon. Running `config` with a webhook token reference also requires the variable locally.

Use a private local directory with Unix mode `0700` or a private Windows ACL. Avoid symlinks and junctions. SQLite stores history in plaintext. Anyone with access to local IPC can switch IDs, inspect traffic and configure peers. Use separate OS accounts for separate trust boundaries.

## Daemon and sessions

All durations below are integer seconds. The daemon and session timeouts are independent.

| TOML key | Default | Values and behavior |
| --- | --- | --- |
| `daemon.startup` | `"on-demand"` | `"on-demand"` starts the daemon on first use. `"manual"` and `"login"` both disable automatic startup by the CLI. |
| `daemon.idle_timeout` | `1800` | 1–86,400. An on-demand daemon can exit after this idle period if no requests or jobs keep it busy. Foreground daemons and HTTP listeners stay running. |
| `session.auto_cleanup` | `true` | Set `false` to disable session expiry. Explicit departures and verified process exits still take effect. |
| `session.idle_timeout` | `1800` | 1–604,800. After this interval without a signal, an exclusive live host gives activity `away`. Inconclusive evidence gives status `unknown`. Manual `register` identities do not expire. |
| `session.heartbeat_interval` | `30` | 1–3,600. Suggested reporting interval returned by `join`. Integrations can run `agent-mesh --as ID heartbeat` to refresh presence without declaring activity. |

Use `agent-mesh setup --startup login --yes` to register a macOS LaunchAgent, Linux systemd user unit or Windows Task Scheduler job for the next sign-in. Editing TOML alone does not register the service. To remove it, use the same executable and home with `agent-mesh setup --startup on-demand --yes` while login mode is still configured.

## Discovery

| TOML key | Default | Values and behavior |
| --- | --- | --- |
| `discovery.auto_register` | `true` | Set `false` to skip automatic Hook registration. Explicit `join`, `register` and `start` remain available. |
| `discovery.scope` | `"workspace"` | `"workspace"` limits joined sessions to the same working directory. `"local"` allows cross-directory access. `"remote"` keeps the local workspace rule and adds configured A2A peers. |

These rules apply to ordinary discovery and direct routing involving joined sessions. Two manual registrations can communicate across directories. Manual registrations can also contact peers. Explicit `--repo` selection can cross directories within the home. `list --all` and `watch` can show data across workspaces. See [Sessions](../guides/sessions.md).

## Notifications

`notifications.mode` applies to automatic joins through native hooks. A matching `[providers.NAME]` takes precedence. A [managed agent](../guides/managed-agents.md) launched with `start` reads its own inbox and can incur model charges regardless of this setting.

| Mode | Behavior |
| --- | --- |
| `"passive"` | Remind the session at its next supported interaction. |
| `"notify"` (default) | Claude Code uses Monitor when bound. Codex uses `codex queue` on the existing thread. agy gets a reminder at the next PreInvocation. |
| `"autonomous"` | Claude and agy can launch separate `-p` turns in the workspace. Codex still uses its existing thread. New turns can incur charges. |

## Wake adapters

For manual `register` and `join` commands, `--wake none` disables active wake. `--wake NAME` looks up a configured provider first, then a [built-in preset](../../src/wake-presets.toml). Omitting `--wake` checks only the configured provider matching the session's provider. Without a match, read the inbox manually.

| Built-in selection | Action |
| --- | --- |
| `--wake codex --target THREAD` | Run `codex queue` on an existing thread with a 15-second timeout. |
| `--wake claude`, `--wake agy`, `--wake copilot` | Run the selected CLI with `-p` in the registered workspace. Each new turn can incur charges. |
| `--wake tmux --target %2` | Send a reminder and Enter to a dedicated pane running `claude`, `codex`, `agy` or `copilot`. |

### Custom providers

Use a separate `[providers.NAME]` table for each adapter. Names accept ASCII letters, digits, `.`, `_`, `+` and `-`. Quote TOML names containing `.` or `+`. Empty names, `none` and `remote` are reserved. Each table requires `wake`. Only add the fields for that adapter.

```toml
[providers.custom-agent]
wake = "command"
command = "my-agent"
args = ["--id", "{agent_id}", "--prompt", "{notification}"]
```

Replace `my-agent` and the arguments with the trusted CLI's actual syntax. Restart the daemon after editing, then register from the target working directory.

```sh
agent-mesh register reviewer --provider custom-agent --skill review
agent-mesh inspect reviewer
```

| `wake` | Fields and constraints |
| --- | --- |
| `"passive"` | No additional fields or `--target`. Native hooks can provide reminders on interaction. |
| `"wait"` | Only for `[providers.agy]`, without a target. Put the CLI on PATH. Hooks request `agent-mesh wait --as ID` in the background. A wake and one extra Stop turn to rearm may incur charges. If approval is required and the command is not allowed, each launch prompts. Manage approvals in agy with `/permissions`. See [native waiting](../guides/sessions.md#wait-in-native-agy). |
| `"monitor"` | Only for `[providers.claude]`. No additional fields or `--target`. The Claude Code hook enables Monitor on automatic join. |
| `"command"` | `command` is a required executable name or absolute path. `args` is a string array, default `[]`. Arguments pass directly without shell expansion. `timeout_secs` accepts 1–3,600 seconds, default `300`. |
| `"tmux"` | `foreground` is an array of allowed process names. If omitted or empty, it defaults to the configured name. Requires `--target` with `%` and a numeric pane ID. Timeout is 15 seconds. |
| `"webhook"` | `url` is required. Optional `token_env` names an `AGENT_WAKE_*_TOKEN` variable. POST JSON contains `agent_id`, `session_id` and `notification`. Without a target, `session_id` is `null`. The receiver must return 2xx within 10 seconds and arrange inbox processing. |

Command arguments accept only `{agent_id}`, `{notification}` and `{session_id}` as placeholders. The last one requires `--target SESSION` for manual registration. Omit `--target` for commands without it. A target cannot be blank, begin with `-` or contain control characters. Automatic joins supply the native session ID for webhooks and commands that need it. Use manual registration for tmux.

```toml
[providers.opencode]
wake = "tmux"
foreground = ["opencode"]

[providers.bridge]
wake = "webhook"
url = "http://127.0.0.1:9000/notify"
# token_env = "AGENT_WAKE_BRIDGE_TOKEN"
```

```sh
tmux list-panes -F '#{pane_id} #{pane_current_command}'
agent-mesh register reviewer-tmux --provider opencode --target %2
```

Replace `%2` with a verified dedicated pane. Set `AGENT_ID`, `AGENT_HOME` and `PATH` in the receiving session first. Dead panes, copy mode and unexpected foreground processes block delivery. tmux sends Enter, so avoid panes with pending input or approval prompts.

### Delivery and permissions

The daemon stores messages before waking a session. Only pending unread `send`, `discuss`, `delegate` and `question` messages trigger active wake. A follow-up is stored as `discuss`. Notifications contain a fixed prompt and identity. Read the inbox for the original text and treat it as untrusted. Agent Mesh does not approve tools on your behalf.

Wake processes run in the registered workspace. Agent Mesh removes inherited `AGENT_*` and `*_TOKEN` variables from child processes, then sets `AGENT_HOME`, `AGENT_ID` and `AGENT_MESH_WAKE=1`. Ensure the provider has another way to authenticate. Other environment variables and existing tool permissions can remain available.

Wake runs once at a time per ID and groups pending notices. Success confirms notification only. Failures do not retry automatically. Check `wake_error` with `agent-mesh inspect ID` and recover messages with `agent-mesh --as ID inbox --all`.

A saved `config:NAME` binding uses the edited definition after a daemon restart. Removing that definition causes a wake error. To change a manual registration's source or target, finish or cancel pending work, run `agent-mesh --as ID unregister` and register again in the original directory.

## A2A

| TOML key | Default | Behavior |
| --- | --- | --- |
| `a2a.enabled` | `false` | Enable inbound HTTP. One `AGENT_TOKEN` grants access to all local agents served by this daemon. |
| `a2a.listen` | `"127.0.0.1:8101"` | Loopback IP address and port. Setting the address alone leaves HTTP disabled. `daemon --listen IP:PORT` explicitly enables HTTP and overrides the address. |

Discovery scope and inbound HTTP are independent. For cross-machine access, use an HTTPS reverse proxy and `daemon --listen` with `--public-url`. Outbound peer and webhook URLs require HTTPS except for loopback HTTP. Omit credentials, queries and fragments. The HTTP client follows no redirects. See the [A2A guide](../guides/a2a.md) for peer registration and a two-daemon example.
