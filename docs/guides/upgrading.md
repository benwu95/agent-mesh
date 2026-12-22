# Upgrade or remove Agent Mesh
[繁體中文](./upgrading.zh-TW.md) • [Documentation](../README.md)

Installers starting with 0.5.1 can upgrade Agent Mesh 0.4.0 or later in place. Use the original installation source. For a first installation, see [Getting Started](../getting-started.md).

## 1. Protect the current installation

1. Run `agent-mesh doctor` and `agent-mesh config`. Note the version, config path and startup mode. Record any custom daemon arguments and environment settings.
2. Wait for active tasks to finish and close the providers. If `daemon_running` is true, run `agent-mesh stop` for this `AGENT_HOME`. On Windows a running process can prevent executable replacement.
3. Back up the CLI, the registered marketplace source and the entire private `AGENT_HOME` (default `~/.agent-mesh`, or `%USERPROFILE%\.agent-mesh` on Windows). Keep the backup private. SQLite stores message history in plain text.

## 2. Use the same source

Update all providers sharing a local source together. For archives, [verify the checksum](../getting-started.md) and extract each new version into an empty directory.

| Original source | Where to run the upgrade | Command |
| --- | --- | --- |
| macOS / Linux source build | Updated checkout | `sh install.sh --local` |
| macOS / Linux GitHub Release | Download [install.sh](https://raw.githubusercontent.com/benwu95/agent-mesh/main/install.sh) and run it from its directory | `sh install.sh` |
| macOS / Linux archive | Extracted tarball | `sh install-local.sh` |
| Windows online installer | Review the updated [install.ps1](https://raw.githubusercontent.com/benwu95/agent-mesh/main/install.ps1) and use PowerShell | `.\install.ps1` |
| Windows x64 ZIP | Extracted ZIP in PowerShell | `.\install-local.ps1` |

In the interactive installer, select the existing providers, choose `quick` to keep settings and confirm with `yes`. With `install-local.sh`, append provider names to limit installation. If Windows blocks a script, check the [script policy](../getting-started.md#windows-10--11-x64). To update only the shared executable, append `--cli-only` on Unix or `-CliOnly` on Windows.

### GitHub marketplace on Windows

Download and review [install.ps1](https://raw.githubusercontent.com/benwu95/agent-mesh/main/install.ps1). Check the [script policy](../getting-started.md#windows-10--11-x64), then run `.\install.ps1 -CliOnly` to upgrade the shared CLI while keeping the GitHub source. Run only the commands for your installed providers and review changed hooks after restarting.

```powershell
claude plugin marketplace update agent-mesh
claude plugin update agent-mesh@agent-mesh --scope user

codex plugin marketplace upgrade agent-mesh
codex plugin add agent-mesh@agent-mesh

agy plugin install https://github.com/benwu95/agent-mesh
```

### GitHub marketplace on macOS or Linux

The plugin launcher reuses an existing CLI. Update the CLI first from the latest release, then update only the providers you use. Remove unused names from the command.

```sh
curl -fsSL https://raw.githubusercontent.com/benwu95/agent-mesh/main/install.sh | sh -s -- --cli-only
agent-mesh install claude codex agy --yes
```

Without `--yes`, `install` and `uninstall` preview commands. With `--yes`, the installer checks existing Claude Code and Codex registrations and chooses the appropriate update commands. Claude Code updates its marketplace and user plugin, Codex refreshes the Git snapshot and adds the plugin, and agy runs its native install command.

### Local marketplace paths

Bundled plugins use `~/.local/share/agent-mesh/marketplace` on Unix and `%LOCALAPPDATA%\Programs\agent-mesh\marketplace` on Windows. Since 0.5.2, the installer migrates matching user registrations for selected Claude Code and Codex installations from `plugin-<version>` under the same parent. It verifies the new paths before cleanup.

Cleanup of old `plugin-<version>` directories keeps referenced directories, modified or unrecognized packages, symlinks and provider caches. If a checked settings file is unreadable or invalid, the upgrade stays installed and cleanup warns without deleting old directories. For a bundled Codex plugin, the installer skips reinstalling when the source and cached contents match the incoming package and the expected version is installed and enabled. Review changed hooks yourself.

For a **custom** local marketplace, update your clean plugin directory and point to its original path with `agent-mesh install claude codex --source PATH --yes`. To prepare a new Unix package for comparison, run `sh scripts/package.sh` in the updated checkout with `target/agent-mesh-plugin` absent. Keep the registered source available. A checkout containing `.git`, `.tasks` or `target` is rejected. Windows requires the plugin directory from the ZIP.

## 3. Restart and verify

The next connection starts an on-demand daemon. For manual startup, run `agent-mesh daemon` with the original arguments and environment in a separate terminal. Login startup takes effect at the next sign-in. You can run the daemon in the foreground until then. Follow the same restart procedure when `setup` reports `restart_required`.

Check the installed plugin versions with the commands for your providers.

```sh
claude plugin list --json
codex plugin list
agy plugin list --json
```

Reopen the providers, review hook permissions (`/hooks` in Codex) and resume each conversation in its original workspace. Check the CLI version, session IDs and inbox. Replace `ID` with your assigned identity.

```sh
agent-mesh --version
agent-mesh list --all
agent-mesh --as ID inbox --peek
```

Sessions from 0.4.0 lack a process start time. Rejoin or trigger a start or prompt hook to refresh the binding. Offline history stays offline. Update older scripts and copied Skills to use `agent-mesh`. There is no `agent` alias.

## If an upgrade fails

If the marketplace name points to a different source, inspect the relevant registration and retry with that source.

```sh
claude plugin marketplace list --json
codex plugin marketplace list --json
```

If a provider update fails during a bundled installation, the installer attempts to restore the local source and registrations before replacing the CLI. A provider that updated successfully may retain its new cache. Correct the reported error, retry the same command and verify each version.

To roll back, stop the daemon, preserve the current data and settings, then restore the backed-up CLI and matching marketplace source. The bundled installer refuses to downgrade a newer local marketplace. If you need the previous data, inspect the backup under a separate private `AGENT_HOME` before switching. Never overwrite a live SQLite database.

## Remove plugins or the CLI

Preview removal for the providers you use, then apply it. The shared CLI, configuration and SQLite inbox remain in place.

```sh
agent-mesh uninstall claude codex agy
agent-mesh uninstall claude codex agy --yes
```

To remove the CLI too, wait for active tasks to finish and close the providers. If you enabled login startup, first run `agent-mesh setup --startup on-demand --yes` with the same executable to remove the login entry. Stop any running daemon with `agent-mesh stop`. Remove only the executable you installed (`~/.local/bin/agent-mesh` or `%LOCALAPPDATA%\Programs\agent-mesh\agent-mesh.exe` for the bundled installers). Keep the data directory and any marketplace source still in use.
