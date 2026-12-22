# Getting Started
[繁體中文](./getting-started.zh-TW.md) • [Documentation](./README.md)

Use two terminals in the same working directory to exchange a task and a reply. The CLI alone is enough. For automatic registration and the shared `agent-communication` Skill, install the plugin for each provider you use. The installer looks for Claude Code (`claude`), Codex (`codex`) and Antigravity CLI (`agy`) on `PATH` only for plugin setup.

## 1. Choose one installation method

For an existing installation, follow [Upgrading](./guides/upgrading.md). For a downloaded archive, compare its SHA-256 with the corresponding entry in `SHA256SUMS` from the same [GitHub Release](https://github.com/benwu95/agent-mesh/releases/latest) before extracting it into an empty directory. The installer inside checks the executable separately.

### Windows 10 / 11 x64

**Script policy.** The installers and the Claude Code, Codex and agy hooks run PowerShell scripts, which the `Restricted` policy blocks. Windows clients use it when no policy is set. If your organization allows it, permit local scripts for your account before installing.

```powershell
Set-ExecutionPolicy -Scope CurrentUser RemoteSigned
```

Windows PowerShell and PowerShell 7 store this setting separately. Always run the command in Windows PowerShell, which the agy hooks and Claude Code hooks under Git Bash use. Run it in PowerShell 7 too if you use that. Group Policy takes precedence. After checking a script or ZIP downloaded with a browser, run `Unblock-File` on it before running or extracting it.

**Online installation.** Run this in Windows PowerShell 5.1 or PowerShell 7. It immediately executes the script from GitHub.

```powershell
irm https://raw.githubusercontent.com/benwu95/agent-mesh/main/install.ps1 | iex
```

To inspect the script first, download [install.ps1](https://raw.githubusercontent.com/benwu95/agent-mesh/main/install.ps1), review it and run `.\install.ps1`. It resolves the latest release or uses `$env:AGENT_MESH_INSTALL_VERSION = "v0.6.0"` if set. It verifies the ZIP checksum and CLI version against the same tag. If no provider is detected, installation continues without plugins.

**Offline installation.** Use the native [`agent-mesh-x86_64-pc-windows-msvc.zip`](https://github.com/benwu95/agent-mesh/releases/latest/download/agent-mesh-x86_64-pc-windows-msvc.zip) package. It includes PowerShell hooks for Claude Code and Codex and `cmd.exe` hooks for agy. No WSL, Git Bash or Rust is required. Run the installer in PowerShell from the extracted directory.

```powershell
.\install-local.ps1
```

This installs the CLI in `%LOCALAPPDATA%\Programs\agent-mesh`, adds it to the current and user `PATH` and installs bundled plugins for all detected providers. If no provider is detected, the installer skips plugins automatically. Use `-CliOnly` to skip them even when providers are present. ZIPs from v0.6.0 and v0.6.1 require `-CliOnly` when no provider is detected. Add `-SessionPathOnly` to change only this shell's `PATH`. Reopen terminals and providers. If older apps still see the previous path, sign out of Windows and back in.

### macOS and Linux with glibc (arm64 or x86_64)

**GitHub Release.** Open a terminal and run the installer. It resolves the latest release once and downloads the checksums and package from that tag. It checks SHA-256 and the CLI version before replacing anything. A failed download leaves the existing CLI in place.

```sh
curl -fsSL https://raw.githubusercontent.com/benwu95/agent-mesh/main/install.sh | sh
```

To review the installer first, download [install.sh](https://raw.githubusercontent.com/benwu95/agent-mesh/main/install.sh) and run `sh install.sh`. To select a specific release, use `AGENT_MESH_INSTALL_VERSION=v0.6.0 sh install.sh`. This selects the published version even inside a checkout. For `--local` and plugin development, see [Contributing](../CONTRIBUTING.md#install-your-checkout).

1. Press Enter to install plugins for all detected providers, enter names such as `claude codex`, or enter `none`. If no provider is detected, setup skips plugins.
2. Choose `quick` to keep existing settings. New installations default to discovery in the same workspace, notifications to existing sessions and an on-demand daemon. Choose `advanced` to change these settings.
3. Check the paths, providers and settings. Type `yes` to apply. Pressing Enter here cancels.

For unattended setup, use `sh install.sh --yes` for quick setup with all detected plugins, or `sh install.sh --cli-only` to skip configuration and plugins. When piping into the shell, use `sh -s -- --yes` or `sh -s -- --cli-only`.

**From a local archive.** If downloads are restricted, transfer a verified `agent-mesh-<target>.tar.gz` for your OS and CPU. From the extracted directory, install the CLI and bundled plugins for all detected providers.

```sh
sh install-local.sh
```

To select providers, run `sh install-local.sh claude codex` instead. The default skips plugins when no provider is detected. Use `sh install-local.sh --cli-only` to skip plugins explicitly or when installing a v0.6.0 or v0.6.1 archive without providers.

### Provider marketplace

Use the same commands on Windows 10/11 x64, macOS and Linux. Use current providers with plugin hook support, including `commandWindows` for Codex. Agent Mesh uses PowerShell or `cmd.exe` on Windows and requires no Node.js, WSL or Git Bash. On Windows, check the [script policy](#windows-10--11-x64) first. This route requires public access to both the GitHub repo and the release pinned by the plugin. Run only the commands for your provider.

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

Enable the plugin, review hooks (use `/hooks` in Codex) and open a new session. The first approved `SessionStart` checks `%LOCALAPPDATA%\Programs\agent-mesh\agent-mesh.exe` on Windows or `~/.local/bin/agent-mesh` on Unix, then searches `PATH`. Only if missing does it download the pinned CLI and verify its SHA-256 and version. It leaves the user PATH unchanged, skips setup and installs no other plugins. If download fails, check connectivity and release availability and start a new session to retry. An existing CLI needs a [separate upgrade](./guides/upgrading.md).

### Check your shell path

If the CLI is missing from your Windows PATH, add it to the current PowerShell session.

```powershell
$env:Path = "$env:LOCALAPPDATA\Programs\agent-mesh;$env:Path"
```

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

To have a provider answer requests automatically, see [Managed agents](./guides/managed-agents.md).
