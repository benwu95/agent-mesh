# CLI and Daemon
> The same binary parses user commands and serves requests for one private Agent Mesh home.

<!-- prospec:module-readme-format 2026-09-01 -->
<!-- prospec:auto-start -->
## Key Files
| File | Purpose |
|------|---------|
| `README.md`, `docs/README.md` | Start here for the quickstart and topic index. Keep the online installers and provider options aligned with `docs/getting-started.md`. Keep development instructions in `CONTRIBUTING.md`. Mirror reader pages in `.zh-TW.md`. |
| `src/cli.rs` | Defines clap commands, serializes requests and renders replies. |
| `src/main.rs` | Locks the home, accepts requests and schedules wake and polling jobs. |
| `src/ipc.rs` | Implements Unix socket transport and private directory checks. Launches the daemon without descriptors leaked by the caller. |
| `src/ipc_windows.rs` | Verifies named pipe ownership. Launches the daemon with no inherited handles and the selected absolute `AGENT_HOME`. |
| `src/manage.rs` | Inspects configuration and applies setup choices. |
| `src/shell.rs` | Prints shell functions for launching managed providers. |

## Public API
- `cli::run()` routes local commands before opening a daemon connection.
- `cli::call(home, payload, start)` sends one newline-terminated request and unwraps the reply for CLI and hook callers.
- `manage::inspect(home, doctor)` returns effective settings and optional daemon diagnostics.
- `Shell::script()` wraps zero-argument provider calls and forwards other invocations.

## Dependencies
**Depends on:** [Sessions](../sessions/README.md) for state, [Networking](../networking/README.md) for A2A, [Runtime](../runtime/README.md) for providers and [Distribution](../distribution/README.md) for installation and login services.

**Used by:** [Tests](../tests/README.md), shell users and plugin launchers.

## Modification Guide
1. **Add a command.** Extend `Command` in `cli.rs`. Handle local actions in `run`. For IPC, check `request`, then `dispatch` in `main.rs` and `Store::execute` in `src/store.rs`. Test JSON and terminal output. A command the supervisor may run is a `timeline` subcommand whose operation `timeline::guard` lists.
2. **Change startup.** Trace `connect` through `serve` and both IPC implementations. `startup.lock` lets one client launch the daemon while others wait. Cover manual mode, simultaneous launches and shutdown in `tests/local.rs`. Keep the same startup policy for Claude binding lookup and join in `tests/providers.rs`.
3. **Change settings.** Pair `manage::setup` with `Providers::parse` in `src/wake.rs`. Check preview and apply behavior in `tests/management.rs`.

## Ripple Effects
Derive managed access from `runtime-start` or `runtime-start-write` in dispatch. Ordinary joins cannot declare runtime access. Keep native delegation examples in both sessions guides aligned with the embedded Skill.

Changing the reply envelope affects hooks and managed sessions. Keep the Windows client acknowledgement in sync with the server's wait before closing the pipe.

## Pitfalls
- Pass RemoteOutcome through exchange to Store::update_remote. Keep invalid poll acknowledgements in the existing failure accounting path.
- Setup reports `restart_required` after applying settings while a daemon is running. Keep the restart under operator control.
- Keep the `repo-` and `timeline-` operation prefixes so older daemons reject requests they cannot interpret.
- `Cli::read` rejects `--supervisor` with a typed `--as` through `ArgMatches`. A clap conflict would also fire on `AGENT_ID`, which every agent shell sets. `handle` in `main.rs` calls `timeline::guard` before it answers `stop`.
- `run` parses arguments on a thread with an 8 MiB stack. A debug build of the derived parser needs about 1 MiB, the whole main thread on Windows, and each subcommand or argument adds to it.
- Print a generated event ID to stderr before sending a shared write. An interrupted caller needs it to retry.
- Idle shutdown requires an on-demand daemon without a TCP listener, outstanding provider references or queued jobs.
<!-- prospec:auto-end -->
<!-- prospec:user-start -->
<!-- prospec:user-end -->
