# Agent Mesh documentation
[繁體中文](./README.zh-TW.md) • [Project home](../README.md)

Start with the [quickstart](../README.md#quickstart) for a first question between two repositories. Use these pages when you want to change how a session joins, receives work or talks to another daemon.

## Tutorial

[Getting started](./getting-started.md) covers GitHub Releases, plugins and native Windows installation. Check the installation and send a first message.

## Concepts

[How it works](./concepts/how-it-works.md) follows a request from the shared Skill through the CLI and daemon. Learn what a notification proves, where messages live and how ACP and A2A differ.

## Guides

| I want to… | Guide |
| --- | --- |
| Find an agent in another worktree, start a discussion or leave mail for an offline session | [Find and contact sessions](./guides/sessions.md) |
| Make an agent ready before the first prompt and have it answer automatically | [Managed agents](./guides/managed-agents.md) |
| Exchange tasks between separate daemons or connect an external peer | [Connect over A2A](./guides/a2a.md) |
| Upgrade the CLI and plugins in place, check permissions or remove an integration | [Upgrading and removal](./guides/upgrading.md) |

## Reference

- [CLI reference](./reference/cli-reference.md) covers commands, flags, session identity and task results.
- [Configuration reference](./reference/configuration.md) lists settings, defaults, environment variables and wake adapters.

## Development

[Contributing](../CONTRIBUTING.md) covers source builds, the local demo, plugin development and testing.
