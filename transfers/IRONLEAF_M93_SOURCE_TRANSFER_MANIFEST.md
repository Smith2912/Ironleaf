# Ironleaf M93 exact source bundle transfer

This private transfer preserves the exact reviewed Git objects for the unpublished
handover branch. The GitHub wrapper commit is transport metadata only and is not an
Ironleaf source milestone.

- Bundle: `IRONLEAF_M93_SOURCE_ONLY_c80ee0d.bundle`
- Bytes: `119281`
- SHA-256: `999cfebcf1ef8b42a402781e7f384a0ba676d00fccda1fcc86774d8c511300f2`
- Internal ref: `refs/heads/handover/m92-protected-image-9ba2-20261012`
- Internal tip: `c80ee0d0f8059b6a0da545805a64f8a849b9b4f0`
- Required published base: `9ba2c004c6337017783cbe03f6a819cbad497e8f`
- Scope: six reviewed source/evidence commits after M91; no ignored build context,
  native stage, compiled executable, container layer or image data.

Restore in a clone that already has the published M91 base:

```sh
git fetch origin handover/m93-source-bundle-transfer-20261012
git show FETCH_HEAD:transfers/IRONLEAF_M93_SOURCE_ONLY_c80ee0d.bundle > /tmp/IRONLEAF_M93_SOURCE_ONLY_c80ee0d.bundle
printf '%s  %s\n' 999cfebcf1ef8b42a402781e7f384a0ba676d00fccda1fcc86774d8c511300f2 /tmp/IRONLEAF_M93_SOURCE_ONLY_c80ee0d.bundle | sha256sum --check
git bundle verify /tmp/IRONLEAF_M93_SOURCE_ONLY_c80ee0d.bundle
git fetch /tmp/IRONLEAF_M93_SOURCE_ONLY_c80ee0d.bundle refs/heads/handover/m92-protected-image-9ba2-20261012:refs/heads/handover/m92-protected-image-9ba2-20261012
test "$(git rev-parse refs/heads/handover/m92-protected-image-9ba2-20261012)" = c80ee0d0f8059b6a0da545805a64f8a849b9b4f0
git push --set-upstream origin handover/m92-protected-image-9ba2-20261012
```

Do not substitute the wrapper commit for the internal reviewed tip. Do not publish
or deploy the ignored local image artifacts through this transfer branch.
