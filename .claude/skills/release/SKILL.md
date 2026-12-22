---
name: release
description: "Prepare, publish or verify an Agent Mesh GitHub Release from main using a version tag and GitHub Actions. Draft or update release notes. Use for cut a release, publish a version, 發版, 出版本 or 發布 release."
---

# Release Agent Mesh

Follow `RELEASE.md`, `.github/workflows/ci.yml` and `.github/workflows/release.yml` at the
revision being shipped. A tag push starts publication. Actions reruns native CI, builds
the public artifacts, generates notes and creates the GitHub Release. Never create a
competing release or upload local builds. Before any GitHub write, confirm
`gh auth status` and `gh api user -q .login` identify `benwu95`.

For a plan or notes draft, use read-only queries and existing refs. Skip the fetch and
report any uncertainty about remote state. Stop before making changes.
For preparation only, leave publication to a separate request. For verification of an
existing tag, go directly to the published release checks. For a notes-only update,
read the current release first. Follow only the drafting and notes editing steps.
Preserve the title unless a title change was requested.

## Select the version

```sh
repo=benwu95/agent-mesh
git remote get-url --push origin
git status --short --branch
git fetch origin main --tags
git rev-parse HEAD origin/main
gh release list --repo "$repo"
gh pr list --repo "$repo" --state open --base main
```

Start from clean `main` at `origin/main`. Verify the push destination and that all intended
changes have landed. Find the previous published stable tag on this history. Inspect
`git log --first-parent --oneline "$last"..HEAD` and `git diff --stat "$last"..HEAD` to
cover both merged PRs and direct commits. Propose a SemVer bump based on breaking changes,
new capabilities or fixes unless the user specified a version.

Set `version` to the bare `X.Y.Z` and `tag="v$version"`. Check local tags, remote tags
(`git ls-remote --tags origin "refs/tags/$tag"`) and GitHub releases for collisions.
Resolve lookup errors before proceeding. For an existing tag, inspect its commit and run
before taking further action. Never move or overwrite a published tag.

## Prepare and test the final tree

Review occurrences of the old version by meaning. Update the following together.

- Change `[package].version` in `Cargo.toml` and only the matching `agent-mesh` entry in
  `Cargo.lock`. A dependency may have the same version.
- Align `.antigravity-plugin/plugin.json`, `.claude-plugin/plugin.json`,
  `.codex-plugin/plugin.json` and the bundled `version=` in `install.sh`.
- Check current-version fixtures in `tests/installer.sh`, `tests/setup.sh`, `tests/plugins.sh`
  and any other affected tests. Keep historical upgrade inputs and ensure the simulated
  wrong version still differs from the new one.

Run the complete native checklist in `RELEASE.md` after all edits. Include rustfmt, Clippy,
serialized locked tests and the platform's packaging and installer tests. On Unix include
setup, processes, the demo and both plugin and upgrade suites with Claude Code, Codex and
agy in isolated homes. Check the rebuilt CLI version. A cross-build cannot establish a
native Windows pass. Stop on failed or missing release checks and identify the gap.

Review `git diff --check` and the full diff. Verify the effective Git author and committer.
Stage only reviewed release paths, inspect the staged diff and commit when authorized as
`chore(release): bump agent-mesh to X.Y.Z` with English bullets and no AI attribution.
Record `sha=$(git rev-parse HEAD)` and recompute the range and shortstat against that SHA.

## Publish the tested commit

Confirm authorization for pushing main and publishing the specific version before
their respective steps. Reuse approval already given.

```sh
git push origin main
gh run list --repo "$repo" --workflow ci.yml --event push --branch main --commit "$sha"
```

Identify the matching run and use `gh run watch "$run_id" --repo "$repo" --exit-status`.
Require success on all five native targets for this SHA. If the run is missing, pending
or failed, withhold the tag.

## Draft the release notes

Every release needs English notes. Use the two preceding stable releases for context
when available. For an existing tag, use its peeled commit as `sha`, the preceding
stable tag on that history as `last`, and the docs and test results for that revision.
Recompute the evidence after any change to the target SHA.

```sh
git log --first-parent --oneline "$last..$sha"
git diff --shortstat "$last..$sha"
```

Match merged PRs to the first-parent history, including squash merges. Count each PR
once and list direct commits separately. Check authors' earlier merged PRs to main
before crediting first-time contributors. For the first release, use the full history
through `$sha` and diff against the empty tree.

### Release-notes format

Set `title` separately to `vX.Y.Z — <headline>` with a short subtitle if useful.
Use the following Markdown order. Omit sections with no applicable content.
Support every claim with release evidence. Flag missing measurements in the review.

1. Start with `# Agent Mesh X.Y.Z`. Follow with one paragraph explaining the release
   type, what changed and why it matters to users.
2. Add `N files changed · +A / −B · M merged PRs · D direct commits` with PR links,
   then a horizontal rule (`---`). Use final counts, including the version bump.
3. `## ✨ Headline features` — use a `###` heading per feature, link the PR or commit
   and explain the user-visible behavior before listing commands or flags.
4. `## 🐛 Bug fixes` — start each bullet with the **symptom**, then explain the cause
   and fix. A patch may go directly to this section.
5. `## 🔧 CI maintenance` — describe changes to builds, packaging or verification.
6. `## 🧪 Quality & tests` — report measured Rust test totals by platform and link
   the native CI run. List installer, plugin and upgrade checks separately. Include
   coverage or test deltas only with comparable measurements. Never sum the same
   suite across targets or claim pending checks passed.
7. `## 📊 Compared to <previous tag>` — use a table with columns for the dimension,
   previous version and **new version**. Show only verified changes. Skip this for
   the first release.
8. `## ⬆️ Upgrade notes` — give numbered steps for affected platforms and installation
   sources. Link the tagged `docs/guides/upgrading.md` and call out required migrations,
   provider restarts or hook permission reviews.
9. `## New Contributors` — one line per first-time contributor in GitHub's format,
   `* @<login> made their first contribution in https://github.com/benwu95/agent-mesh/pull/<n>`.
10. End with **Full Changelog** linking to `https://github.com/benwu95/agent-mesh/compare/<last>...<tag>`
    or `https://github.com/benwu95/agent-mesh/commits/<tag>` for the first release.

For a draft-only request, return the title and body in chat. For publication, save
only the exact Markdown body in `notes=".tasks/main/release-notes-$tag.md"`. Show
the title and body for approval before pushing the tag or editing public notes.
Reuse approval for the same draft and SHA.

## Push the approved tag

Fetch main again, verify HEAD and origin/main still equal the tested SHA and recheck
tag availability. Reassess any drift before publishing.

```sh
git tag -a "$tag" "$sha" -m "Agent Mesh $tag"
git push origin "refs/tags/$tag"
```

If a push is interrupted, inspect the remote ref and workflow before retrying.

## Verify the published release

For an existing release, set `repo`, `tag` and the expected commit `sha` first. Confirm
the remote tag resolves to that SHA, peeling annotated tags.

```sh
gh run list --repo "$repo" --workflow release.yml --event push --commit "$sha"
gh run watch "$release_run_id" --repo "$repo" --exit-status
gh release view "$tag" --repo "$repo" --json url,tagName,name,body,assets,isDraft,isPrerelease
```

Select the run for the exact tag and commit. Check native verification and publication.
Confirm the release is public and stable. Download into a new temporary directory with
`gh release download "$tag" --repo "$repo" --dir "$dir"`.

1. Compare filenames with the workflow. Require four Unix tarballs, one Windows ZIP
   and `SHA256SUMS`. Releases through v0.7.0 also carry five standalone CLIs.
   Require one checksum per payload and verify them all from the download directory with `shasum -a 256 -c SHA256SUMS` or the platform equivalent.
2. Verify each bundled executable against the `SHA256SUMS` in its archive. Check manifest versions,
   the shared skill and packaged documentation against the tagged source.
3. For a new stable release, test the Unix installer from `README.md` with two fresh
   temporary homes. Clear inherited bootstrap and version overrides. For noninteractive
   checks, pipe into `HOME="$latest_home" sh -s -- --cli-only` and then into
   `HOME="$pinned_home" AGENT_MESH_INSTALL_VERSION="$tag" sh -s -- --cli-only`.
   Verify the installed version under each home's `.local/bin`. Clean up temporary files.

## Apply and verify the approved notes

For verification only, compare the public notes with merged PRs and direct commits
in the release range and report gaps without editing.

For a new release, replace the temporary `--generate-notes`
text on the release created by Actions. Preserve manual edits, contributor credits
and the changelog link. Recheck the tag SHA and public text before writing.
Reconcile unexpected changes and obtain approval for any revised draft.

For a new release or an approved title change, add `--title "$title"` to the edit.

```sh
gh release edit "$tag" --repo "$repo" --notes-file "$notes"
gh release view "$tag" --repo "$repo" --json url,tagName,name,body,assets,isDraft,isPrerelease
```

Verify the title and body against the approved draft. Confirm that the tag, assets
and release status are unchanged.
Report the release URL, tag, SHA, CI and release run links, verified totals and any gaps.
Correct published payload defects with a new version, preserving earlier releases for rollback.
