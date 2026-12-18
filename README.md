# a|Ω 2.0

## AΩD Main in a|Ω · R08

[Main.ao](weave/Main.ao) · [Manual I](weave/manual1/r08/README.md) · [Reading guide and tests](weave/main/book/r08/README.md)

The paper, its native reader and all local build inputs live in [weave](weave/). Run its commands from that directory. The root workspace keeps its original build and fixtures.

## Runtime

This Rust workspace runs the a|Ω fixtures, checks the language and runtime
boundaries, and measures the x86-64 implementation on Linux. All six crates
build offline with the checked-in lockfile and no third-party crates.

| Crate | Responsibility |
| --- | --- |
| [afc-core](crates/afc-core) | Allocation-free `no_std` cut operations and state |
| [ao-tiny](crates/ao-tiny) | Lexer, parser and static checks for the fixture language |
| [ao-runtime](crates/ao-runtime) | Execution, per-owner state, memory and store policy |
| [ao-target-x86_64](crates/ao-target-x86_64) | Native code, confinement, CPU affinity and OS adapters. Only this crate may use unsafe Rust. |
| [aod-observe](crates/aod-observe) | Read-only projections of committed results |
| [afc-audit](crates/afc-audit) | The 28 verification gates, 20 compile-fail cases, 33 hostile fixtures and performance receipts |

## Verify offline

Use Linux x86-64 with Rust, Cargo, Bash and `taskset`. These CPU IDs apply
to the verified Fedora 45 i7-13700H host. Check physical cores, SMT siblings
and the allowed CPU mask before selecting a pair on another host.

```bash
export LC_ALL=C RUSTFLAGS="-D warnings"
ulimit -c 0
cargo check -p afc-core --no-default-features --offline --locked
taskset -c 0,2 cargo test --workspace --offline --locked
taskset -c 0,2 cargo run --release --offline --locked -p afc-audit -- --verify-all
```

The [bare-metal guide](kit/README_BAREMETAL.md) covers both stack limits,
P+P and P+E runs, NVMe scratch and the JSON receipts. Keep the source
tree available when running the audit binary. It reads fixtures from the
workspace where Cargo built it.

## Stage A1 archive

The full Stage A1 tree remains at commit
`7e1bbd76a5be8c12d6b706cd97d3f9a9b5394c9d`.
The [quarantine folder](https://drive.google.com/drive/folders/1d6Tf4cy4vG48_daUtVGD7bNiOqnXkETk)
contains the source archive, manifest and verified readback for all 172 files.
The archive SHA-256 is
`a153d71114ca0c03639706af4228f2a218ef3953cb9fda76214e10f8956dab30`.
