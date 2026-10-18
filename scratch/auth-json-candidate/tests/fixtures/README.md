# Public discovery metadata regression fixture

`discovery-prod-20261018.json` is the unchanged 2264-byte public JSON response
retrieved from https://discovery.minecraftservices.com/minecraft/client on
2026-10-18 at 01:16:39 UTC, HTTP200, without credentials, account query or redirects.
SHA256: `26a341b21434ddf520cba56321b09bbfc90ebef1ccde4254454e9f1da43c6275`.

Observed facts: outer prod/minecraft; five discovery endpoint families, no nested
product; uri-only and validUris-only endpoint descriptors; verify.uri is the exact
pinned HTTPS hasJoined URI. This finite public routing metadata contains no
account response, identity proof, game assets or registry dataset. The fixture
supports offline syntax/selection tests; it cannot mint authenticated custody.
The old parser rejected these bytes as Schema before any verification request.
