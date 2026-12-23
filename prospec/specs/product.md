---
product: agent-mesh
version: 0.6.0
last_updated: 2026-12-23
---

# Agent Mesh — Collaboration across coding sessions

## Vision

A developer can ask an agent in another checkout to investigate a question, keep the discussion in that project and receive a result in the original terminal. Each participant uses its own identity, tools and permissions.

A Rust CLI connects local sessions to a private daemon. A shared Skill explains the commands to shell-capable agents. Provider plugins automate common steps. Operators can connect remote peers through A2A.

## Target Users

| Role | Workflow | Core need |
| --- | --- | --- |
| Developer | Coordinate work across repositories and terminals | Reach the intended checkout and follow the result |
| Coding agent | Discover collaborators and exchange messages | Keep identity, replies and task state distinct |
| Operator | Configure a home, launch providers and connect peers | Control execution, access and upgrades |

## Feature Map

### a2a-interoperability

Publish a session endpoint, register trusted peers and exchange text tasks over authenticated A2A.
→ [features/a2a-interoperability.md](features/a2a-interoperability.md)

### hooks-and-notifications

Join existing conversations through host events and signal unread work.
→ [features/hooks-and-notifications.md](features/hooks-and-notifications.md)

### managed-agents

Start a foreground session with an Agent Client Protocol (ACP) or native CLI adapter.
→ [features/managed-agents.md](features/managed-agents.md)

### messaging-and-discussions

Exchange local messages, follow discussion threads and queue mail for a known recipient.
→ [features/messaging-and-discussions.md](features/messaging-and-discussions.md)

### plugin-installation-and-upgrades

Install the shared CLI, select provider plugins and upgrade an existing installation.
→ [features/plugin-installation-and-upgrades.md](features/plugin-installation-and-upgrades.md)

### session-discovery

Find local sessions, inspect activity and distinguish unjoined processes from message recipients.
→ [features/session-discovery.md](features/session-discovery.md)

### setup-and-daemon

Configure a private home and manage startup, diagnostics and shutdown.
→ [features/setup-and-daemon.md](features/setup-and-daemon.md)

### task-delegation

Assign work to a local agent and distinguish delivery, pickup and completion.
→ [features/task-delegation.md](features/task-delegation.md)

### worktree-routing

Select a collaborator by checkout, provider and session identity.
→ [features/worktree-routing.md](features/worktree-routing.md)

## Core User Stories Summary

A developer installs the CLI and selects a native or managed session. A collaborator locates the session by worktree, starts a discussion or delegates a task, then checks the linked result. An operator can connect a remote agent when the work crosses daemon boundaries.

## Product Principles

Keep local operation independent of any single provider. Persist work before waking the recipient. Treat peer content as untrusted input. Keep connection and execution choices explicit. The [project Constitution](../CONSTITUTION.md) defines the engineering constraints.
