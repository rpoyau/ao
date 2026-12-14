# a|Ω

Stage A1 provides a Linux x86-64 seed compiler for [the language](SPEC.md).
The [grammar](spec/grammar/ao.ebnf) and [cell layout](spec/ir/soliton-cell.layout)
are extracts of that specification. Read [the manual source](docs/ao_manual.ao)
or weave it locally to include the current module notes and witness results.

## Build and try a window

Use Rust and Cargo with an installed x86-64 Linux standard library. The
offline build has no crate dependencies. The lane kernel requires BMI1 and
POPCNT. From the repository root run

```sh
sh tools/build.sh
ao=_build/bin/ao
src=tests/corpus/pos/dn02_operative_kernel.ao
"$ao" check "$src"
"$ao" verify --engine all "$src"
"$ao" build --compiler-receipt _build/ledger "$src" -o _build/window
printf '4 5 0 0 6 18\n' | _build/window
"$ao" weave --format all docs/ao_manual.ao --out _build/manual
```

The frame gives plus, minus, open, lineages, width and grant. For the nine
active cells above, the width admits six. The seated pressure is 18, and
the remaining three cells contribute 9 units of overhang. That selects
Clipped even though the seated pressure fits exactly. At width 9 the same
input has zero overhang and exceeds the grant by 9. The independent
[decision table](tools/windows.tsv) covers all ten splits at each width
2, 4, 6 and 9 plus sixteen boundaries.

`ao run FILE` builds a temporary native image and forwards its standard
streams. `ao verify` accepts `algebra`, `markov` or `all` and evaluates
the source defaults. To exercise the host lexer, pipe one token per line
into `ao run tests/corpus/pos/host_streaming_lexer.ao`. Operative input
is bounded to 96 bytes per frame. Use `arg(index, fallback)` for integers.
The [sample bindings](tools/sample.inputs) supply deterministic inputs
and taps to the parameterized modules. Set `AO_BINDINGS` to replace them
at build or verify time. A store row such as `R_k 1 2 0 -3` supplies signed
keys. Zero omits a value. An unbound store starts empty.

## How the seed works

- `bootstrap/` holds the disposable Rust implementation. Ingress, lexer,
  parser, check, lower and ELF emission each allocate a separate pass slab.
  Each successful handoff copies the surviving data and releases its entire
  slab. The ledger records charged bytes and the actual mapping address.
- The parser reads the embedded 126 productions, counts complete derivations
  up to two and accepts a unique full parse. It preserves grouped expression
  provenance in the semantic checks. The ten word operators and atoms are
  excluded from identifiers. The audit covers 26 valid probes, including
  `sum x vkick` and `sum x yro`, plus eight exclusions. The bare suffixes
  in `sum vkick` and `sum yro` cannot supply the required operand. The
  dispatch requests one parse for each bare spelling, which conflicts with
  the frozen grammar. The report preserves both failures separately.
- The seed specializes rule applications and emits a static ELF with
  executable text and a separate writable, non-executable data segment.
  The linked kernel is built once as a Rust object. The installed compiler
  needs no toolchain to emit programs. Rational operations use checked
  integers. `delta_3(s,m)` represents `s / 3^m` by removing common
  factors of three, with an initial exponent from 0 through 39.
- [Compiler](compiler) and [runtime](runtime) modules exercise lexical
  classification, relative call encoding, the pass journal, cell placement
  and regime selection. This is the initial self-hosting subset. The Rust
  seed still builds the compiler. Executable graphs have up to 2,047 result
  slots, eight arguments per call and a maximum rule depth of 32.
- The manual uses `substrate surface`. Its tables read the grammar, ABI,
  source notes and computed observations. A journal fingerprint covers
  relative module names, operative tokens and observed bytes. Set `TYPST`
  to the absolute path of Typst 0.13.1 for a deterministic vector PDF
  alongside the HTML, Typst and plain text editions.

## Reproduce verification

Use a checkout containing the pinned parent, an executable temporary
directory, Git, standard Linux utilities, binutils and strace with permission
to trace child processes. Start from a shell whose hard stack permits
8,192 KiB. Supply a new directory outside the source tree.

```sh
sh tools/verify.sh ../ao-evidence
```

This builds two fresh roots at each stack limit. Compare the four
`stable/modules.tsv` files for the program, journal and slab hashes.
`raw/` records the unnormalized ledger and synchronous child peak for each
build. To obtain syscall evidence separately, use `sh tools/trace.sh DIR`
and set `TRACE_DIR` to that directory for verification. The verifier checks
the compiler hash, slab addresses, sizes and syscall order, native result
and native image hash. `AO_SPEC` optionally supplies the exact Drive export
for a direct byte comparison.

`sh tools/baseline.sh --repeat 5` runs five fresh pairs using the seed and
checks the [frozen historical measurements](baselines/dec-ciq-baseline.json).
The optional two-archive mode and inherited audit sources under `tools/`
are only for reproducing historical evidence in isolated scratch space.
Neither the build nor the verification path requires external repositories.
