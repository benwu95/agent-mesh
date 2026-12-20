---
feature: worktree-routing
status: active
last_updated: 2026-12-20
story_count: 3
req_count: 8
---

# Git worktree routing

## Who & Why

**Target users** — Developers and agents working across checkouts.

Multiple sessions can use the same provider or repositories with the same directory name. Selecting a checkout and resolving a specific session keeps work with the intended project context.

## User Stories & Behavior Specifications

### US-001: Find the intended checkout [P0]

As a developer, I want to locate agents by checkout so that the recipient works in the requested project.

#### REQ-WORKTREE-ROUTING-001: Worktree identity at registration

- WHEN a session joins or registers in a subdirectory, THEN it retains the canonical launch directory and the nearest ancestor containing a Git directory or file as its worktree root. A missing root yields no repository match.

#### REQ-WORKTREE-ROUTING-002: Path and name selectors

- WHEN a selector contains a native path separator or equals `.` or `..`, THEN the CLI resolves it to the canonical worktree root or rejects the path. A bare name matches the exact root directory name. Scoped operations carry the `repo-` prefix so an unrecognized operation fails instead of silently widening delivery.

#### REQ-WORKTREE-ROUTING-003: Listing and inspecting matches

- WHEN `list --repo` names several worktrees, THEN it can show matches from each with their paths and apply an exact provider filter. Scoped inspection resolves one active local ID. Remote peers never enter either selection.

### US-002: Direct a request to one eligible session [P0]

As a sending agent, I want an unambiguous recipient so that a question, assignment or discussion cannot silently reach another checkout.

#### REQ-WORKTREE-ROUTING-004: Cross-worktree targeting

- WHEN `send`, `delegate` or `discuss` supplies a repository, THEN the daemon resolves the local target across workspace boundaries. A provider filter on these commands requires a repository. Without a repository, delivery requires an ID and enforces ordinary visibility.

#### REQ-WORKTREE-ROUTING-005: Ambiguous worktrees and sessions

- WHEN the eligible rows span different worktrees with the same name, THEN non-list selection rejects the name before provider filtering. Within a single worktree, automatic selection excludes the caller and requires one match. A pinned ID must also match the checkout and provider.

#### REQ-WORKTREE-ROUTING-006: Recipient checks before delivery

- WHEN the target is missing, ambiguous, outside the requested checkout or the sender itself, THEN the operation fails before inserting mail. On success, the selected ID receives the message and subsequent responses return to the sender.

### US-003: Address a previous participant deliberately [P0]

As a returning collaborator, I want to distinguish prior sessions from current recipients so that I can leave mail for a specific peer.

#### REQ-WORKTREE-ROUTING-007: Historical worktree identity

- WHEN a history listing uses `--repo`, THEN inactive rows use their saved repository root. Active rows resolve the workspace again and reject a conflicting stored root.

#### REQ-WORKTREE-ROUTING-008: Explicit inactive recipients

- WHEN only inactive sessions match, THEN automatic selection fails. With an explicit ID, the eligible mailbox joins the active candidate set and delivery rechecks the current workspace root, repository and provider. A historical listing alone cannot authorize delivery.

## Edge Cases

- Two checkouts can share a directory name. Supply the path to disambiguate the worktree before selecting a provider.
- An inactive session requires its explicit ID. An unmatched host process cannot receive work.

## Success Criteria

An unambiguous request reaches one matching local session. An unresolved or ambiguous target leaves the mailboxes unchanged.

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
| 2026-12-20 | worktree-routing | Created from archive | REQ-WORKTREE-ROUTING-001, REQ-WORKTREE-ROUTING-002, REQ-WORKTREE-ROUTING-003, REQ-WORKTREE-ROUTING-004, REQ-WORKTREE-ROUTING-005, REQ-WORKTREE-ROUTING-006, REQ-WORKTREE-ROUTING-007, REQ-WORKTREE-ROUTING-008 |
