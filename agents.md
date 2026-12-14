# Maintaining a|Ω at Stage A1

Drive `ao/ao`, the dispatched task specification, A0 R09–R10 and A1 R01–R03
govern this mirror. Keep the original export bytes, including the BOM, CRLF
and table separators. Extract the single grammar and layout in place.
Escalate conflicts between a review example and the normative grammar to
the owner. Record actual derivations and keep negative controls intact.

Preserve the pinned parent and the historical measurement JSON. Work only
in the leased ao checkout. No external repository is needed to build or run
the compiler. Keep Rust in `bootstrap/`, with a frozen lockfile, zero crates,
zero floating point, no build script and no procedural macros. Author new
compiler and runtime foundations directly in `.ao`. Keep source specimens
in the unified corpus. Emit executables under the ignored `_build/` directory.

Run `sh tools/verify.sh` on Linux x86-64 before promotion. Keep both hard
and soft limits equal at 2,048 and 8,192 KiB in independent child shells.
Use `LC_ALL=C` and disable core dumps. Preserve raw failures as well as
successful receipts. Never relax a tested gate to create an acceptance.
Publish only by direct fast-forward on the leased dev ref. Keep packages,
ELFs and generated manual editions outside the source tree. Stop at A1.
The fixed point, JIT and quarantine purge require a separate dispatch.
