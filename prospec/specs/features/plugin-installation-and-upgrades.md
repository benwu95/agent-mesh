---
feature: plugin-installation-and-upgrades
status: active
last_updated: 2026-12-22
story_count: 7
req_count: 28
---

# Plugin installation and upgrades

## Who & Why

**Target users** — Developers, plugin users and release maintainers.

Provider installations share a CLI but have different registration and packaging requirements. A user can choose a local build or release and update an existing marketplace without routinely reinstalling it.

## User Stories & Behavior Specifications

### US-001: Choose a release download or a source build [P0]

As a macOS or Linux developer, I want to select the install source separately from the components so that I can use a published release or test a checkout before release. On Windows x64, I want to install the published release from a PowerShell prompt.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-001: Release artifact selection

- WHEN I run `install.sh` without `--local` THEN the installer selects an arm64 or x86_64 Darwin or Linux GNU release asset even in a checkout. It downloads the tarball and extracts only the CLI for `--cli-only`. Unsupported platforms, conflicting modes, relative home paths and linked CLI destinations fail early.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-002: Download integrity checks

- WHEN a release download fails, is empty, lacks exactly one matching checksum, has a mismatched digest or reports a different CLI version THEN the installer stops before replacing the CLI. A download error reports the URL and status without falling back to compilation.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-003: Local source builds

- WHEN I specify `--local` THEN the installer checks for the source checkout and Cargo, runs a locked release build, stages the binary and includes the plugin file list unless CLI-only. A failed build leaves the previous CLI in place.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-028: Online PowerShell installer

The online Windows x64 installer supports piping the script from Invoke-RestMethod to Invoke-Expression without a checkout.

- WHEN invoked with defaults, THEN it resolves the latest GitHub release once, verifies the matching ZIP and binary version and uses the Windows archive installer to install the CLI, update PATH and install detected plugins.
- WHEN AGENT_MESH_INSTALL_VERSION specifies a version, THEN downloads use that tag and -CliOnly skips all provider registration when requested.
- WHEN the target or version is invalid, the download fails, a matching checksum is absent or duplicated, or the digest or binary version differs, THEN installation fails before activating files or changing provider settings.
- WHEN the Unix installer or a downloaded archive is used instead, THEN their supported launchers and installation modes remain available.

### US-002: Choose how much to install [P0]

As a first-time user, I want to review detected integrations or select a batch mode so that I can install just the components I use.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-004: Interactive component selection

- WHEN I run the default installer THEN it requires terminal input or an accessible controlling terminal. The staged CLI offers detected plugins, all by default, none or selected names. With no supported host it skips plugins. Quick setup retains current settings or uses defaults. Advanced setup exposes settings before confirmation.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-005: Unattended installation

- WHEN I supply `--yes` THEN installer setup takes defaults without questions. After acceptance the installer applies selected plugins before switching the staged CLI into `~/.local/bin` and prints restart and permission guidance for the selected clients.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-006: CLI-only installation

- WHEN I explicitly choose `--cli-only` outside bootstrap THEN the installer moves the verified staged executable into place without invoking setup or provider commands.

### US-003: Use an installed plugin or the standalone Skill [P0]

As an agent user, I want the plugin to find the shared executable so that I can start a session without a separate setup wizard.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-007: Unix launcher resolution

- WHEN a Unix plugin launcher runs THEN it prefers the executable in the user's local bin directory, then searches absolute PATH entries while skipping itself and matching launcher copies on PATH. It forwards the original arguments.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-008: Startup bootstrap

- WHEN a Claude, Codex or agy start hook finds no CLI through the Unix launcher THEN that launcher invokes the noninteractive CLI-only downloader with isolated stdin and sends its output to stderr. It then passes the original hook input to the CLI. Bootstrap limits each download to 22 seconds without retries and preserves a concurrently installed executable.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-009: Missing CLI outside startup

- WHEN the Unix launcher cannot find the CLI during another hook or a monitor invocation THEN it returns an empty JSON object for that hook or exits silently for the monitor. Neither path starts a download. Packaged Windows hooks call the executable directly.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-010: Standalone Skill output

- WHEN I invoke `skill` on the native CLI THEN it prints the embedded `agent-communication` document as text or a JSON string before resolving a home or connecting to the daemon.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-027: Windows repository plugin first use

Repository plugins support native Windows 10/11 x64 without requiring Node.js, WSL or Git Bash for Agent Mesh.

- WHEN Claude Code, Codex or agy runs an approved start with an identity and no CLI, THEN the plugin downloads only its pinned Windows release ZIP, verifies the unique matching SHA-256 and the binary version, installs only the CLI from it and forwards the original event for registration without setup, other provider installs or persistent PATH changes.
- WHEN the default user installation or an executable on PATH exists, THEN the launcher prefers them in that order without downloading or replacing them.
- WHEN the CLI is absent outside startup, THEN hooks emit an empty JSON object and monitors exit silently without downloading.
- WHEN the download or verification fails, THEN no unverified CLI becomes active and a later approved start can retry.
- WHEN providers start concurrently, THEN a completed installation is preserved and both sessions use the shared CLI.

### US-004: Install a downloaded archive [P0]

As an operator with an extracted release, I want to install a checked binary and its bundled integrations so that I can use native host commands without building Rust locally.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-011: Unix archive installation

- WHEN I run the Unix archive installer THEN it verifies the enclosed checksum file and invokes `install-bundle` for all detected clients by default or forwards my explicit selection.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-012: Windows archive installation

- WHEN I run the Windows archive installer THEN it requires Windows and an absolute local app directory, verifies the EXE checksum and version format, and selects all clients unless `-CliOnly` is supplied. After successful installation it adds the install directory to the process PATH and, unless `-SessionPathOnly` was requested, the user's registry PATH if absent.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-013: Archive validation

- WHEN the archive installer encounters an existing destination THEN it rejects symlinks and requires both the embedded Skill marker and matching binary prefix before overwriting an existing file. It stages a copy, applies selected plugins first and reports a replacement failure if the final rename fails. This marker check applies to `install-bundle`.

### US-005: Preview, apply or remove provider integrations [P0]

As a user of multiple provider CLIs, I want to control each native installation so that I can update or remove plugins without losing Mesh state.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-014: Provider change preview

- WHEN I invoke `install` or `uninstall` THEN I select either `--all` or a nonempty list of available, distinct names among Claude Code, Codex and agy. Invalid selections fail before provider invocation. Without `--yes` the CLI lists proposed commands and reports `applied=false` without consulting native registration inventories.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-015: Explicit source validation

- WHEN I supply `--source` THEN it must resolve to a local directory without a top-level `.git`, `.tasks` or `target`. Windows rejects the Unix launcher and defaults to the bundled marketplace. Unix defaults to the project GitHub source. Paths are passed as single arguments.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-016: Fresh provider registration

- WHEN I apply a fresh install THEN Claude installs from its marketplace, Codex adds the marketplace then plugin, and agy installs from the selected source. Child commands receive no stdin or `AGENT_` variables. A failed command in the execution loop stops the sequence and reports the completed command count. An earlier inventory failure can stop planning without that count.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-017: In-place marketplace updates

- WHEN I update an existing Claude or Codex registration THEN duplicate and unrelated sources are rejected. Claude refreshes its marketplace and updates or installs the user plugin. Codex upgrades a Git marketplace before adding the plugin and omits the Git upgrade for local sources. agy reuses native installation.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-018: Provider removal

- WHEN I apply removal THEN the CLI calls the selected providers' uninstall or remove commands, requesting data retention on Claude, while preserving the shared CLI, TOML and SQLite history.

### US-006: Upgrade local marketplaces without destructive reinstallation [P0]

As an existing plugin user, I want repeat installs to reuse unchanged files so that my provider registrations and approved Codex hooks remain undisturbed when content matches.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-019: Bundled plugin publication

- WHEN publishing a bundled plugin THEN an upgrade lock protects the stable `marketplace` directory. The publisher rejects a linked target or unexpected existing files. Its CLI version and downgrade checks read the Claude manifest, including for a Codex-only install. It preserves the target when package fingerprints match.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-020: Legacy marketplace migration

- WHEN a selected Claude or Codex registration points to a supported legacy directory under the install root THEN migration checks its version and plans matching user path edits. It rechecks each file before saving and verifies the resulting native registration against the stable path before committing.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-021: Unchanged installation

- WHEN the stable source and versioned Codex cache both match the incoming package and the plugin is enabled at the current version THEN bundled installation skips Codex reinstall. Missing cache files or changed content at the same version invalidate this shortcut. Installer setup with Codex selected directs users to review changes in `/hooks`. Direct `install-bundle` runs omit that reminder.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-022: Publication failure recovery

- WHEN bundled installation fails during native commands or path verification THEN uncommitted migration edits and marketplace publication attempt restoration. Failures to restore are reported. External commands already completed may have their own side effects.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-023: Post-publication cleanup

- WHEN publication commits THEN cleanup removes a legacy directory only if its fingerprint matches the current package or a known release and its name is absent from both raw text and decoded keys and string values of all checked JSON and TOML settings. Missing files are skipped. Any unreadable or malformed checked file stops cleanup before any deletion. Linked or unverified copies are retained. Cleanup failures warn after publication without exposing settings contents.

### US-007: Obtain matching native packages [P0]

As a release maintainer, I want the shipped CLI, Skill and provider manifests checked together so that users receive compatible artifacts for their platform.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-024: Unix release packaging

- WHEN Unix packaging runs THEN it remaps build paths, refuses a CLI containing the checked home or checkout prefixes, compares the embedded Skill to the staged copy and checks installer and plugin versions. The archive contains the CLI, checksum, selected plugin files and installer with numeric owner metadata.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-025: Windows release packaging

- WHEN Windows packaging runs THEN the script checks manifest versions, transforms hooks into native commands, compares the shared Skill with CLI output and includes a checksum and installer in the ZIP. Cross-build mode additionally checks the target EXE for its header, Skill and version.

#### REQ-PLUGIN-INSTALLATION-AND-UPGRADES-026: Tagged release checks

- WHEN a version tag push passes both native jobs and tag-to-CLI version checks THEN the publish job requires five archives from the platform artifacts, generates `SHA256SUMS` and invokes GitHub Release creation with tag verification. Pull requests and main branch checks alone do not publish.

## Edge Cases

- An escaped path in an earlier duplicate JSON member still protects the referenced package. A dangling settings link defers cleanup.

## Success Criteria

An invalid release checksum stops installation before replacement. Repeating an unchanged Codex installation with a matching cache and enabled plugin skips reinstall.

## Maintenance Rules

1. **Replace-in-Place**: MODIFIED User Stories and REQs directly replace existing versions
2. **Functional Grouping**: New requirements insert under the corresponding User Story
3. **No Inline Provenance**: Historical attribution only in Change History table
4. **Deprecation over Deletion**: Removed requirements move to Deprecated section

## Deprecated Requirements

_(None)_

## Change History

| Date | Change | Impact | Stories/REQs |
|------|--------|--------|-------------|
| 2026-12-22 | enable-windows-marketplace | ADDED REQ-PLUGIN-INSTALLATION-AND-UPGRADES-027; ADDED REQ-PLUGIN-INSTALLATION-AND-UPGRADES-028 | REQ-PLUGIN-INSTALLATION-AND-UPGRADES-027, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-028 |
| 2026-12-20 | fix-delivery-and-upgrade-guards | MODIFIED REQ-PLUGIN-INSTALLATION-AND-UPGRADES-023 | REQ-PLUGIN-INSTALLATION-AND-UPGRADES-023 |
| 2026-12-20 | plugin-installation-and-upgrades | Created from archive | REQ-PLUGIN-INSTALLATION-AND-UPGRADES-001, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-002, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-003, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-004, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-005, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-006, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-007, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-008, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-009, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-010, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-011, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-012, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-013, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-014, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-015, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-016, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-017, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-018, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-019, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-020, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-021, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-022, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-023, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-024, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-025, REQ-PLUGIN-INSTALLATION-AND-UPGRADES-026 |
