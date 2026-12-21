---
name: submit-issue
description: "Draft or file an Agent Mesh GitHub issue with evidence, a proposed change and testable acceptance criteria. Use for submit issue, file issue, 開 issue, 提 issue or 建立 issue."
---

# Submit an Agent Mesh issue

Scope each issue to one independently reviewable change. Separate unrelated fixes and
cross-link dependent work. For a draft request, return the title and body without posting.

## Establish the problem

Set `repo=benwu95/agent-mesh`. Search for duplicates using
`gh issue list --repo "$repo" --state all --search "$keywords"` and inspect relevant results.
Surface an existing match before creating a duplicate. Treat an update to an existing issue
as a separate write requiring authorization.

Check the relevant code, tests and user reports. Distinguish direct observations, reported
symptoms and hypotheses. For a reproduction, use a temporary `AGENT_HOME` and isolated
provider settings. Follow `CONTRIBUTING.md` when sharing diagnostics. Exclude credentials,
personal paths, private messages, transcripts and raw hook payloads.

## Draft the issue

Use an English Conventional Commit title such as `fix(hooks): preserve the session workspace
after a directory change`. Write the Markdown body in Traditional Chinese (Taiwan), keeping
technical terms, paths and commands in English. Save it in `.tasks/issue-<slug>.md`.

1. **Overview.** Lead with who is affected, what fails or is missing, and the observable cost.
2. **Evidence.** For bugs, include the version or commit, platform, provider, installation
   source, minimal reproduction, expected result and observed result where known. For a
   feature, describe the current workflow and the capability it lacks.
3. **Proposed change.** Explain the mechanism, likely files and trade-offs. For CLI, IPC,
   plugin or installer changes, identify affected consumers and compatibility constraints,
   including existing config, registrations and upgrade paths where applicable.
4. **Acceptance criteria.** Use one `- [ ]` per independently observable outcome. Include
   a regression case for a bug and specify relevant platforms and tests. Distinguish planned
   verification from results already measured.
5. **References.** Link verified evidence, related PRs and dependencies. For a series, state
   the suggested order and which work blocks another issue.

## File and confirm

Show the title and full body for sign-off unless already approved. Omit AI attribution and
leave labels and assignees unset unless requested. Before writing, verify `gh auth status`
and `gh api user -q .login` identify `benwu95`. Use the explicit repo because origin uses an
SSH alias. Pass the approved text via a file.

```sh
gh issue create --repo "$repo" --title "$title" --body-file "$file"
gh issue view "$number" --repo "$repo" --json number,title,url,body
```

Use the number from the returned URL. If creation is interrupted, search for the issue before
retrying. For an approved series, use actual issue numbers to cross-link each member. Fetch
its latest body and merge the links into the full text before running
`gh issue edit "$number" --repo "$repo" --body-file "$file"`, which replaces the entire body.
Read back each result, verify the checkboxes and references, and report the URL or URLs.
