# Original implementation branch

The inherited [agent policy](docs/governance/AGENTS.baseline.md) and
[branch review policy](docs/governance/BRANCH_REVIEW.baseline.md) were read before
this rewrite. Retained copies preserve upstream attribution and review history.
The owner's explicit rewrite direction supersedes their source-porting,
decompilation, extracted-data, source-layout, server-launch and test-run guidance
for this branch. Do not interpret those inherited instructions as permission to
import implementations or run runtime checks.

- Author original implementations from documented requirements and cited public
  protocol/format specifications. No Pumpkin code, decompiled source, JARs,
  extracted assets or generated vanilla data in this tree.
- Document prior reference exposure accurately; make no legal clean-room claim.
- The owner explicitly authorized M2 metadata-only lookup in an existing official
  archive: hash verification and version.json only, in memory. This exception
  permits no class/source/asset inspection, extraction, import or execution.
- Compile checks only. Test source may compile but must not execute. No server,
  vanilla oracle, gameplay, automated join, install or deployment.
- Keep original work on the isolated rewrite branch. Preserve main, all review
  branches and local changes. Parent owns Railway. No merges or public release.
- Human opens PRs; agents prepare the inherited template and never open PRs or
  post comments/reviews. Use scoped conventional commit subjects.
- Audit the authored tree before publication. Keep bounds explicit, reject
  malformed input, preserve licenses, and label all compatibility gaps.
