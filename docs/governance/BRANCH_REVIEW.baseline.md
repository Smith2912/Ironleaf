# Branch and review guidance

`main` is the reviewed import baseline. Do not add pending work directly to it.
Start each focused change from the current reviewed baseline on a branch such as
`worldgen/<topic>`, `entities/<topic>`, or `players/<topic>`. Keep diagnostics and
custom SDK work separate. Existing work in other local task folders is outside
this repository and must not be copied or merged without review and authorization.

Use conventional commits with a scope. Keep source, configuration behavior,
tests, and documentation changes small enough to review together. Preserve
license boundaries and upstream attribution. Avoid unrelated generated-file,
dependency, formatting, or tooling changes. Audit staged files and history before
each push for secrets, runtime data, decompiled references, build outputs, and
machine evidence.

A human reviews and opens pull requests under the inherited [AGENTS.md](AGENTS.md)
policy. Prepare the description using the inherited template with a concrete
before/after, exact comparator release, affected callers, validation evidence,
remaining parity gaps, and the required AI disclosure where applicable. For
player-visible changes, the human must play-test and attach a screenshot or
recording. No agent should merge a pending patch or claim parity from compilation.

Review must cover the entire behavior chain and preservation of side effects,
tick ordering, persistence, packet contracts, and plugin events. Unchecked cases
remain explicitly unproven. Merge only after the owner accepts the reviewed
change and its evidence; this guidance does not configure branch protection or
GitHub security settings.
