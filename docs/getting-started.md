# Getting Started
[繁體中文](./getting-started.zh-TW.md) • [Documentation](./README.md)

Use two terminals in the same working directory to exchange a task and a reply. The CLI alone is enough. For automatic registration and the shared `agent-communication` Skill, install the plugin for each provider you use. Install and sign in to Claude Code (`claude`), Codex (`codex`) or Antigravity CLI (`agy`) first so the installer can find them on `PATH`.

## 1. Choose one installation method

For an existing installation, follow [Upgrading](./guides/upgrading.md). For a downloaded archive, compare its SHA-256 with the corresponding entry in `SHA256SUMS` from the same [GitHub Release](https://github.com/benwu95/agent-mesh/releases) before extracting it into an empty directory. The installer inside checks the executable separately.

### Windows 10 / 11 x64

Use the native `agent-mesh-x86_64-pc-windows-msvc.zip` package. It includes PowerShell hooks for Claude Code and Codex and `cmd.exe` hooks for agy. No WSL, Git Bash or Rust is required. Follow your organization's script execution policy. Run the installer in PowerShell from the extracted directory.

```powershell
.\install-local.ps1
```

This installs the CLI in `%LOCALAPPDATA%\Programs\agent-mesh`, adds it to the current and user `PATH` and installs bundled plugins for all detected providers. Pass `-CliOnly` if you have no supported CLI or want to skip plugins. Add `-SessionPathOnly` to change only this shell's `PATH`. Reopen terminals and providers. If older apps still see the previous path, sign out of Windows and back in.

### macOS and Linux with glibc (arm64 or x86_64)

**From source.** From the root of the Agent Mesh checkout, use Rust stable, Cargo and a C compiler for bundled SQLite. Cargo may download dependencies on the first build. This builds the locked CLI and packages plugins from the same checkout.

```sh
sh install.sh --local
```

**From a published release.** Once the matching release is available, run the installer from that version's checkout. Even inside a checkout, omitting `--local` downloads the pinned version using `curl`. The installer checks the SHA-256 and binary version. A download failure leaves the existing CLI in place and never triggers a source build.

```sh
sh install.sh
```

Both commands open the same installer in a terminal.

1. Press Enter to install plugins for all detected providers, enter names such as `claude codex`, or enter `none`. If no provider is detected, setup skips plugins.
2. Choose `quick` to keep existing settings. New installations default to discovery in the same workspace, notifications to existing sessions and an on-demand daemon. Choose `advanced` to change these settings.
3. Check the paths, providers and settings. Type `yes` to apply. Pressing Enter here cancels.

For unattended installation, append either `--yes` (quick setup and all detected plugins) or `--cli-only` (skip configuration and plugins). For example, `sh install.sh --local --cli-only` installs just the locally built CLI.

**From a local archive.** If downloads are restricted, transfer a verified `agent-mesh-<target>.tar.gz` for your OS and CPU. To build one on a matching machine, run `sh scripts/bundle.sh` in the checkout. From the extracted directory, install the CLI and bundled plugins for all detected providers.

```sh
sh install-local.sh
```

To select providers, run `sh install-local.sh claude codex` instead. With no provider or for a CLI-only installation, use `sh install-local.sh --cli-only`.

#### Provider marketplace

This route requires public access to both the GitHub repo and the release pinned by the plugin. Run only the commands for your provider.

Claude Code

```sh
claude plugin install agent-mesh --marketplace benwu95/agent-mesh
```

Codex

```sh
codex plugin marketplace add benwu95/agent-mesh
codex plugin add agent-mesh@agent-mesh
```

Antigravity CLI

```sh
agy plugin install https://github.com/benwu95/agent-mesh
```

Enable the plugin, review the hooks and open a new session. At `SessionStart`, the launcher tries `~/.local/bin/agent-mesh` and then `PATH`. Only if both fail does it use `curl` to download and verify the shared CLI. It skips setup and other providers. If the download fails, check connectivity and the release, then start a new session to retry. An existing CLI needs a [separate upgrade](./guides/upgrading.md).

#### Test a plugin from source

For plugin development on macOS or Linux, prepare a clean directory with the first three lines below. The output directory must be absent before packaging. Then run only the commands for your provider. Keep the registered directory in place. For routine installations use the interactive installer above.

```sh
sh install.sh --local --cli-only
sh scripts/package.sh
src="$PWD/target/agent-mesh-plugin"
claude plugin install agent-mesh --marketplace "$src"
codex plugin marketplace add "$src"
codex plugin add agent-mesh@agent-mesh
agy plugin install "$src"
```

To test all three providers after a release build, run `sh tests/plugins.sh` in the checkout. It uses a temporary home and synthetic events.

#### Check your shell path

The Unix installers use `~/.local/bin` for a new CLI. If needed, run this in each terminal and add it to your shell profile.

```sh
export PATH="$HOME/.local/bin:$PATH"
```

## 2. Verify the CLI and settings

Use the same OS account and `AGENT_HOME` in both terminals. The default is `~/.agent-mesh` (`%USERPROFILE%\.agent-mesh` on Windows). Use a private local directory with Unix mode `0700` or a private Windows ACL. For a custom Windows path, let the CLI create a new directory. Avoid shared folders, junctions and symbolic links.

```sh
agent-mesh --version
agent-mesh doctor
agent-mesh config
```

`doctor` does not start the daemon. Its `available_cli` field shows executables on `PATH` and `providers` shows configuration. Check installed plugins with the provider's own [plugin list](./guides/upgrading.md). To adjust discovery, notifications or startup without changing plugins, run `agent-mesh setup` and keep the default `none` for plugins. See [Configuration](./reference/configuration.md) before enabling automatic model turns, which can incur charges.

## 3. Exchange a task

The first connection starts the daemon by default. In manual mode, start `agent-mesh daemon` in a separate terminal first.

**With plugins.** Restart each provider and review its hook permissions. In Codex, use `/hooks`. Open two conversations in the same working directory with `AGENT_ID` unset so hooks can assign distinct identities. From a shell, check for both sessions and the Skill.

```sh
agent-mesh list --all
agent-mesh list --all --skill agent-communication
```

Ask the first agent to list Agent Mesh members and delegate a review of `git diff` to the second. If the second agent stays quiet, ask it to read its Agent Mesh inbox and reply. If hooks are unavailable, use `agent-mesh join codex SESSION` with your actual provider and a fresh session UUID. Use the returned ID with `--as` and read the shared instructions with `agent-mesh skill`. See [Sessions](./guides/sessions.md).

**With the CLI alone.** No model account is required. Use fresh IDs in place of `writer` and `reviewer` if those names have been used before. Register in terminal A, then terminal B.

**A**

```sh
agent-mesh register writer --skill implementation
```

**B**

```sh
agent-mesh register reviewer --skill review
```

**A** — Send a task.

```sh
agent-mesh --as writer delegate reviewer "Review the proposed change"
```

**B** — Read the task and replace `TASK_ID` with its full `id` before replying.

```sh
agent-mesh --as reviewer --json inbox
agent-mesh --as reviewer reply TASK_ID "Review complete"
```

**A** — Use the same ID. Expect `Review complete` in the inbox and `completed` in the task status.

```sh
agent-mesh --as writer inbox
agent-mesh --as writer status TASK_ID
```

Manual registrations persist after the terminal closes. Unregister the two test IDs when finished. Reusing an ID retains its history.

```sh
agent-mesh --as writer unregister
agent-mesh --as reviewer unregister
```

To try this exchange in a temporary home on macOS or Linux, run `cargo build --release --locked` and then `sh examples/demo.sh` from the repo root. To have a provider answer requests automatically, see [Managed agents](./guides/managed-agents.md).
