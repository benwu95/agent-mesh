# Lessons Ledger

| key | description | frequency | impact_modules | kind | source_changes | status |
|---|---|---|---|---|---|---|
| distribution/upgrade-scope | Inspect each platform launcher, the manifest read by each version check and the exact path comparison before promising upgrade behavior. | 1 | 3 (cli-daemon,distribution,tests) | convention | 2026-12-20-plugin-installation-and-upgrades | personal |
| spec/acceptance-timing | Check boundary conditions before freezing scenarios. Preserve amendments and disclose the timing when a reviewed scenario changes after implementation. | 4 | 6 (cli-daemon,distribution,tests,sessions,runtime,networking) | convention | 2026-12-20-plugin-installation-and-upgrades, 2026-12-20-setup-and-daemon, 2026-12-20-hooks-and-notifications, 2026-12-20-session-discovery | suggest-promote |
| cli-daemon/toml-comments | Test both key and value comments before claiming a configuration update preserves annotations. | 1 | 5 (cli-daemon,sessions,runtime,distribution,tests) | convention | 2026-12-20-setup-and-daemon | personal |
| runtime/pending-wake | Check pending unread mail before describing a reminder. Distinguish argument substitution from process argument boundaries. | 1 | 6 (cli-daemon,sessions,networking,runtime,distribution,tests) | convention | 2026-12-20-hooks-and-notifications | personal |
| runtime/adapter-binding | Separate the persisted adapter source and name from the endpoint resolved at daemon startup. | 1 | 6 (cli-daemon,sessions,networking,runtime,distribution,tests) | convention | 2026-12-20-hooks-and-notifications | personal |
| tests/record-before-implementation-gate | Record the full suite before advancing a change so a later passing run does not leave an earlier missing-test warning. | 1 | 5 (cli-daemon,sessions,runtime,distribution,tests) | convention | 2026-12-20-managed-agents | personal |
| sessions/identity-reuse | Check runtime eligibility explicitly before promising that a retired identity can rejoin. | 1 | 4 (cli-daemon,sessions,runtime,tests) | convention | 2026-12-20-session-discovery | personal |
| networking/nonblank-task-id | Check that an ID accepted at the network boundary satisfies the field validation used by the polling worker. | 1 | 5 (cli-daemon,sessions,networking,runtime,tests) | convention | 2026-12-20-a2a-interoperability | personal |
