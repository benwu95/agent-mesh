# enable-windows-marketplace — Archive Summary

- **Archived**: 2026-12-22
- **Original Created**: 2026-12-21T00:00:41.694Z
- **Quality Grade**: S

## User Story

A developer on native Windows can install the repository plugin from Claude Code, Codex or agy and join a session without installing a CLI by hand. A developer setting up several providers can pipe the online installer into PowerShell and get the released CLI and plugins without handling a ZIP.

## Affected Modules

| Module | Impact | Description |
| --- | --- | --- |
| distribution | High | Add the online PowerShell installer, startup bootstrap and native plugin launchers. |
| cli-daemon | High | Let one client per home launch the on-demand daemon and document Windows setup. |
| tests | High | Cover downloads, provider hooks, concurrent first use and shell hand-off. |

## Requirements

| REQ ID | Status | Description |
| --- | --- | --- |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-027 | ADDED | Windows repository plugin first use |
| REQ-PLUGIN-INSTALLATION-AND-UPGRADES-028 | ADDED | Online PowerShell installer |
| REQ-SETUP-AND-DAEMON-011 | MODIFIED | Launch at most one on-demand daemon at a time per home. |

## Completion

- **Tasks**: 16/16 (100%), plus one completed verification task
- **Acceptance scenarios**: 8/8

## Review & Verify

- **Review**: Eight full rounds in four loops found two critical, three major and four minor issues. Both criticals and all majors are fixed. They covered the Claude monitor's plugin root, installer test isolation, checksum and CLI-only assertions and missing execution policy guidance. The final round was clean of criticals and majors.
- **Minors after the final round**: Two were left open and fixed after the archive, outside the recorded review and verify evidence. A client that cannot open `startup.lock` now names the file and asks for a writable home. The startup test now fails if the launching client does not exclude others.
- **Verify**: Grade S. Tasks, Knowledge, tests, three requirements and twelve Constitution rules passed. Design was inapplicable. The full Rust suite, installer, setup, process and demo checks passed on macOS arm64.
- **Quality Log**: Planning failed once for a missing measured baseline and wrong module owners. Task confirmation failed once because documentation edits were marked manual. Review warnings matched the findings above. All were corrected.
- **Scope**: The installers passed native Windows CI before this archive. The daemon startup fix follows a failure in Windows CI run 50999351553 and was reproduced only by fault injection on macOS. It has not run on native Windows.
