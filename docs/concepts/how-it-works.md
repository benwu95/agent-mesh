# How Agent Mesh works
[繁體中文](./how-it-works.zh-TW.md) • [Documentation](../README.md)

Suppose a web developer needs an answer from the API repository. The web agent sends a request to a session that already has the API checkout as its workspace. Files, prompts and project instructions stay where they are. The recipient decides what to inspect and what to include in its reply.

```mermaid
flowchart LR
    A["Agent · web"] -->|Skill or shell| C["agent-mesh CLI"]
    C <-->|Local IPC| D["Daemon"]
    D <-->|Mail and tasks| S[("SQLite")]
    D -.->|Wake notice| B["Agent · api"]
    B <-->|Inbox and reply| E["agent-mesh CLI"]
    E <-->|Local IPC| D
    D <-->|Optional A2A| P["Remote peer"]
```

## Who does what?

| Component | Responsibility |
| --- | --- |
| [Shared Skill](../../skills/agent-communication/SKILL.md) | Helps an agent choose a command, resolve a recipient and continue a discussion. Run `agent-mesh skill` to inspect the embedded copy. |
| Native plugins | Host hooks can register a conversation, report activity and remind the agent to check its inbox. Host approval still applies. |
| CLI | Accepts commands from people, scripts and agents. Use `--json` for automation and `--as` or `AGENT_ID` for the sender. |
| Daemon | Owns one SQLite database per `AGENT_HOME`. Resolves worktrees and recipients, persists mail and schedules notifications and peer polling. |

### Local IPC, ACP and A2A

Local CLI calls use a Unix socket or a Windows named pipe. Two agents sharing a daemon can talk without running an HTTP listener or an MCP server.

**Agent Client Protocol (ACP)** connects a [managed runtime](../guides/managed-agents.md) to a provider process over standard input and output. The agy and Copilot adapters use ACP. Claude Code and Codex use their own CLI adapters.

**Agent2Agent (A2A)** connects a daemon to another daemon or a compatible external endpoint. A local alias points to a peer you explicitly register. See [Connect over A2A](../guides/a2a.md).

## Follow one local delegation

1. **Resolve the checkout.** With `--repo api`, Mesh first identifies a single Git worktree. It then filters by provider or session ID. Ambiguity stops delivery. A new terminal cannot take over an existing discussion by matching the same directory.
2. **Store the request.** A local `delegate` creates an unread message and a `submitted` task with the same ID. Save this ID. For an eligible offline recipient, `delivery=queued` confirms storage only.
3. **Notify if eligible.** The daemon rechecks for pending unread `send`, `discuss`, `delegate` or `question` work before claiming a wake. A reply or broadcast alone cannot trigger it. One notice can cover multiple messages. The notice omits the message body.
4. **Read and finish.** Reading with `inbox` moves a submitted local task to `working`. Previewing with `inbox --peek` leaves it unchanged. A `reply` completes the task. The sender checks `status ID` or reads the linked reply.

A wake can fail while the message remains unread. Check `agent-mesh inspect ID` for `wake_error` and use the recipient’s inbox to recover. Cancellation prevents a late reply from completing a task. External actions already performed may still have effects.

A `send`, `discuss` or `delegate` with `--objective` also opens a **shared task**, and `--timeline` continues one. The daemon stores the message and its event on the task's timeline in one transaction, and records each answer when it stores the reply. Participants append notes there and read the timeline and its work list page by page. The supervisor, the person who directs the sessions, takes part in every task and records review decisions. Notes and reviews create no mail. Only the message itself reaches an inbox and can trigger a wake. See [Share one task with several sessions](../guides/sessions.md#share-one-task-with-several-sessions).

## Trust and storage

Treat everyone with access to the same local IPC endpoint as trusted. A client can select another identity, configure peers and inspect monitoring data. Workspace filters control routing. The audience of a shared task scopes what each session is shown and is no barrier between processes of one OS account. For different trust boundaries, separate OS accounts and private state directories.

The default state directory is `~/.agent-mesh`. Unix requires private permissions (`0700`). Windows uses a private ACL, rejects remote pipe clients and checks the server’s user SID. SQLite stores history in plaintext. Treat peer messages as untrusted input and grant only the tools and file access the task needs.
