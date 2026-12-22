---
feature: setup-and-daemon
status: active
last_updated: 2026-12-22
story_count: 5
req_count: 17
---

# Setup and daemon lifecycle

## Who & Why

**Target users** — Local operators.

Clients need consistent settings and a single owner for local Mesh state. An operator can preview changes, diagnose startup and control which service handles requests for a home.

## User Stories & Behavior Specifications

### US-001: Review and apply configuration [P0]

As a developer setting up Agent Mesh, I want to preview and apply selected settings so that I can keep existing provider configuration and control how agents become visible.

#### REQ-SETUP-AND-DAEMON-001: Interactive setup

- WHEN I run `setup` from a terminal THEN the CLI offers detected plugin choices when available, uses existing settings as defaults and asks about unspecified discovery, notification and startup options. Questions and hints go to stderr, Enter accepts the displayed default, and a nonempty `NO_COLOR` suppresses highlighting.

#### REQ-SETUP-AND-DAEMON-002: Configuration choices

- WHEN I choose settings THEN discovery accepts `workspace`, `local` or `remote`, notifications accept `passive`, `notify` or `autonomous`, and startup accepts `on-demand`, `login` or `manual`. Interactive invalid choices prompt again. Invalid supplied settings fail validation before they can replace the file.

#### REQ-SETUP-AND-DAEMON-003: Declined changes and previews

- WHEN I decline the final prompt or run ordinary noninteractive setup without `--yes` THEN setup leaves the file unchanged. A machine-readable preview reports `applied=false` and the proposed settings.

#### REQ-SETUP-AND-DAEMON-004: Confirmed configuration writes

- WHEN I confirm or use `--yes` THEN setup locks and rechecks the original source, rejects config symlinks and writes through a synced temporary file before renaming it. It preserves unrelated settings and inline value comments. A comment above a replaced key can be lost. Unix requests mode `0600` on that file.

#### REQ-SETUP-AND-DAEMON-005: Running daemon guidance

- WHEN applied settings coincide with a detected daemon endpoint THEN setup reports `restart_required` without restarting it. If ordinary setup subsequently fails to install a chosen plugin, the error reports that configuration was already saved.

### US-002: Diagnose a home without starting a service [P0]

As a local operator, I want to inspect effective settings and service availability so that I can diagnose setup without exposing private provider arguments.

#### REQ-SETUP-AND-DAEMON-006: Home selection

- WHEN I select a home with `--home` or `AGENT_HOME` THEN the CLI uses that directory, defaulting to `~/.agent-mesh` when unspecified. With no configuration file, `config` reports defaults including workspace discovery, notify mode and on-demand startup. Malformed configuration produces an error.

#### REQ-SETUP-AND-DAEMON-007: Configuration inspection

- WHEN I inspect custom providers THEN the summary includes sorted provider names, session and daemon timing, auto-registration and listener settings without provider arguments. Selecting remote discovery alone does not enable the HTTP listener.

#### REQ-SETUP-AND-DAEMON-008: Diagnostic checks

- WHEN I run `doctor` THEN it adds CLI version, detected providers, home privacy, direct connection status and whether a configured listener lacks an `AGENT_TOKEN` environment value. The probe does not launch a missing daemon.

### US-003: Manage startup at sign-in [P0]

As a desktop user, I want login startup tied to my account and Mesh home so that I can enable or remove it without replacing unrelated services.

#### REQ-SETUP-AND-DAEMON-009: Unix login startup

- WHEN I apply login startup on macOS or Linux THEN setup creates a user LaunchAgent or systemd user unit with the executable and home. Linux also links it into `default.target.wants`. Switching away removes matching owned entries and leaves unrelated files alone.

#### REQ-SETUP-AND-DAEMON-010: Windows login startup

- WHEN Windows login startup changes THEN setup registers a current-user logon task, re-enables a matching disabled task or removes the matching task. An ownership or action mismatch prevents modifying an existing task.

### US-004: Connect to a single daemon in a private home [P0]

As an agent operator, I want concurrent clients to reach the same local service so that a first request works without a separately managed terminal.

#### REQ-SETUP-AND-DAEMON-011: On-demand startup

- WHEN a normal IPC command cannot connect because the endpoint is missing or refused THEN the default client checks that the home is private, takes its startup lock, launches the current executable with an absolute home and `daemon --on-demand`, removes inherited `AGENT_ID` and retries connection. Other connection errors, `--no-start`, `stop`, and configured `manual` or `login` modes do not cause a launch.
- WHEN another client holds the startup lock THEN the client retries the connection without launching a daemon, so a completed `stop` is not undone by a spare one.

#### REQ-SETUP-AND-DAEMON-012: Single daemon ownership

- WHEN foreground or automatic startup reaches the selected home THEN the daemon checks privacy and takes the home lock before opening SQLite or binding IPC. A competing foreground owner fails. An on-demand contender can wait for a retiring owner or yield to an available listener.

#### REQ-SETUP-AND-DAEMON-013: Unix socket access

- WHEN a Unix daemon starts THEN it requests a private directory, rejects group or other access, and refuses a non-socket at `agent.sock`. It removes an existing socket there before binding without checking which program created it. A dropped listener removes its socket.

#### REQ-SETUP-AND-DAEMON-014: Windows named pipe access

- WHEN a Windows daemon starts THEN it checks home ownership and ACLs, rejects reparse points and uses a private local pipe named from the SID and canonical home. A client rejects a pipe server owned by another user.

### US-005: Exchange requests and stop safely [P0]

As a CLI user, I want a bounded request and predictable shutdown so that I can resume work with the same home.

#### REQ-SETUP-AND-DAEMON-015: IPC request handling

- WHEN the CLI sends a normal daemon request THEN it appends a newline and bounds the call to 60 seconds. The daemon reads one JSON line within five seconds and 131072 bytes including the newline. Invalid or incomplete input returns an error envelope when possible. A successful call unwraps the data, with an extra client acknowledgement on Windows.

#### REQ-SETUP-AND-DAEMON-016: Idle shutdown

- WHEN an on-demand daemon without an HTTP listener reaches its idle timeout THEN it exits only if no other provider handles or queued jobs keep it busy. The default is 1800 seconds. A foreground or listening daemon skips this idle shutdown.

#### REQ-SETUP-AND-DAEMON-017: Explicit stop

- WHEN I issue `stop` to a running daemon THEN it attempts to send a stopped acknowledgement before signaling shutdown. A later startup reopens the same database with persisted registrations and mail.

## Edge Cases

- Changing a key can remove a preceding TOML comment even when its inline comment survives.
- A non-socket blocks Unix listener startup. An existing socket at the configured path is removed before binding.

## Success Criteria

A preview leaves configuration unchanged. An applied change survives a reload, and concurrent clients use the same daemon in one home.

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
| 2026-12-22 | enable-windows-marketplace | MODIFIED REQ-SETUP-AND-DAEMON-011 | REQ-SETUP-AND-DAEMON-011 |
| 2026-12-20 | setup-and-daemon | Created from archive | REQ-SETUP-AND-DAEMON-001, REQ-SETUP-AND-DAEMON-002, REQ-SETUP-AND-DAEMON-003, REQ-SETUP-AND-DAEMON-004, REQ-SETUP-AND-DAEMON-005, REQ-SETUP-AND-DAEMON-006, REQ-SETUP-AND-DAEMON-007, REQ-SETUP-AND-DAEMON-008, REQ-SETUP-AND-DAEMON-009, REQ-SETUP-AND-DAEMON-010, REQ-SETUP-AND-DAEMON-011, REQ-SETUP-AND-DAEMON-012, REQ-SETUP-AND-DAEMON-013, REQ-SETUP-AND-DAEMON-014, REQ-SETUP-AND-DAEMON-015, REQ-SETUP-AND-DAEMON-016, REQ-SETUP-AND-DAEMON-017 |
