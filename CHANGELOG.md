# Changelog

This project follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/)
and [Semantic Versioning 2.0.0](https://semver.org/spec/v2.0.0.html).
The release number 0.1.0 denotes the unified .ao v0.1 language specification.

## [Unreleased]

### Changed

- Promoted the six-crate a|Ω 2.0 workspace to the repository root with
  offline verification, natural-beat multicore measurements and NVMe probes.
- Archived the complete Stage A1 source tree before retiring the old
  bootstrap, tools, compiler, runtime and corpus. See README.md for the
  verified archive and the retained Git revision.

## Stage A1 snapshot (7e1bbd76) - 2026-12-14

### Added

- Offline Rust seed under `bootstrap/`, six pass slabs, native ELF output,
  source-level checks, algebra and Markov verification and the weave command.
- Initial compiler and runtime modules in `.ao`, an executable surface
  edition and two-root verification under two hard stack limits.
- A 64-byte arena, owner-local destination slots, SPSC channels, ternary
  relation overlays and exact cut, projection and boundary checks.

### Changed

- Folded A0 R09–R10 and A1 R01–R03 into one specification and one grammar.
  Reserved the ten operator words and removed the contextual parser override.
- Expanded the unified corpus to nine positive modules and 110 exact
  refusals. DN02 now accounts for both overhang and closure pressure.
- Measured child peaks synchronously and retained the original baseline.

### Removed

- The provisional token-based negative checker and versioned grammar path.

## [0.1.0] - 2026-12-14

### Added

- The v0.1 specification with R01 through R08 folded into one language.
- The 126-rule grammar, the 64-byte cell layout and the per-SELF arena contract.
- Native derivation, docstring, layout, lane and refusal audits with four litmus programs.
- The first dual-stack d|c and c|q measurement record and its replay procedure.
