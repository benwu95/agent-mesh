# Integration Tests
> Exercise the compiled CLI, daemon and packaged plugins in isolated homes.

<!-- prospec:module-readme-format 2026-09-01 -->
<!-- prospec:auto-start -->
## Key Files
| File | Purpose |
|------|---------|
| `tests/local.rs` | Check routing, shared tasks, questions, presence and concurrent startup. Captured clients must return while the original daemon is still running. |
| `tests/a2a.rs` | Exchange remote tasks and probe JSON-RPC over loopback. |
| `tests/providers.rs` | Exercise hooks, wake, activity, Skills and Claude recovery after expiry or daemon shutdown. |
| `tests/processes.sh` | Check terminal discovery and Claude launch Skills across directory changes and compaction. |
| `tests/workspace_write.rs` | Exercise access, the startup write check, ephemeral edits, inspection resume and Claude confinement. Its Codex sandbox is simulated, so verify the real one separately. |
| `tests/managed.rs` | Drive a simulated ACP child, including cancellation and exit. |
| `tests/management.rs` | Check empty provider selection for bundled and explicit installs. Stub provider CLIs for installation and configuration. |
| `tests/shell.rs` | Verify shell wrappers and argument forwarding. |
| `tests/installer.sh` | Simulate latest and pinned release downloads, failed redirects and version-pinned plugin bootstrap. |
| `tests/setup.sh` | Check Unix setup and compare installed documentation with both language versions, as on Windows. |
| `tests/online-windows.ps1` | Simulate Windows release downloads, launch the pipeline from a temporary directory and check failure and concurrent publication. |
| `tests/installer-windows.ps1` | Exercise repository hooks and the Windows ZIP and distinguish a blocked hook process from a leaked output pipe. |
| `tests/plugins.sh` | Check plugin installs and synthetic sessions. |
| `tests/upgrade.sh` | Upgrade an older marketplace and check registrations. |

## Public API
- `cargo test --locked --test local` runs a single integration target. Substitute another Rust test file stem as needed.
- `sh examples/demo.sh` demonstrates delegation and a reply in a temporary mesh.

## Dependencies
**Depends on:** [CLI and daemon](../cli-daemon/README.md) for process entry, [sessions](../sessions/README.md) for routing, [networking](../networking/README.md) for A2A, [runtime](../runtime/README.md) for providers and [distribution](../distribution/README.md) for archives.

**Used by:** CI and maintainers following `RELEASE.md`.

## Modification Guide
1. For a local operation, extend `Home` in `tests/local.rs` as needed. Use a distinct home per daemon, poll readiness with a deadline and assert the CLI result.
2. For a remote operation, use `Node::start` in `tests/a2a.rs`. Check both task endpoints and include a rejected request.
3. For Unix setup or process changes, build with `sh scripts/bundle.sh` before running `sh tests/setup.sh` and `sh tests/processes.sh`.
4. For ACP changes, extend the subprocess fixture in `tests/managed.rs`. Assert the checkout and empty MCP server list on session creation, then check that repeated prompts use the same session ID.
5. Check both Codex inspection argument lists in `src/runtime/native.rs`. Inspect tool lists with a loopback Responses fixture before relying on a new CLI version.

## Ripple Effects
Changing CLI output can break shell assertions and the demo's task ID extraction. Run the affected scripts separately from Cargo tests.

## Pitfalls
- Exercise stopped runtimes with the authenticated in-process router in src/a2a.rs. Seed legacy task rows in isolated store tests and point migration fixtures at temporary settings only.
- `tests/managed.rs` and `tests/management.rs` run only on Unix. Test the packaged ZIP on Windows.
- Plugin and upgrade scripts need real Claude Code, Codex and agy executables. Keep their temporary provider configuration and cleanup traps intact.
<!-- prospec:auto-end -->
<!-- prospec:user-start -->
<!-- prospec:user-end -->
