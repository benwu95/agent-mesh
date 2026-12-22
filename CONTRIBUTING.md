# Contributing to Agent Mesh
[繁體中文](./CONTRIBUTING.zh-TW.md) • [Home](./README.md) • [Documentation](./docs/README.md)

Use a source checkout for development. To install a published build, follow [Getting started](./docs/getting-started.md). To update an existing installation, see [Upgrading](./docs/guides/upgrading.md).

## Build from source

Install Git, stable Rust with Cargo, rustfmt and Clippy, and a C compiler for bundled SQLite. On Windows x64 use the MSVC toolchain and Visual Studio C++ Build Tools. The first build may download dependencies.

```sh
git clone https://github.com/benwu95/agent-mesh.git
cd agent-mesh
cargo build --locked
cargo run --locked -- --help
```

Run subsequent commands from the repo root. `cargo run --locked --` rebuilds as needed and runs the checkout's CLI. The CLI and daemon share one executable. A running daemon keeps its original code until restarted.

On macOS or Linux, try a delegation without installing anything or signing in to a model provider. Rebuild the release binary after edits because the demo reuses it if present.

```sh
cargo build --release --locked
sh examples/demo.sh
```

Look for `Review complete` and `completed`. The demo starts its own daemon, registers two manual sessions and removes its temporary `AGENT_HOME` on exit.

## Install your checkout

On macOS or Linux, use the following command only when you want to update your user installation. It builds the CLI and packages plugins from the same checkout. Omitting `--local` selects GitHub Releases even from a clone.

```sh
sh install.sh --local
```

Choose the detected providers, review the plan and type `yes` to apply. For the CLI alone, append `--cli-only`. Check that `~/.local/bin` is on your `PATH`. Restart providers, review hook permissions and open a conversation in each one. Use `/hooks` in Codex. Check the result from a separate terminal.

```sh
agent-mesh --version
agent-mesh doctor
agent-mesh list --all --skill agent-communication
```

On Windows, build the ZIP using the PowerShell commands under [Testing](#testing). Extract it into an empty directory, check the [script policy](./docs/getting-started.md#windows-10--11-x64) and run `.\install-local.ps1` there. Use `-CliOnly` to skip plugins.

## Test a plugin from source

For an isolated test, use the plugin suites below. For manual development on macOS or Linux, the following commands change your user installation and provider registrations. Use an account without an existing Agent Mesh marketplace registration. Keep the registered directory available.

Start with `target/agent-mesh-plugin` absent. The packaging script creates a clean directory containing only the files intended for distribution. Avoid registering the working tree itself.

```sh
sh install.sh --local --cli-only
sh scripts/package.sh
src="$PWD/target/agent-mesh-plugin"
```

Run only the commands for the provider under test in the same shell. Then check its plugin list and session registration.

**Claude Code**

```sh
claude plugin install agent-mesh --marketplace "$src"
claude plugin list --json
```

**Codex**

```sh
codex plugin marketplace add "$src"
codex plugin add agent-mesh@agent-mesh
codex plugin list
```

**Antigravity CLI**

```sh
agy plugin install "$src"
agy plugin list --json
```

## Testing

Run the Rust checks on your platform. Integration tests need local IPC and loopback listeners. For a focused run, use `cargo test --locked --test local` for session routing or `cargo test --locked --test a2a` for peer communication. Both suites exercise all twelve directed pairs among four participants.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked -- --test-threads=1
```

**macOS and Linux.** Run the packaging step before the setup and process tests. The interactive installer test uses Python 3 and the process test uses `script` to allocate a terminal.

```sh
sh tests/installer.sh
sh scripts/bundle.sh
sh tests/setup.sh
sh tests/processes.sh
sh examples/demo.sh
```

For plugin or upgrade changes, install `claude`, `codex` and `agy` on `PATH` and run both additional suites. They use temporary homes, real provider CLIs and synthetic events without calling a model.

```sh
sh tests/plugins.sh
sh tests/upgrade.sh
```

**Windows x64.** Check the [script policy](./docs/getting-started.md#windows-10--11-x64), then use PowerShell 7 to build and test the native package. The installer test uses a temporary installation directory.

```powershell
cargo build --release --locked
.\scripts\package-windows.ps1
.\tests\installer-windows.ps1
```

## Submit a change

1. Create a branch from `main`. Check `prospec/CONSTITUTION.md` and the relevant feature under `prospec/specs/features/`. For a behavior change, describe the expected result and add a regression test with isolated state.
2. Keep CLI help, JSON output, the shared `skills/agent-communication/SKILL.md` and both language versions of the docs in sync. Add new paired pages to `scripts/doc-pages.txt` without the language or file extension.
3. Use a focused Conventional Commit such as `fix(sessions): preserve queued replies`. Open a pull request against `main` and include the reproduction steps, test results and platforms you could not exercise. Remove credentials, private paths and conversation data from examples and logs.

The native checks live in `.github/workflows/ci.yml`. The release workflow reuses them. Maintainers can follow the [release checklist](./RELEASE.md) for publication. Agent Mesh uses the MIT License.
