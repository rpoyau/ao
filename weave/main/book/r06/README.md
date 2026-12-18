# R06 · AΩD Main in a|Ω

Start with **Stokes** in the reader. At cut 3 the moving region contains 20 ends. Fourteen are internal. The two signs on each internal occurrence cancel and the six outward contributions survive. The exterior gives −6, and the whole system gives zero. The same calculation done by vertex agrees with a direct sum over the cut in all four regions. Removing just the positive outlet at vertex 0011, occurrence `motion/146`, leaves a defect of one. Open **§5 Sweep** to see the separate membership correction. In this scene crossing is 6, sweep is −1 and relative outward is 7. The separate delivery receipt has its own carrier and boundary. It must not be added again.

## How to read the result

The Weave 05 file `AOD.ao` stays byte-identical. Its 91 earlier studies link directly to 71 of 288 displays. The seven files here supply one explicit a|Ω reading for each of the remaining 217, including the unnumbered displays. Choose **R06 · Readings**, filter by basis or scope and follow an input back to the reading that introduced it. The reader shows the source, the premises, each output and the limit of the claim. The scene remains blind to all such readings.

| Basis | New blocks | What the checks establish |
|---|---:|---|
| Native | 41 | A projection of the current finite observations, with a dependency on an observed table or fact |
| Identity | 19 | Exact equality in the stated polynomial domain or on the indicated finite support |
| Definition | 44 | A chosen name, ordered construction or convention has the declared projections |
| Conditional | 75 | A consequence with explicit assumptions, choices or required witnesses |
| Model | 38 | An example representation, parametrization or comparison on an explicitly chosen domain |

The source graph answers a different question. Of the 217 readings, 185 reach at least one observer table or native fact directly or through earlier readings. Another 15 reach earlier study givens only. The remaining 17 use local symbols or premises alone. A dependency can supply only one part of a construction. For instance, returning a fold supplies a certificate but leaves two unbound slots in `eq:awareness-carriage`. That reading stays conditional. An unobserved slot does not count as zero.

These are hand-authored mathematical readings. A SHA-256 binding identifies each complete printed display and the shared preamble and schema. The compiler checks the submitted relations and the coverage of those bindings. It cannot infer the meaning of arbitrary Typst, certify that a chosen encoding is unique, or turn a finite example into a general proof. Changes in the surrounding prose still need review. A change to the bound source requires review of the affected plans and an explicit update to `bindings.tsv` before compilation. A renamed or changed display cannot silently reuse the old reading.

## Follow a relation

| Plan | Blocks | Starting points |
|---|---:|---|
| [origin.ao](origin.ao) | 39 | Null presentations, event identities, hinge order, certified recurrence and retained starts |
| [wave.ao](wave.ao) | 36 | Returned durations, packet roles, contact histories, cadence and nested cuts |
| [flux.ao](flux.ao) | 40 | Incidence signs, directed pressure, cancellation and missing-outlet tests |
| [shed.ao](shed.ao) | 33 | Participation, surplus, transported packets, receiver alternatives, folds and outer returns |
| [spectral.ao](spectral.ao) | 32 | The Manual ring, eleven bins, four-point spectrum and a product of two two-point cycles |
| [observer.ao](observer.ao) | 7 | Matched removal, finite law, observation map and conditional clock conversion |
| [appendix.ao](appendix.ao) | 30 | Ordered motif structure, branch multiplicity, retained histories, duration and clipping |

Three ways to inspect the limits of a claim follow.

- **Cadence.** In `eq:cadence-ratio` the two histories have tips at (3, 9) and (3, 6, 9). The common first tip gives the retained origin. The remaining counts give 1/2 in one direction and 2 in the other. The two gap lists are (6) and (3, 3). No fixed transit time is supplied.
- **Spectral.** The ring profile comes from `manual1/gates/ring.ao`. Its pair projection needs the declared unit weights. The spectral construction works with independent symbolic real and imaginary parts on a four-point cycle and recovers a separate finite recurrence trace with its occurrence labels. Product factorization uses two two-point cycles. This is finite evidence for the stated specializations. The general Fourier family and the choice of a physical ring remain outside this check.
- **Measurement.** For equal weights on 21 moving passages, the crossing and sweep means are 2/7 and −1/21. Direct centering and the raw moments agree on covariance 2/147. The weight choice is explicit. A clock map further needs gains, endpoint fractions and a reference. Changing only the initial fraction from 1/4 to 1/8 changes two readings. It leaves the preceding observations unchanged. The example does not calibrate a bip to SI time.

## Language and execution

Every file starts with `scope NAME` and closes with `end`. Each `derive <block-id> as BASIS` ends separately. Its three quoted fields `name`, `premise` and `limit` precede the executable statements. Earlier bindings remain visible in that scope. There is no forward reference across scopes. Declarations are single-assignment. There is no command here that writes into an execution. The new grammar is confined to book observations.

~~~ao
derive <eq:afc-stokes-used> as native
  name "Separate internal and crossing occurrences"
  premise "Use the retained ends and their vertex counts from the previous reading."
  limit "A finite signed occupancy calculation on the declared cut."
  relation internal = insideEnds where across == 0
  relation cutEnds = insideEnds where across == 1
  relation volume = byVertex fold by k region sum divValue as divergence sum degree as nEnds
  relation interior = internal fold by k region sum side as within count as legs
  relation surface = cutEnds fold by k region sum side as boundary count as crossings
  relation split = volume zeroLink interior on k region take within legs
  relation stokes = split zeroLink surface on k region take boundary crossings
  verify stokes nEnds == legs + crossings
  verify stokes divergence == within + boundary
  verify stokes within == 0
  verify stokes divergence == boundary
  observe stokes k region nEnds legs crossings divergence within boundary
end
~~~

This excerpt needs the preceding bindings in [flux.ao](flux.ao). It uses the existing finite relations. A missing surface for the whole system is filled by the explicit zero join. Checking an empty table directly fails.

| Need | Syntax and meaning |
|---|---|
| Preserve identity | `pick a = row.id` retains a singleton cell with its kind and producer namespace. `fact` accepts integral singletons or counts. Arithmetic cannot consume an opaque occurrence. |
| Retain order | `record q = Return(a, b)` constructs a tagged, ordered product. `part x = q.1` and `arity n = q` project it. `require` compares complete structures. The tag and fields participate in equality. Constructors have no global schema or inferred physical semantics. |
| Read membership | `select live = family by u v` needs one binary membership per member and preserves order and repetitions. `without rest = family except a` removes exactly one unambiguous match. Ambiguous or missing removals fail. |
| State the basis | `given` accepts typed premises, `@fact` and `@study.input`. `symbol` introduces formal indeterminates. `mark` can assign distinct symbolic weights to numeric sites and must cover the observed numeric support. |
| Compute and check | `calc` and `check` use checked i128 rational coefficients. `abs` requires an orderable scalar. `div` and `mod` use positive integral periods and Euclidean remainders. `eq` tests exact equality of compatible values. A row calculation or `verify` can read previous scalars. Local columns mask outer names. |

The Rust reader imports validated scenes, binds their typed columns and executes a|Ω statements. The equation plans hold the mathematical constructions. There is no equation-ID dispatch to a formula in the reader. Exact arithmetic fails on unsupported operations or overflow. The expression fragment cannot solve arbitrary symbolic systems. Browser JavaScript displays completed observations and Node verifies artifacts and controls. Neither supplies the engine with computed outcomes.

## Reproduction

From the source root, use a new destination. The optional second argument points to the 34 retained R02 segments. Omit it to respool the manuscript from scratch.

~~~sh
d=$(mktemp -d)
sh main/book/r06/replay.sh "$d/replay" ../retained
a=$d/replay/target/release/ao
"$a" book AOD.ao "$d/edition" --derive main/book/r06
"$a" book serve AOD.ao --derive main/book/r06
~~~

Without `--derive` the native receiver uses its compiled copy of the same seven plans. With it the local reader watches the manuscript and all seven files. Invalid changes keep the last valid page. The server listens on loopback. To experiment, use a disposable copy of the plans and leave the supplied evidence untouched.

See `coverage.tsv` for the full paper in order, `dependencies.tsv` for direct reading dependencies, `derivations.tsv` for the 3,230 evaluated statements and `coverage-counts.tsv` for the 986 new checks. `equations.tsv` preserves the previous direct-study index. `book.json` and `Main.html` expose the integrated edition. The two views of coverage intentionally answer different questions.

The replay compares locked offline debug and release builds, the exact print inputs, the preceding R05 tests, the embedded and editable plans, a receiver with only the retained states and compiled program, and targeted mutations. The HTML control tests use a simulated DOM. They do not verify browser painting, typesetting or response latency. No PDF is built.
