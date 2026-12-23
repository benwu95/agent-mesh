<!-- prospec:auto-start -->
# agent-mesh

> AI-augmented project with Prospec Skills and structured AI Knowledge

## Tech Stack

- **Language**: rust
- **Package Manager**: cargo

## Language Policy

All generated documents — code, identifiers, technical terms, and git commit messages included — are written in English (see the Constitution's Language Policy rule).

## Core Resources

### Constitution
Project principles and constraints: [`prospec/CONSTITUTION.md`](prospec/CONSTITUTION.md)

### AI Knowledge Base
Module index and project structure (L1-L3 navigation): [`prospec/index.md`](prospec/index.md)

### Coding Conventions
Coding standards and best practices: [`prospec/ai-knowledge/_conventions.md`](prospec/ai-knowledge/_conventions.md)
Diagram conventions: [`prospec/ai-knowledge/_diagram-conventions.md`](prospec/ai-knowledge/_diagram-conventions.md)
Project glossary and domain terms: [`prospec/ai-knowledge/_glossary.md`](prospec/ai-knowledge/_glossary.md)

## Available Prospec Skills

Prospec Skills use bare `prospec-<name>` as their canonical identity. Use the host-specific guidance below only when you want to invoke a Skill explicitly; descriptions and trigger words continue to support implicit discovery.

## Invoking a Prospec Skill

| Host | Explicit invocation |
|------|---------------------|
| Codex | `$prospec-<name>` |
| GitHub Copilot | `/prospec-<name>` |
| Antigravity | Mention the bare Skill name or select it from the Skills browser. `prospec-<name>` |

This project ships with the following Prospec Skills:

### prospec-explore

Explore - Requirement exploration, problem investigation, and solution comparison partner — clarifies before a Story exists, not the Story writer itself.

**Type**: Lifecycle
**Triggers**: explore, compare, investigate, unsure, clarify

### prospec-new-story

New Story - Create change requests by guiding User Story and acceptance criteria definition — the SDD entry station, not a generic issue or ticket writer.

**Type**: Planning
**Triggers**: new feature, requirement, user story
**References**: `.agents/skills/prospec-new-story/references/`

### prospec-plan

Plan Implementation - Convert User Story into technical implementation plan (plan.md) and change specification (delta-spec.md) — the SDD plan station, not ad-hoc architecture discussion.

**Type**: Planning
**Triggers**: plan, architecture, technical plan
**References**: `.agents/skills/prospec-plan/references/`

### prospec-tasks

Break Down Tasks - Decompose implementation plan into an actionable task checklist (tasks.md) — the SDD station after plan, not a generic todo tool.

**Type**: Planning
**Triggers**: break down, task list, work items, how to split
**References**: `.agents/skills/prospec-tasks/references/`

### prospec-ff

Fast-Forward Planning - Generate complete planning artifacts in one pass (Story → Plan → Tasks) — for clear requirements, not exploration.

**Type**: Planning
**Triggers**: fast-forward, ff, all at once
**References**: `.agents/skills/prospec-ff/references/`

### prospec-implement

Implementation - Execute tasks from the task list, implementing features one by one — driven by tasks.md, not free-form coding without a task list.

**Type**: Execution
**Triggers**: implement, start coding, write code
**References**: `.agents/skills/prospec-implement/references/`

### prospec-review

Adversarial Code Review → Fix Loop - Audit the cumulative diff against the spec, resolve criticals and majors, and stop at the first clean full or focused round — between implement and verify, not ad-hoc PR review.

**Type**: Execution
**Triggers**: code review, adversarial review, find bugs
**References**: `.agents/skills/prospec-review/references/`

### prospec-verify

Verify Implementation - Run 5+1 dimension audit (tasks, spec compliance, constitution, knowledge-implementation consistency, tests, design conformance) and assign quality grade (S/A/B/C/D) — the SDD gate before archive, not a plain test run.

**Type**: Execution
**Triggers**: verify, audit, quality check
**References**: `.agents/skills/prospec-verify/references/`

### prospec-knowledge-generate

Generate AI Knowledge - Read raw-scan.md, analyze project structure, autonomously decide module boundaries, and produce Recipe-First module READMEs and index — first-time seeding, not the incremental update after a change.

**Type**: Lifecycle
**Triggers**: generate knowledge, analyze project, module split

### prospec-archive

Archive Changes - Archive completed changes, generate summary, sync requirements to feature specs, and gate archiving on Knowledge sync — the SDD terminal station, not git tagging or a release.

**Type**: Lifecycle
**Triggers**: archive, spec sync, finalize change
**References**: `.agents/skills/prospec-archive/references/`

### prospec-knowledge-update

Incremental Knowledge Update - Parse delta-spec.md to identify affected modules, scan source code, and update module README, index.md, and module-map.yaml incrementally — after a change, not the first-time knowledge scan.

**Type**: Lifecycle
**Triggers**: knowledge update, incremental update, sync knowledge, update docs

### prospec-backfill-spec

Backfill Spec - Reverse-extract a behavioral Feature Spec draft from existing brownfield code (source = code, not a design tool) for features/capabilities with no spec coverage. Records behavior, never intent; stages a draft for human verify-and-promote and never writes the trust zone.

**Type**: Lifecycle
**Triggers**: backfill spec, spec from code, brownfield, document existing code
**References**: `.agents/skills/prospec-backfill-spec/references/`

### prospec-promote-backfill

Promote Backfill - Formalize a reviewed backfill-draft.md into the backfill change scaffold (proposal.md + delta-spec.md + metadata.yaml with scale: backfill, status: implemented) so brownfield behavior can graduate through verify → archive. A light scale like quick — no hollow plan.md/tasks.md; the single, repeatable draft→scaffold step; never writes the trust zone — promotion only, not the draft extraction itself.

**Type**: Lifecycle
**Triggers**: promote backfill, formalize backfill, backfill to delta-spec, promote draft
**References**: `.agents/skills/prospec-promote-backfill/references/`

### prospec-learn

Feedback Promotion Pipeline - Collect session corrections, repeated verify FAILs and recurring review criticals into a version-controlled lessons ledger; score them with an explicit, reproducible rule (frequency + impact modules); and promote - only with explicit human approval - across three tiers (accumulating ledger -> team playbook -> Constitution rule) — a ledger for recurring lessons, not a one-off note taker.

**Type**: Lifecycle
**Triggers**: learn, promote lesson, playbook
**References**: `.agents/skills/prospec-learn/references/`


## Session Start

At the start of a session, run `prospec status` — it deterministically reports each in-progress
change's name, current node, suggested next step, and blocking gates (the executable copy of
`prospec/ai-knowledge/_status-lifecycle.md`). The prospec CLI (version ≥ 2.14.1)
is a required file for the prospec skills: when it is missing or too old, STOP and install/upgrade
the standalone executable before running any skill — never substitute manual steps.

## Working with This Project

**Constraint**: Follow the L0-L3 progressive loading model. Always read `prospec/index.md` (L1) first. Never load L2 (Module READMEs) or L3 (Source Code) proactively before identifying the required modules.

**Station Transition Protocol**: The SDD workflow advances through stations. On advancing to ANY new station — whether `prospec status` routed you there or you cascaded to it autonomously — run `prospec status` first: it names the station's canonical `prospec-<name>` Skill, its reference map, and the resolved skill file as a separate fallback. Load that station's instructions BEFORE taking any station action:

- Read the named station's `SKILL.md` — the fallback path under `.agents/skills/` — on every transition and re-entry.

Then read that station's references at the phases it names; loading a station never means its references arrived. If that read does not yield the station's instructions, STOP and name what is missing — never act on remembered rules, and never skip an entry gate or a receipt. Accumulated context is no substitute: a long session's diffs and logs dilute the initial instructions. A station boundary is a context boundary: the station starts from `prospec status` and the change's artifacts, and unless a cascade or the developer's request runs past the boundary, entering it in a new context is preferred — the `prospec status` `context:` line included; such a request decides only the context and never passes a station's human gate; after exploration, the next step stays in the same context, because exploration writes no artifact.

**Evidence Recording Order**: Recording evidence is the last mutation: every planned edit to the evidence snapshot's inputs lands before the final test record and review baseline; an edit afterward reopens them.

**Checkpoint Correction Capture Protocol**: At natural reflection points — at session end, or before archiving a change — review the developer corrections you received this session and record each *generalizable* one via `prospec learn upsert` (a cross-cutting architecture, type-contract, testing, or security rule — never a one-off mock or business-string tweak; the deciding heuristic lives in the `prospec-learn` Skill's promotion-format reference under `.agents/skills/`, which you read with your file-reading tool rather than guessing from memory), naming its modules from `prospec/ai-knowledge/module-map.yaml` and terms from `prospec/ai-knowledge/_glossary.md`, with the `description` in the language the correction was given. Stay silent — do not interrupt the conversation or ask a blocking question — and surface a single line only when the command reports a promotion suggestion. Keep this ledger write a separate concern; never fold it into a feature commit.

1. **Before starting**: Read the Constitution to understand project principles
2. **Understand the structure**: Consult the AI Knowledge Index to grasp the module architecture
3. **Coding standards**: Follow the style guide in the Conventions document
4. **Use Skills**: Trigger dedicated workflows via their bare `prospec-<name>` identity
5. **Module dependencies**: Check `prospec/ai-knowledge/module-map.yaml` before modifying

## Notes

- This file is Layer 0 (always loaded) — keep it lean and point to other resources
- Skills are Layer 1-2 — detailed instructions load on demand
- The Knowledge Base is on-demand — load according to the scope of work
<!-- prospec:auto-end -->

<!-- prospec:user-start -->
<!-- Add your own project-specific instructions below. This section is preserved across `prospec agent sync`. -->

## Build Artifact Cleanup

Cargo never removes superseded test binaries and incremental data, so `target/debug` grows with every change. The session that finishes a change removes them as its last step, after the final checks pass and the change is archived, abandoned or submitted. This also applies to work done without a Prospec change. Skip it while more edits or test runs are expected.

1. Run `pgrep -lx 'cargo|rustc'` (on Windows, `Get-Process cargo, rustc`). `cargo clean` does not wait for a running build. If another session is building or testing in this checkout, leave the artifacts and report that.
2. Run `prospec exclusive -- cargo clean --profile dev -p agent-mesh` in each checkout or worktree the change was built in. It removes this package's binaries, test binaries and incremental data and keeps the compiled dependencies, so the next build skips them. It takes the test queue turn, so it cannot overlap a full suite.
3. If the change updated `Cargo.lock` or the Rust toolchain, run `prospec exclusive -- cargo clean --profile dev` instead. The kept dependency artifacts are superseded too.
4. Report the freed size that Cargo prints.

Never run a bare `cargo clean` or delete `target/` or `target/release` without the user's approval. `target/release` also holds packaged archives that Cargo did not create.
<!-- prospec:user-end -->
