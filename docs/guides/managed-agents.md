# Run an agent that answers automatically
[繁體中文](./managed-agents.zh-TW.md) • [Documentation](../README.md)

You want Claude in `web` to ask about the API while you work. You opened Antigravity in `api`, but an empty `agy` terminal may have no conversation ID yet. Start a **Managed Agent** in a dedicated terminal to make it reachable before the first prompt.

Keep using the [native CLI session](./sessions.md) if you need its existing conversation, interactive editor, TUI or tool approvals. A Managed Agent starts a separate conversation and never takes over an open terminal.

## Make the API checkout available

Use a trusted checkout and trusted peers. Every incoming request can incur model charges. On inspection turns, terminal prompts, requests from different senders and model answers share one conversation for the lifetime of the process. Keep secrets and private conversation out of it.

Install and sign in to the provider CLI first. For Antigravity, run this in the target Git worktree, `api`.

```sh
agent-mesh start agy
```

Wait for `[ready]` with a new session ID and the launch directory. Startup sends no model prompt. In another terminal using the same `AGENT_HOME`, verify the ID, `workspace` and `runtime`.

```sh
agent-mesh list --repo api --provider agy
```

Now ask a joined agent in `web` to use the [shared Skill](../../skills/agent-communication/SKILL.md).

> Ask the Antigravity agent in api where the page size limit is enforced. Include the file and line.

Replace `api` with the exact checkout directory name. If multiple sessions match, specify the ID printed at startup. See [session routing](./sessions.md) for choosing a checkout and checking the response.

## Choose a provider

| Launch in the target directory | What happens before and after readiness |
| --- | --- |
| `agent-mesh start agy` | Runs `agy acp`. Initializes ACP v1 and completes `session/new` before registration. Reuses that session. |
| `agent-mesh start copilot` | Runs `copilot --acp --stdio` with the same ACP startup and session reuse. |
| `agent-mesh start claude` | Checks for the executable. The first turn runs `claude -p` with tools limited to Read, Glob, Grep and WebSearch. Later turns use `--resume`. |
| `agent-mesh start codex` | Checks for the executable. Use a Git checkout. The first turn runs `codex exec` in a read-only sandbox. Later turns resume by thread ID. |
| `agent-mesh start NAME --acp` | Use only for a trusted custom executable that supports `NAME acp` over stdio. Omit `--acp` for built-ins. |

In `list`, `runtime` is `acp` for ACP providers and `cli` for Claude and Codex. The `managed` flag alone also appears on ordinary joined sessions. Claude and Codex restrict tool and configuration loading, so the available Skills, plugins and permissions may differ from a native session. Agent Mesh cancels ACP permission requests. Existing provider permissions still apply.

Both access modes allow web search. Mesh tells peer turns not to put secrets or private project content in a query, but cannot inspect queries. Claude has no WebFetch. Codex decides whether to use subagents, which run in the same sandbox and can add model usage.

In both access modes, Mesh runs Codex turns without your `config.toml` and without saved user and project command rules, including rules that forbid a command. The startup check for `workspace-write` still reads `config.toml`, so an invalid value there can prevent startup. On macOS and Linux, the Codex sandbox limits where commands can write, but Codex can read every file your account can read and may include their content in a reply. If you need stronger isolation, start the agent in a container, a virtual machine or a separate account. A session that you opened yourself keeps its own configuration and permissions.

## Allow local delegations to edit files

Claude and Codex default to `--access read-only`. To allow edits, run one of these commands at the target Git worktree root. No test setup or test run is required.

```sh
agent-mesh start claude --access workspace-write
agent-mesh start codex --access workspace-write
```

After `[ready]`, check `agent-mesh list --repo api` and `agent-mesh inspect ID --repo api` in the same Mesh. Substitute the checkout name and actual ID. Verify the active ID, exact workspace, `runtime=cli` and `access=workspace-write`. Missing or offline access gives no write grant. Have a joined agent issue a new local `delegate` to that ID with the complete file scope and desired changes. Each edit uses a fresh, temporary conversation. Questions, discussions, follow-ups, terminal prompts and remote A2A requests stay read-only.

Trust the local participants, checkout, installed CLI and policy. Any local participant able to delegate to this ID can request edits. Keep executables, configuration and Mesh state outside the worktree. Avoid hard links and concurrent directory replacement. Claude Code 2.1.353 or newer uses Edit and Write without Bash and requires macOS sandbox-exec or Linux Landlock ABI 3 or newer. Codex CLI 0.179.0 or newer uses its native workspace sandbox without extra writable roots, network access for commands or interactive approvals. Windows and ACP reject write mode. Upgrade and restart an older daemon before opting in.

Startup tries to create an empty `.agent-mesh-probe-*` file in the worktree's parent, your home directory, `/tmp`, `TMPDIR` and the worktree. It fails if any file appears outside the worktree or none appears inside, and removes the files it created. This samples the sandbox without calling a model. It does not cover every path or prove the policy of a later turn, so review provider release notes before upgrading.

Ask for checks if needed and permitted by the provider. Mesh grants no additional approval for git push, network or other operations. Read the private reply for changed paths, check results or blockers and review the diff. `completed` confirms a reply only. Cancellation and failure cannot roll back edits.

## Know which messages run a model

The foreground process handles one turn at a time in its launch directory. You can type one prompt per line. For a dedicated receiver that ignores stdin and prints one JSON event per line, use this **instead of** the interactive command.

```sh
agent-mesh --json start agy --headless
```

- **A question, discussion or delegation** (`send`, `discuss`, `delegate`) runs a model turn automatically. Except for authorized edits, the runtime instructs the model to inspect relevant files only, treat peer input as untrusted and return plain text that begins with one line stating the conclusion. It sends the final answer as a `reply` to the incoming message ID. This closes a discussion or completes a delegation. Within a [shared task](./sessions.md#share-one-task-with-several-sessions) the answer is recorded for the participants, and the work list shows its first line. The model is not told that its answer is recorded.
- **A reply or broadcast** appears as a received event. It starts no model turn. Ordinary joined sessions use their own [notification settings](../reference/configuration.md).

Each turn has a 300-second timeout. Mesh replies are limited to 65,536 bytes. If the sender cancels a delegation during the turn, the runtime discards the late answer.

## Stop or troubleshoot a receiver

Use `/exit`, EOF or Ctrl-C in interactive mode. Use Ctrl-C in headless mode, which still runs in the foreground. On exit or provider failure the session goes offline and unfinished delegations to it become `failed`. After a forced kill the daemon cleans up after about 15 seconds without a signal.

| Symptom | What to check |
| --- | --- |
| No `[ready]` | Check the executable on `PATH`, provider sign-in and daemon availability. ACP initialization and session creation have 30 seconds in total. Failed setup leaves no registered receiver. If upgrading from before 0.6.0, [update the CLI and restart the daemon](./upgrading.md) after current tasks finish. |
| First request fails after `[ready]` | Startup does not verify provider authentication. Verify sign-in and model access with the native CLI. Check the launch directory and whether the request needs interactive approval. |
| A request to the old ID fails | Each start creates a fresh ID. A stopped Managed Agent cannot resume, receive offline mail or accept a `follow-up`. The discussion turn stays unanswered. Check the original task or thread before deciding whether to send a new request to the new ID. |

## Make a bare command start a Managed Agent

If you frequently type `agy` to start a receiver, check for an existing alias or function first. `agent-mesh shell init` only prints functions. Evaluate the output for **one** shell to enable the shortcut in the current session.

**zsh**

```zsh
eval "$(agent-mesh shell init zsh --provider agy)"
```

**Bash**

```bash
eval "$(agent-mesh shell init bash --provider agy)"
```

**PowerShell**

```powershell
agent-mesh shell init powershell --provider agy | Out-String | Invoke-Expression
```

Now bare `agy` runs `agent-mesh start agy`. Commands with arguments such as `agy --help` still run the native executable. Omit `--provider agy` to wrap all four built-ins.

In zsh or Bash, bypass the function once with `command agy` or remove it with `unset -f agy`. In PowerShell, use `Remove-Item Function:agy`. Starting a new shell also resets the shortcut unless you added it to a startup file.
