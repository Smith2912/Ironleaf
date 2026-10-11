# Rewrite review boundary

This branch deliberately replaces the imported baseline tree with a small
original implementation. Its remote commit descends from reviewed main, but
no old behavior migrates into the new tree. Removal of inherited runtime,
registries, assets, plugins, CI and deployment files is intentional here. The
old fork remains on main and review branches; do not merge this replacement into
main as routine cleanup or point Railway at it.

Follow [retained baseline review guidance](docs/governance/BRANCH_REVIEW.baseline.md)
where consistent with the owner's rewrite and compile-only instructions. Review
the entire new tree, public contracts, source provenance and unresolved version
facts. No agent-opened PR or merge. Human acceptance is a separate gate.
