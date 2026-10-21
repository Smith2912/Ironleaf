# Generic post-authentication connection ownership

The actual native owned session now calls the same bounded driving and terminal
quiescence functions that can carry a borrowed `ResidentAuthority`. Both functions
return the complete original `BoundedConnection<T, A>` with the semantic run
outcome, including a poll, scheduler or output-drain failure. The transport is
closed by terminal quiescence; model authority is handled afterward by its typed
owner. The existing owned adapter still retires into `SessionCustody`.

The extracted driver preserves the original policy, scheduling, action/output
gates, diagnostics, deadlines and terminal drain limits. A transport diagnostic
callback observes failure without replacing authority. Scheduler preparation now
occurs inside the returned outcome boundary so its refusal also retains the
connection. This is an internal original-code seam, not a new authentication or
native binding factory.

Private tests use the existing synthetic zero-material resident fixture and a
faulting transport. They exercise the actual generic functions: cancellation
returns an open borrow; open release returns the same connection; terminal
quiescence closes without I/O under the configuration stop; output failure
returns closed resident custody; subsequent quiescence preserves a prior refusal;
successful borrowed release leaves the source stamp and material custody intact.
No checkpoint is attempted, and the resident has no confirmed generation.

`qualified_controlled_bindings` remains refused. The real controlled native
caller, complete qualified menu/item/block bindings, selected durable resident
root/profile and actual Minecraft client acceptance remain unfinished. The live
Railway route, authentication and allowlist checks, save format and root selection
are unchanged. These tests do not certify authentication, genuine vanilla
generation, a live deployment or a durable save.

Execution and independent review are recorded separately in the coordination
workspace; this source description is not a passing test receipt.
