<!-- prospec:auto-start -->
<!-- prospec:auto-end -->
<!-- prospec:user-start -->
# Agent Mesh conventions

## Source layout and names

Agent Mesh builds one Rust 2024 binary from `src/main.rs`. Declare sibling modules there. Keep provider adapters beside `src/runtime.rs` in `src/runtime/`. Use `#[cfg]` for platform code and follow the `ipc` and `login` path overrides for replaceable Windows implementations.

Use snake_case for files, functions and JSON fields, UpperCamelCase for types and enum variants, and SCREAMING_SNAKE_CASE for constants. The CLI and plugin share the name `agent-mesh`. The `Command` enum in `src/cli.rs` uses a kebab-case `op` tag. Check explicit serde renames and the request builder before changing an operation.

Follow the surrounding file's import groups. Use `crate::` for sibling modules, `super::` for parent helpers and `::a2a` to distinguish the SDK from the local module. Group imports by crate and let rustfmt sort within groups.

## Requests and state

- Parse options with clap. Keep terminal output separate from `--json` results. Sanitize text from peers before displaying it and send diagnostics to stderr.
- Keep local IPC requests on one newline-terminated JSON line. The daemon reads up to 128 KiB including the newline. Return an `ok` flag with either `data` or `error`.
- Resolve worktrees with `src/repo.rs`. Preserve the difference between a provider, a session ID and a host process. A PID alone cannot establish process lifetime.
- Keep SQLite mutations inside `Store::tx`. Pair SQL views in `src/schema.sql` with their consumers in `src/store.rs`. Run external work outside the transaction and recheck bindings before applying results.
- For setup, preserve TOML comments with `toml_edit`, validate through `Providers::parse` and recheck the file under the setup lock. Keep preview and apply paths distinct.

## Errors and external processes

Return `anyhow::Result` at command boundaries. Use `Context` for failed operations, `ensure!` for preconditions and `bail!` for rejected cases. Follow `src/remote.rs` when reporting SDK failures so raw peer responses stay out of errors.

Pass provider arguments separately and apply `wake::agent_environment` to managed children. Preserve permission checks and timeouts. Use the shared HTTP helpers for outbound URL and token validation. Store environment variable names in configuration and resolve values in the daemon.

## Verification

Keep unit tests in the owning Rust module. Use a temporary home and the compiled binary for process-level tests in `tests/`. Run a target with `cargo test --locked --test local`, substituting its file stem. For the full Rust suite use `prospec exclusive -- cargo test --locked`.

Check `.github/workflows/ci.yml` for formatting, Clippy and native build checks. Shell and PowerShell installer tests run separately. Follow `RELEASE.md` for release checks and `docs/guides/upgrading.md` for user upgrades and rollback.
<!-- prospec:user-end -->
