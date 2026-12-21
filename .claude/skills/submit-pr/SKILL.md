---
name: submit-pr
description: "Prepare, open or update a GitHub pull request for an Agent Mesh branch against main. Use for submit PR, open PR, 開 PR, 送 PR or 更新 PR."
---

# Submit an Agent Mesh pull request

Follow `CONTRIBUTING.md` and `.github/workflows/ci.yml`. Run commands from the repo root.
For a draft text request, return the proposed title and body without pushing or posting.

## Check the branch

```sh
repo=benwu95/agent-mesh
branch=$(git branch --show-current)
git remote get-url --push origin
git status --short --branch
git fetch origin main
git log --format='%h %s' origin/main..HEAD
git diff --stat origin/main...HEAD
git diff --check origin/main...HEAD
gh pr list --repo "$repo" --state open --head "$branch" --json number,url,baseRefName,headRepositoryOwner
```

Require a named topic branch, the intended origin and a nonempty committed diff. Inspect the
full diff. Resolve any uncommitted scope before publishing. Flag pending `fixup!`, `squash!` or
`amend!` subjects and stop for cleanup. Submission does not authorize rewriting history.
Check for an existing PR from this repo and branch before creating another.

For behavior changes, check the isolated regression test and affected CLI help, JSON output,
`skills/agent-communication/SKILL.md` and paired English and Traditional Chinese docs.
Run the native CI commands for the final tree, including formatting, Clippy, serialized locked
tests, packaging and platform smoke tests. For plugin or upgrade changes also run the two
provider suites in `CONTRIBUTING.md`. Resolve failures and record any unavailable platforms.

## Draft for review

Use the main commit's English Conventional Commit subject when it describes the full change.
Write the Markdown body in Traditional Chinese (Taiwan), keeping technical terms in English.
Save it under `.tasks/<branch>/pr-body.md`. Remove credentials, private paths and conversation
data. Omit AI attribution.

1. Explain the problem and impact. Give reproduction steps and expected versus observed behavior.
2. Group changes by user-visible effect. Point to the files that implement key decisions.
3. Report commands, platform, measured test totals, unavailable checks and deferred work.
4. Verify any linked issue with `gh issue view <number> --repo "$repo"`. End with `Closes #NN`
   only for a fully resolved issue or `Refs #NN` for partial work. Omit the line when unrelated.
   Ask if an intended link is ambiguous. Never infer closure from a branch name.

## Publish and verify

Show the draft for sign-off unless already approved. Before GitHub writes, verify
`gh auth status` and `gh api user -q .login` identify `benwu95`. The SSH alias used by
`origin` makes explicit repo and head selection important. Push only when authorized.
If already pushed, verify that the remote branch points to the reviewed HEAD.

```sh
git push -u origin HEAD
gh pr create --repo "$repo" --base main --head "$branch" \
  --title "$title" --body-file ".tasks/$branch/pr-body.md"
```

For an existing PR targeting main, skip creation. Read the current body, preserve others'
edits and refresh it after each authorized push with `gh pr edit "$number" --repo "$repo"
--body-file ".tasks/$branch/pr-body.md"`. Explain changed figures with old and new values.
If a write is interrupted, check GitHub before retrying.

```sh
gh pr view "$number" --repo "$repo" --json url,title,body,baseRefName,headRefOid,closingIssuesReferences
gh pr checks "$number" --repo "$repo" --watch
```

Use the returned PR number. Confirm the base, head SHA, body and issue links. Recheck commit
subjects against refreshed `origin/main` after any follow-up push. Report the URL and actual
CI status. A missing or pending run cannot establish readiness. Leave merging to a separate request.
