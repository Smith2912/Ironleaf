# M93 corrected protected image evidence

The Docker 28 metadata correction in package commit
`66900b8545252b4653df678afc959e3670dacbb9`, tree
`31873251c8638e424cc914a4c16fe46953b1ffe2`, received independent source review
before packaging. It changes only the outer controller's exact comparison of absent
and empty Docker metadata. The image payload host and supervisor are unchanged.

## Rebuilt identities

- Package provenance SHA-256:
  `833a6839a8b96e95821989529f8a7e75e9091db47c3327ef2db51b255386a3d6`.
- Context manifest SHA-256:
  `9140c40a885d860cd2d73cbbfa49fbbbc31a42005fbbc21cb1aaa0f17d1ae4f2`.
- Image ID:
  `sha256:e929fa0f540c36503e635c68f4574d324ec1766ae2e6cab3acf0064036e3dad9`.
- Image provenance SHA-256:
  `da8d7d2adeaf5d8a1800eebeb3b7c8ab8bb612f4d3672766a858ed2ca333c179`.
- Corrected outer controller SHA-256:
  `df3333c0763f3dad4897628210221c646e8993fe3fefa47ec8ce6f7933dbdf81`.
- Unchanged host SHA-256:
  `ce936b8568edadf4c608b75ef8b5b5f024d60c88ebd26d14f7ba7efca62ec39d`.
- Unchanged supervisor SHA-256:
  `89a7734852cd018112b54e459f55a55c22ef7c3652f5a149fe1405f21e8c3dda`.

The exact locked notice, Cargo.lock, native and Dockerfile hashes remain those in
M92. The context contains 460 regular files. Preparation performed compile, link
and metadata inspection only with at most two jobs. The image build used the same
reviewed `/usr/local/bin/docker` SHA-256
`27f239f97492c434e091a70b41b8796c698f0aa2b6052c6f9c28da4ee7ae888b`,
network-none, pull-false, no-cache and the no-RUN Dockerfile. Read-only finalization
confirmed the new image's exact labels and configuration.

No image command, container, controller, supervisor, host, test, startup, listener,
native call, authentication or gameplay path ran. Read-only preflight established
that this executor does not satisfy the outer controller's fixed tool, private-root
and resource-domain prerequisites. The approved 17-case matrix therefore remains
UNRUN and must start only on a host satisfying every recorded M91 prerequisite.
