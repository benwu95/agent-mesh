# Distribution
> Build release archives, install the CLI and upgrade provider plugins in place.

<!-- prospec:module-readme-format 2026-09-01 -->
<!-- prospec:auto-start -->
## Key Files
| File | Purpose |
|------|---------|
| `install.sh` | Stage a verified release or explicit local build on Unix. |
| `install.ps1` | Verify the online Windows ZIP. Plugin bootstrap installs only the EXE from the pinned ZIP. |
| `bin/agent-mesh`, `bin/agent-mesh.ps1` | Reuse the shared CLI or bootstrap it only on session start. |
| `bin/claude.ps1`, `bin/agent-mesh.cmd` | Bridge Claude and agy shell differences. Codex has a native Windows override. |
| `scripts/doc-pages.txt` | List reader pages without extensions. Both packagers include the English and Traditional Chinese files. |
| `scripts/package.sh` | Copy the Unix plugin file list into a new directory. |
| `scripts/bundle.sh` | Build and check the native Unix archive. |
| `scripts/package-windows.ps1` | Rewrite hook commands and assemble the Windows ZIP. |
| `src/installer.rs` | Stage and replace the user binary. |
| `src/integrations.rs` | Detect native CLIs and run provider commands. |
| `src/marketplace.rs` | Lock, stage and publish the local marketplace. |
| `src/migration.rs` | Migrate registrations and identify old packages. |
| `.github/workflows/ci.yml` | Test all five native targets for PRs, main and the release workflow. Bound the Windows installer step separately. |
| `.github/workflows/release.yml` | Reuse CI and publish verified artifacts on version tags. |

## Public API
- `.\install.ps1 [-CliOnly] [-SessionPathOnly]` uses the same archive installer as a manual Windows download. Default archive installs skip plugins when no provider is detected. The online script uses the verified CLI to detect providers for older ZIPs. Repository bootstrap leaves PATH unchanged.
- `sh install.sh [--local] [--yes | --cli-only]` selects the source and setup mode independently.
- `integrations::run(install, all, providers, yes, source)` previews or executes plugin changes.
- `integrations::bundle(all, providers, source)` installs from a staged package into the stable marketplace.
- `login::configure(enable, home, exe)` manages platform login startup.

## Dependencies
**Depends on:** Cargo, GitHub Releases and the selected provider CLIs. No internal modules.

**Used by:** [CLI and daemon](../cli-daemon/README.md), [runtime](../runtime/README.md) and [tests](../tests/README.md).

## Modification Guide
1. For a release, follow `RELEASE.md`. Align Cargo files, the three plugin manifests, installer version and test fixtures. Check both archive formats.
2. Check hook events in `integrations/claude.json`, `integrations/codex.json` or `hooks.json`. Preserve Claude project variables and stdin through launchers. Check Windows conversion and both package lists for new assets.
3. For upgrade changes, trace `integrations::execute` through publication and migration. Exercise direct upgrades with `tests/upgrade.sh`. Keep user instructions in both languages under `docs/guides/upgrading*.md`.
4. For Codex reinstall decisions, check both `migration::same_package` and `codex_current` in `src/integrations.rs`. Exercise an unchanged package and a missing cache separately.

## Ripple Effects
The CLI embeds `skills/agent-communication/SKILL.md`. Both packaging paths compare it with the shipped file. Distinguish local tasks under native permissions from managed edits through `start --access workspace-write`.

## Pitfalls
- ConfigReferences checks raw settings and every decoded JSON or TOML key and string before deleting any legacy tree. A malformed file defers cleanup after publication.
- Keep the registered path stable at `marketplace/`. Preserve referenced or modified legacy trees and provider caches.
- Without `--local`, resolve the latest tag once or use `AGENT_MESH_INSTALL_VERSION`. Plugin bootstrap always uses its bundled version.
<!-- prospec:auto-end -->
<!-- prospec:user-start -->
<!-- prospec:user-end -->
