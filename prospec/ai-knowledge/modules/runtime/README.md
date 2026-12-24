# Provider Runtime
> The runtime connects provider sessions to the mesh through lifecycle hooks, wake adapters and managed foreground agents.

<!-- prospec:module-readme-format 2026-09-01 -->
<!-- prospec:auto-start -->
## Key Files
| File | Purpose |
|------|---------|
| `src/runtime.rs` | Registers managed agents, polls the inbox and runs one turn at a time. |
| `src/runtime/native.rs` | Resumes inspection sessions and parses one-shot edit results. |
| `src/runtime/access.rs` | Checks launch bindings, minimum provider versions and the observed write boundary. Holds Claude OS confinement and Codex policy. |
| `src/runtime/acp.rs` | Maintains a child process and exchanges ACP frames over stdio. |
| `src/hooks.rs` | Maps host events to session activity and injects inbox notices. |
| `src/skills.rs` | Discovers provider skills in workspace and user directories. |
| `src/wake.rs` | Validates configuration, chooses adapters and delivers notifications. |
| `src/wake-presets.toml` | Defines built-in command and tmux adapters. |

## Public API
- `runtime::start(home, provider, access, headless, json, auto_start)` runs a foreground session.
- `hooks::run(home, provider, event, start)` consumes host JSON and prints host-specific context.
- `skills::discover(provider, cwd)` returns up to 512 names.
- `Providers::resolve(provider, requested, target)` validates the selected wake binding.
- `Providers::notify(home, id, workspace, key, target)` delivers a claimed notice.

## Dependencies
**Depends on:** [Sessions](../sessions/README.md) for host identity and message fields, [Networking](../networking/README.md) for webhook HTTP and [Distribution](../distribution/README.md) for executable lookup.

**Used by:** [CLI and Daemon](../cli-daemon/README.md) and [Tests](../tests/README.md). Hook and runtime requests return through `hooks::rpc` and `cli::call`.

## Modification Guide
1. **Change provider launch.** Box both adapter payloads to keep the enum small across platforms. Check the `--acp` gate in `src/cli.rs`, adapter selection in `src/runtime.rs` and the runtime label in `src/main.rs`. Test native resume in `src/runtime/native.rs` and ACP exit in `tests/managed.rs`.
2. **Change notifications.** Share `wake::inbox_instructions` across hooks and active notices. Update `automatic`, `resolve` and `notify` together. Compare `examples/config.toml` and test configured overrides in `tests/providers.rs`.
3. **Change a hook.** Pair event parsing with the packaged manifest. Preserve nested and wake exclusions. For Claude prompts and compaction, resolve the launch workspace before Skill discovery. Match the canonical project or both host PID and lifetime. Pass the same evidence to join.
4. **Change ACP startup.** Negotiate version 1 and obtain a session ID from `session/new` before joining Mesh. Reuse that ID for subsequent prompts in the same checkout.

## Ripple Effects
Stored `config:` bindings must fail when removed so a built-in command cannot take over.

## Pitfalls
- The write check samples paths through `codex sandbox` or `confined`, not a real turn. Never redirect to `/dev/null` inside it, because Landlock denies that open.
- Stop a write check only by dropping its `Group`. One signal can miss a process that macOS is forking, so `Group` repeats the signal until the process group is gone.
- Keep one `interrupted()` listener from startup to shutdown. Dropping it leaves Tokio's signal handler installed and loses later signals.
- A reply or broadcast alone cannot authorize an active adapter. Keep passive notices and inbox reads separate from the wake query.
- Keep `--ignore-rules` on every Codex turn. A saved allow rule runs its command outside the sandbox.
- Write mode applies only to a newly claimed local delegation. Recheck status and use a disposable invocation. Never resume the inspection thread with edit tools.
- Only send, delegate and discuss messages start peer turns. Answering replies can create loops.
- ACP cancels permission requests. Keep the 1 MiB frame cap separate from the 65,536-byte reply limit.
<!-- prospec:auto-end -->
<!-- prospec:user-start -->
<!-- prospec:user-end -->
