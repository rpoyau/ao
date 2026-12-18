# R04 · Moving boundaries on §4

Start on **Moving boundary** at cut 4. Both regions contain five vertices. The centre moves from 0011 to 0010. The old boundary gives +2. The new region gains one occupied endpoint on balance, leaving +1 outward relative to the moving region. Choose **Inspect prior Stokes** to open the eight cancelling pairs behind the old boundary sum. Return to **Moving boundary** and filter the twelve events.

| Occurrence | Step | Crossing | Sweep | Relative | What changed |
|---|---|---:|---:|---:|---|
| 2484 | 0000 → 0000 | 0 | +1 | −1 | An entering vertex contains a stationary hinge. |
| 2531 | 0001 → 0000 | +1 | +1 | 0 | The boundary moves with the arrival. |
| 2540 | 0001 → 0001 | 0 | −1 | +1 | A stationary dwell leaves with its vertex. |

Select 2484 and follow its ancestors. Its parent 225 and the earlier event 221 both reach 0000 from 0001. Their return flags differ. The new membership at cut 3 is the old membership at cut 4. For 2484 the two sweep contributions have opposite signs. The relative sum on (0,4] is zero even though the final contribution is −1.

## Where the cancellation comes from

Take a single occurrence with directed endpoints u and v. Write a and b for the old and new indicator functions of a region. Each occurrence contributes +1 at its source and −1 at its target, independently of token polarity. These are choices of orientation, unit and observation. The already committed events supply the pairings.

The incidence sum inside the old region equals the sum over edges crossing its boundary because the two ends of each internal occurrence cancel. A stationary occurrence still has both ends. Changing membership at the destination introduces a separate difference. In [atlas.ao](atlas.ao) the three reads are computed separately.

| Read | Expression |
|---|---|
| Crossing X | a(u) − a(v) |
| Signed sweep S | b(v) − a(v) |
| Outward occupancy Y | a(u) − b(v) |

The relation X − S = Y follows by cancelling the two a(v) terms. Repeating the argument on an actual chain of parent IDs cancels each intermediate membership. The surviving terms are the initial and final indicators. The native `trail` fold performs this window calculation independently for every ID. Summing across the changing population of a branching frontier would count shared ancestors multiple times.

**The scope of this result is finite incidence.** No Stokes update enters the carrier. The observation says nothing by itself about physical pressure, actual emission, a continuous limit or universal dynamics.

## What the language needed

The observer accepts `scope atlas moving` and a single ordered declaration in that scope.

~~~text
move route through 0000 0001 0001 0011 0010 0000 0001 0011 0010
~~~

The first centre belongs to cut zero. The remaining centres specify cuts 1 through 8. A shorter scan uses the matching prefix. These observation centres may repeat or jump. They impose no traversal on a carrier. The default route is an illustrative observer choice. It includes a fixed step, a reversal and a moving region of equal size.

The same `regions` relation supplies the old and new sets. The default selects Q₄ vertices at distance less than two from the centre. Each chart has 16 possible centres. The existing `pairs`, `link`, `zeroLink`, `calc` and `fold` operations suffice for the rest.

- `transport` groups matching endpoint tests by cut, old centre, new centre and directed edge. The count includes repeated occurrences. The original IDs, signs, statuses and histories remain in `events`.
- `motion` reads old and new incidence counts separately, verifies the crossing and complementary balances and retains all 256 choices per cut. Signed sweep may be negative.
- `trail` projects the declared route onto each lineage. Interactive edits update the adjacent cut and show the revised terms along the chain. The aggregate for a prefix is displayed only when it still follows the declared route. Edit the route in the live source to recompute every aggregate.
- **At cut** keeps earlier observations free of the terminal polynomial and horizon weights. The independent bench and the supplied manual record have their own scopes and clocks.

## Three different kinds of evidence

The §4 event schema contains no emission record. The viewer says **Unwitnessed** and reports only Y in occupancy units. A crossing, a lost membership, an exposed inner lineage or a positive residual cannot certify a delivery.

The [Manual I control](../../../manual1/fields/current.ao) exchanges 0000 for 0100. The unchanged native program reads 21 alternatives on (2,3]. Crossing is 6 and signed sweep is −1. The relative count is +7, the exterior is −7 and the enclosing sum vanishes. The separate [RC-032 fixture](../../../lang/evidence/native.json) supplies weighted crossing records 3, 3, 2, sweep records 2, 1 and shedding records 1, 1. The observer reads only the three input lists and folds them in a|Ω. It obtains 8 − 3 + 2 = 7. The answer is numerically equal to the other reading. The two ledgers differ in their measures and their witnesses.

For native delivery, [port.ao](port.ao) declares a sender, a recipient and an E2 port. The existing conditional exclusive allocation experiment enumerates every compatible branch. It supplies an explicit closure cost. The positive example uses cost 6. On one of 21 terminal alternatives the sender records `+1,0_H,-1`, the parent returns at 3, the fold issues at 4 and the recipient takes delivery at 5. Pressure is 9 and the delivered amount is 3. The same three tokens occur on the ancestry of §4 occurrence 225. The port-enabled sender has different admissible continuations. No bench ID is a §4 ID.

The producer checks the return, port, envelope and matching delivery digest before export. [emissions.ao](emissions.ao) reads this independent scope with the same relation machinery. The fold groups exo amounts by issue cut, receipt cut and recipient. Terminal alternatives are counted separately. Their sum is a tally across alternatives, never a claim of simultaneous delivery. The reader checks structure, amounts and coverage. A detached TSV alone cannot establish who produced it. A zero count under an unbound allocation describes the absence of committed receipts. No missing transfer is assigned a value.

## Live use from the source root

~~~sh
d=$(mktemp -d)
export CARGO_TARGET_DIR="$d/target" CARGO_HOME="$d/home" RUSTFLAGS=-Dwarnings
cargo build --release --locked --offline --manifest-path manual1/engine/Cargo.toml --bin ao
ao="$CARGO_TARGET_DIR/release/ao"
j=main/book/r04
"$ao" delivery "$j/port.ao" seeds 3 6 >"$d/links.tsv"
"$ao" jitui serve "$j/atlas.ao" --receipts "$d/links.tsv" "$j/emissions.ao" AOD.ao main/book/r01/section4.ao
~~~

Open the printed loopback address on the same machine. The live observer watches all selected files. Replace the final two operands with `--state ../states/section4.aor 31:4` for a retained reading. Omit the two-file `--receipts` option for the occupancy study alone. Replace `serve` with `data` or `export` for a JSON receipt or self-contained interactive HTML on stdout.

To change the demonstration, replace the TSV atomically after running the producer with `seeds 3 9`, `seeds 3 unbound`, `seeds 4 9` or `seeds 5 12`. The first two controls have no deliveries. The last two add one and two dwells respectively. No extrapolation beyond a terminal single-hop delivery is accepted. The observer checks exact input bytes before reusing a base for new receipts. A route or state change rebuilds the base. Invalid revisions leave the previous verified view available.

This is live observation of files with local playback of sealed cuts. It has no hard real-time guarantee. Input scanning, the settling interval, native evaluation, polling and browser painting are distinct costs. The display uses HTML, SVG and JavaScript. The reference reader is Rust. The authored calculations are a|Ω. Neither Python nor SymPy participates.

## Reproduce

~~~sh
sh main/book/r04/replay.sh "$d/replay" ../states
~~~

Omitting the state directory first runs the R02 producer. The locked build and Node standard-library checks validate fixed and moving incidences, all individual lineage windows, matched same-total damage, RC-032, the existing native probe and six bench settings. A DOM test double exercises every pair of centres for both inputs. Live tests start actual localhost servers, replace private test copies, check refusal and restore the original revisions. Display tests exclude browser composition and frame rate.
