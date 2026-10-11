<!-- Follow the Conventional Commits spec: <https://www.conventionalcommits.org/en/v1.0.0/> -->
<!-- Empty or bad descriptions are not welcome. Don't waste my time -->

## Description

Original body-aware movement now validates the full linear swept volume against
resident admitted world shapes. A connected path additionally checks all other
live actors as stationary admitted bodies. Missing geometry/residency, stale
actor/world authority and bounded work exhaustion refuse the whole movement.
Exact contact and rational-time/index tie policies are explicit host decisions.
Readonly capture and fresh validation precede the guarded actor-position commit;
inventory/world state remain intact and errors retain proposal custody inline.

This isolated original rewrite is separate from the preserved Pumpkin baseline.
Java26.3 behavioral compatibility remains the goal; these integer-cell policies,
geometry and fixtures do not demonstrate vanilla physics or full compatibility.
Authentication and recovery/loading remain blocked. Human review/PR opening is
separate; no main merge, release or deployment is requested by this draft.

## Testing

Four teams independently review source and fixture bodies. Only formatting,
offline two-job compilation, fixture linking with --no-run and warnings-denied
Clippy are permitted. M35 eleven new source bodies passed these compiler gates;
M36 eight new bodies also passed;410 authored/409 Windows-enabled plus one Unix-only. See M36_INTEGRATION.md for evidence.
Compiler LLVM text provides retained value widths without executing a probe.
No tests, helpers, geometry, callbacks, filesystem scenarios, runtime, auth,
server/client/oracle or gameplay executed. Current unrun build hash and inputs
are recorded honestly; ordinary compile/link rebuilding is permitted.

Please follow our [Coding Guidelines](https://github.com/Pumpkin-MC/Pumpkin/blob/master/CONTRIBUTING.md#coding-guidelines)

> This description was drafted by an AI agent (Codex, GPT-6).
