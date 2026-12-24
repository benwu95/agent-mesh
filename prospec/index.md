# AI Knowledge Index

> This file is the entry point for AI assistants, located at `prospec/index.md`.
> Read this first, then load specific module READMEs or load-on-demand conventions as needed.

<!-- prospec:auto-start -->
## Conventions

**Core Conventions (L1)**
These files are NOT auto-loaded. The AI MUST actively read them at the start of a task if not already in context:
- `prospec/ai-knowledge/_conventions.md`
- `prospec/ai-knowledge/_diagram-conventions.md`
- `prospec/ai-knowledge/_glossary.md`

**Load-on-Demand Conventions**
Load these specific convention files only when their topics are relevant to the task:
- `prospec/ai-knowledge/_lessons-ledger.md`
- `prospec/ai-knowledge/_module-readme-conventions.md`
- `prospec/ai-knowledge/_status-lifecycle.md`

## Modules

### Application

| Module | Keywords | Aliases | Status | Description | Rationale | Depends On |
| --- | --- | --- | --- | --- | --- | --- |
| **cli-daemon** | cli.rs, dispatch, IPC, AGENT_HOME, --supervisor, setup, doctor | on-demand startup, named pipe, shell functions | Active | Parses commands, manages setup and dispatches IPC requests. | One process owns the listener and background jobs for each home. | sessions, networking, runtime, distribution |
| **sessions** | Store, schema.sql, timeline.rs, question.rs, presence, processes, --repo, inbox | worktree routing, mailbox, delegation, shared task, audience, supervisor, review decision, work list, question, respondent, heartbeat | Active | Stores profiles, messages, tasks and host presence in SQLite. | Local and remote requests share transactional routing rules. | — |
| **networking** | A2A, AgentCard, JSON-RPC, AGENT_TOKEN, checked_url | peer discovery, remote tasks, bearer token | Active | Serves A2A cards and RPCs and contacts remote peers. | Protocol translation and HTTP policy belong at the network boundary. | sessions |
| **runtime** | ACP, Providers, wake, hooks, skills, --headless, config.toml | managed agent, native adapter, webhook, tmux, agy wait | Active | Runs providers, handles hooks and delivers wake notifications. | Each provider has its own launch and session protocol. | sessions, networking, distribution |

### Delivery

| Module | Keywords | Aliases | Status | Description | Rationale | Depends On |
| --- | --- | --- | --- | --- | --- | --- |
| **distribution** | install.sh, install.ps1, marketplace, migration, plugin.json, agent-communication | bundle, upgrade, login startup, release | Active | Builds releases and installs the CLI and provider plugins. | Upgrades must preserve user settings and marketplace registrations. | — |
| **tests** | cargo test, managed.rs, setup.sh, upgrade.sh, demo.sh | integration tests, smoke checks, fixtures | Active | Exercises the binary, provider adapters and installers. | Process boundaries require isolated homes and external fixtures. | cli-daemon, sessions, networking, runtime, distribution |

_Table format: Module | Keywords | Aliases | Status | Description | Rationale | Depends On_

_Optional grouping: when modules have categories and fall into ≥2 primary domain categories, they are automatically grouped under `### {Category}` sub-headings (each sub-table reuses the columns above; a module appears under its primary category only). Projects without categories keep one flat table._
<!-- prospec:auto-end -->

## Project Info

- **Project**: agent-mesh
- **Tech Stack**: rust
- **Knowledge Base**: `prospec/ai-knowledge`

<!-- prospec:user-start -->
<!-- Add custom project notes here. This section is preserved on regeneration. -->
<!-- prospec:user-end -->

## Progressive Knowledge Loading Strategy

Open the relevant guide under [CLI and Daemon](ai-knowledge/modules/cli-daemon/README.md), [Sessions](ai-knowledge/modules/sessions/README.md), [Networking](ai-knowledge/modules/networking/README.md), [Provider Runtime](ai-knowledge/modules/runtime/README.md), [Distribution](ai-knowledge/modules/distribution/README.md) or [Integration Tests](ai-knowledge/modules/tests/README.md).

| Layer | Files | When to Load | Token Budget |
|-------|-------|-------------|-------------|
| **L0** | `AGENTS.md` / `CLAUDE.md` | Every conversation (auto-injected via agent config) | Agent-injected — out of `knowledge-size` scope |
| **L1** | `prospec/index.md` + Core Conventions + Context-specific artifacts | At startup (acts as entry point and current task context) | ≤ 1800 tokens per file |
| **L2** | `prospec/ai-knowledge/modules/{name}/README.md` (plus linked sub-module and supplementary docs) | When Skill identifies related modules from L1 keywords | ≤ 1000 tokens per module file — module Markdown files, including linked documents; also ≤ 100 lines |
| **Spec** | `prospec/specs/features/**/*.md` + `prospec/specs/product.md` | When Skill identifies related features | ≤ 5000 tokens per spec file — a slice under `features/{feature}/` is measured alike |
| **Demand** | Demand Conventions (lessons ledger, playbook, …) | When their topic is relevant — read in slices, never whole | ≤ 10000 tokens per file |
| **Skill** | `SKILL.md` | On workflow entry | ≤ 12500 tokens per file |
| **Reference** | Skill reference documents | At the phase that requests them | ≤ 4000 tokens per file |
| **L3** | Source code files | When Agent needs implementation details | No limit (read on demand) |

> `prospec check` reports `knowledge-size` for the token and line limits above. Project budgets use `.prospec.yaml` `knowledge.token_budget` defaults when unset. Prospec 2.14.1 supplies the skill and reference limits. Warnings start at 85%. With `knowledge.size_ratchet` enabled, growing over-budget L1 and L2 files fail. L0 is outside this check.

**Principles:**
1. L0 answers "how to use skills" — L1 answers "where to look" and "what to do" — L2 answers "what it does" (Feature Spec) and "how to modify" (Module README) — L3 answers "how to write"
2. Each layer must NOT duplicate information available in a lower layer
3. Use README.md as the module knowledge entry point, linking sub-module and supplementary docs.
4. Sub-modules are an L2 sub-layer reached via the README's `## Sub-Modules` links — never listed in `prospec/index.md`
