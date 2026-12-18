# R03 · A live observer for §4

Start with [atlas.ao](atlas.ao). It extends the already evaluated tables in [section4.ao](../r01/section4.ao) with one observer scope. Algebraic terms, transition laws, ancestry and a finite boundary reading share one event relation.

## Run

Run these commands from the source root. The native executable is built offline from the reader manifest and its local crates. The Linux x86-64 release supplied in the distribution can also run directly.

~~~sh
d=$(mktemp -d)
export CARGO_TARGET_DIR="$d/target" CARGO_HOME="$d/home" RUSTFLAGS=-Dwarnings
cargo build --locked --offline --release --manifest-path manual1/engine/Cargo.toml --bin ao
ao="$CARGO_TARGET_DIR/release/ao"
v=main/book/r03/atlas.ao
"$ao" jitui serve "$v" AOD.ao main/book/r01/section4.ao
~~~

Open the printed loopback URL in a browser on that machine. The server observes the selected files until interrupted. To work after the sender has disconnected, supply the retained state and its local owner and scope instead. The example assumes the distribution's states folder is next to the source root.

~~~sh
"$ao" jitui serve "$v" --state ../states/section4.aor 31:4
"$ao" jitui export "$v" --state ../states/section4.aor 31:4 > "$d/section4.html"
"$ao" jitui data "$v" --state ../states/section4.aor 31:4 > "$d/section4.json"
~~~

`serve` watches the view and the supplied inputs. `export` emits an interactive self-contained HTML snapshot. `data` emits the same committed frame stream and the typed layout receipt as JSON. The legacy two-argument `jitui FILE` entry point remains available.

## What forced the new syntax

A vertex identifies a place on the base chart. It cannot distinguish two arrivals with the same prior vertex sequence. At cut 4, the arrivals 1674 and 1678 share the same projected destination and carry opposite tokens. Each contributes 28 terminal paths, and only the second has a tip. Folding by vertex alone would lose the reason for their signed cancellation. A further loss occurs if histories with the same endpoint are treated as one Markov state.

The two new operations are read-only. The remaining work uses the existing `relation`, `calc`, `link`, `where`, `fold`, `zeroLink`, `check` and `observe` operations. For this first profile the receiver expects the named outputs in the supplied view. It rejects an incomplete projection.

~~~text
relation addresses = events nest points by path after radix 24
relation marks = addresses link weighted on id take paths
relation origins = forms link points on before=vertex take x y
relation labels = laws link points on after=vertex take x y
~~~

The existing native Q₄ types expose `sites` and all ordered `distances`. The view projects four binary coordinates to two exact integer coordinates, then selects each of the 32 Hamming-one edges once. Thin wires indicate support only. The graph implies no filled faces or extra motion. The linear coefficients and the inset ratio are presentation choices. No pixel appears in the authored source. An axis reflection changes the geometry while leaving every event and conditional unchanged.

For an ordered prior path, start with centre numerator zero and denominator one. For every vertex v the next numerator is `radix × numerator + point(v)` in each dimension, and the next denominator is `radix × denominator`. Apply the same operation to the destination to get the child centre. Repeating a vertex advances the address while leaving the base point fixed. The carrier records hinge and dwell separately. Shared prefixes share their inset and preserve their different occurrence IDs. The compiler rejects coincident sites, overlapping recursive boxes, overflow and a wrong nesting target. The display uses exact integer address differences before conversion to local screen coordinates.

## Reading the two measures

The initial history comes from the existing visible-law discrepancy witness. The selected prior sequence is shown below the tesseract. The graph marks its previous steps, the available outgoing events and a local chart at each destination. The exact numerator term and probability sit beside that destination. Select a destination to unfold one level when an observed continuation is available. Select a prior address to fold back, or choose any history in the current cut. Select an occurrence to follow its parent IDs.

| Prior sequence at cut 4 | Terminal polynomial | Immediate polynomial | Terminal mass at 0001 | Immediate mass at 0001 |
|---|---|---|---|---|
| 0000,0001,0011,0011 | 56x + 43y | 2x + y | 56/99 | 2/3 |
| 0000,0001,0001,0011 | 86y | 2y | 0/86 | 0/2 |

Use **Same vertex** to compare these histories. A missing destination in a supported row has zero mass. An unsupported conditioning row supplies no law. Both histories end at 0011 and give different next-vertex laws. This is a concrete failure of the vertex-only projection. The chosen measure and the retained distinctions matter.

**At cut** hides horizon-dependent results until the final seal. **Retrospective** attaches them to their own earlier cuts after the whole reading is verified. The client has the complete revision in memory. This is an observation filter, with no claim of secrecy or prediction. The display clock controls playback of finite alternatives. It creates no physical time, additional event, return or bip.

## Internal cancellation from incidence

~~~text
relation regions = distances where hops < 2
relation incidences = events orient regions
relation inside = incidences where inside == 1
relation crossing = inside where across == 1
relation internal = inside where across == 0
~~~

Each occurrence contributes a unit outward incidence at its source and an opposite incidence at its destination. The two incidences are keyed by cut, region, ID and side. This counting convention is explicit. The polarity of the fibre token is separate. A stationary hinge or dwell contributes opposing legs at the same vertex. No return or transition depends on this reading.

For a fixed region, an internal occurrence has both legs inside. A crossing has one. Summing all inside legs therefore gives the signed crossing sum. The check compares independently collected sums. A second check verifies every channel before collection and independently counts directed membership changes. Deleting both legs of a cancelling pair still fails, even with identical scalar totals.

Choose **Finite Stokes** and select any centre. At cut 4 the radius-one region around 0011 contains 18 incident ends. Its 16 internal legs cancel, leaving two outward crossings. At cut 8, 0000, 0001 and 0011 give +44, 0 and +36 respectively. **Interior pairs** exposes the contributing IDs. Each selection is a fixed-region comparison over the whole cut. A moving control volume would additionally need sweep accounting. The result is the finite incidence identity for the declared observable, independent of the paper's more specific flux models.

## Runtime boundary and checks

The Rust reference reader evaluates the a|Ω relations and validates the charts. It can read a paper directly or reconstruct the plan and histories from R02, with the independently recovered expressions checked before publication. The HTML, SVG and JavaScript display adapter supplies screen mapping, text, hit testing, view selection, playback and a short camera transition. It performs no carrier admission, probability fitting, symbolic simplification or boundary summation. A redraw uses the cached revision. The current file watcher recomputes a complete candidate after input edits. The source route executes the finite scene again on rebuild. The retained route needs no scene.

The local server binds a new IPv4 loopback port, allows only the page, a no-content icon and revision reads, and validates Host and Origin. Use it on a trusted machine. It checks file identity every 50 ms, waits at least 90 ms after an edit and validates before replacing the last revision. The live client checks for changes every 450 ms. Invalid files preserve the prior display. Versions are change identifiers, with no authentication implied. The sender and display need no remote services or third-party assets.

To replay with the distributed states, use a fresh output directory. Without the second argument the script also runs the complete R02 producer.

~~~sh
sh main/book/r03/replay.sh "$d/results" ../states
~~~

The tests use the locked native Rust build, shell and Node.js standard library. Node is for independent verification. A separate observer enumerates ancestry, terms, conditional rows, chart addresses and directed crossings. The surface test runs the generated client against a DOM test double. Its time measures string assembly only. The loopback test makes actual HTTP requests and atomically edits temporary copies of the source and states. No Python, SymPy, browser automation library or external display service is required by the replay.
