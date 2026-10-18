The26.3 client waits for its initial player section to compile, which requires eight
FULL/light-enabled neighboring chunks. The center-only bootstrap omitted them and
could acknowledge its chunk batch while remaining unloaded. Send eight compact
empty/dark display-only neighbors in the same batch, preserving the owned center
world, actual Loaded/teleport gates and all cipher/session quotas.

Retain the encrypted transport's first fixed failure category and last-observed
usage after close so a remaining refusal can be distinguished from expiry/socket
failure. A separate policy mock reproduces Bootstrap update exhaustion with tiny
reads; it does not establish the cause of the earlier live trace.

Validation and independent review are recorded in CLIENT_LOADING_NEIGHBORS_REVIEW.md
and CLIENT_LOADING_NEIGHBORS_RESULTS.json. Parent-owned deployment and actual
client readiness remain required. No merge or deployment is included.
