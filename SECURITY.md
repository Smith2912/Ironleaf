# Security Policy

## Supported Scope

Security fixes and vulnerability triage apply to the active **`main`** branch targeting Minecraft: Java Edition `26.3` (`protocol 777`).

## Reporting a Vulnerability

**Please do not open public GitHub Issues for security vulnerabilities.**

Publicly disclosing server crashes, packet bombs, unbounded allocations/OOMs, authentication bypasses, path-traversal issues, or remote code execution flaws before a patch is ready puts running servers at risk.

Instead, please report suspected vulnerabilities privately through **GitHub Private Vulnerability Reporting** (*Security -> Advisories -> Report a vulnerability* in this repository) or contact the repository owner (`@Smith2912`) privately.

### What to Include
- Affected crate(s), file paths, or packet/storage handler names
- Clear reproduction steps or bounded proof-of-concept packet/input details
- Impact assessment (crash/panic, resource exhaustion, privilege/auth bypass, save corruption, etc.)
- Suggested remediation if known

### Workspace Safety Guarantees
Ironleaf compiles with `#![forbid(unsafe_code)]` and workspace-wide denials on `unwrap_used`, `expect_used`, `panic`, and `todo` in production code. Any panic, unbounded decode/allocation, or path escape reachable from unauthenticated or untrusted client input is treated as a high-priority bug.
