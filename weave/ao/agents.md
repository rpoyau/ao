# Maintaining a|Ω 2.0

Work from the six-crate workspace root. Follow the current owner dispatch and
the active lease recorded in Drive. Keep the Stage A1 tree in its verified
archive and in Git history. The archive reference is in README.md.

- Keep Cargo dependencies local and run locked, offline builds with warnings
  denied. Preserve the allocation-free, no_std core and the five safe crates.
- Confine unsafe Rust and OS operations for the execution backend to
  ao-target-x86_64. Keep resource authority external. Observations and
  energy telemetry must stay passive.
- Follow README.md and kit/README_BAREMETAL.md for verification. Preserve
  failures, per-topology measurements and the original acceptance schemas.
- Keep generated outputs out of Git. Task 11 stops at a local commit for
  owner review. Remote publication requires separate authorization.
