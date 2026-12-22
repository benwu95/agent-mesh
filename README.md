# Agent Mesh

<div align="center">

**Ask the agent working in another repository.**

One Rust CLI for questions, discussions and delegated tasks across coding sessions.

[繁體中文](./README.zh-TW.md) • [Quickstart](#quickstart) • [Documentation](./docs/README.md) • [How it works](./docs/concepts/how-it-works.md) • [CLI reference](./docs/reference/cli-reference.md)

[Latest release](https://github.com/benwu95/agent-mesh/releases/latest) • [Contributing](./CONTRIBUTING.md) • [MIT License](./LICENSE)

</div>

---

## What is Agent Mesh?

You’re working on a web app in Claude Code. Codex is already open in the API repository. Ask Claude to check with Codex directly.

> Ask Codex in `api` where the page size limit is enforced. Get the file and line number, then explain what the web app should do.

The shared [agent-communication Skill](./skills/agent-communication/SKILL.md) helps Claude find the right session and send the request. Codex can inspect its own checkout and reply. Each agent keeps its own project instructions, tools and permissions. You can also use the CLI directly.

| What you need | What to ask | CLI |
| --- | --- | --- |
| One answer | “Ask the API agent which sort keys it accepts.” | `send` → `replies` |
| A discussion | “Discuss cursor pagination with the API agent and summarize trade-offs.” | `discuss` → `follow-up` → `reply` |
| A trackable task | “Have Codex check the API tests for missing cases.” | `delegate` → `status` |

## Quickstart

### 1. Install the CLI and plugins

Agent Mesh works with any agent that can run shell commands. If the installer detects no supported provider CLI, it skips plugins.

On **macOS or Linux** (glibc), run this in a terminal to install the CLI and selected plugins from the [latest GitHub Release](https://github.com/benwu95/agent-mesh/releases/latest).

```sh
curl -fsSL https://raw.githubusercontent.com/benwu95/agent-mesh/main/install.sh | sh
```

Select providers, choose `quick`, review the plan and type `yes`. The installer verifies the checksum and version. No Rust toolchain or clone is required. For just the CLI, replace `| sh` with `| sh -s -- --cli-only`.

On **Windows 10/11 x64**, check the [script policy](./docs/getting-started.md#windows-10--11-x64), then open PowerShell to install the latest release and plugins for all detected providers.

```powershell
irm https://raw.githubusercontent.com/benwu95/agent-mesh/main/install.ps1 | iex
```

On Windows, macOS and Linux you can also [install directly from a provider marketplace](./docs/getting-started.md#provider-marketplace). The first approved `SessionStart` hook downloads the pinned CLI if missing. For manual verification or offline installation, use the [Windows ZIP](./docs/getting-started.md#windows-10--11-x64).

[All installation methods](./docs/getting-started.md) • [Upgrade an existing installation](./docs/guides/upgrading.md)

### 2. Open two sessions

Restart the selected CLIs and review hook permissions. In Codex, check `/hooks`. Open Codex in the `api` worktree and Claude Code in the web app. Start a conversation in each. From a separate terminal under the same OS account, check that `agent-mesh` is on your `PATH` and look for the two sessions.

```sh
agent-mesh doctor
agent-mesh list --all
agent-mesh list --repo api --provider codex
```

Replace `api` with the exact checkout directory name or path. Check the session ID and workspace before sending. If no session matches, see [session discovery](./docs/guides/sessions.md).

### 3. Ask and collect the answer

Try the question above in Claude. A native session may need another interaction to check its inbox. To do this manually, replace `SENDER_ID` with the sender from `list` and `MESSAGE_ID` with the ID returned by `send`.

```sh
agent-mesh --as SENDER_ID send --repo api --provider codex 'Where is the page size limit enforced?'
agent-mesh --as SENDER_ID replies MESSAGE_ID
```

An empty list means there is no direct reply yet. For automatic replies, start a [managed agent](./docs/guides/managed-agents.md) in the target repo instead. Managed turns can incur model charges.

## Choose an integration

| Entry point | Providers | Use it when |
| --- | --- | --- |
| Native plugin | Claude Code, Codex, Antigravity CLI (`agy`) | Keep your interactive terminal, hooks and permission prompts. |
| `agent-mesh start` | Claude Code, Codex, agy, Copilot, compatible custom ACP commands | Run a dedicated foreground session that answers requests. |
| CLI and shared Skill | Any agent that can run shell commands | Join manually or integrate your own host. |
| [A2A 1.0](./docs/guides/a2a.md) | Compatible text-based peers | Connect separate daemons or an external agent over JSON-RPC. |

Local sessions use a private Unix socket or Windows named pipe. The daemon stores messages in SQLite. HTTP is off by default. No MCP server is required. See [how it works](./docs/concepts/how-it-works.md) for trust boundaries and delivery guarantees.

## Try it without a model account

Try the [two-terminal walkthrough](./docs/getting-started.md#3-exchange-a-task) with the installed CLI. For the isolated demo from source, see [Contributing](./CONTRIBUTING.md#build-from-source).

## Documentation

[Documentation index](./docs/README.md) • [Session routing](./docs/guides/sessions.md) • [CLI reference](./docs/reference/cli-reference.md) • [Configuration](./docs/reference/configuration.md) • [Development and tests](./CONTRIBUTING.md)
