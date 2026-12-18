# R02 · What survives the return?

The word test and the §4 reader use the same receiver. The source of a distinction is a measured relationship between received legs. An external sensor assigns a spelling to that distinction. The substrate runs the ordinary local and nested contacts. It has no character labels, lookup for words, algebraic answer, chosen walk or probability law.

## Run the experiment

From the repository root, with Rust, Cargo, a native linker, POSIX shell and standard utilities including awk, run the locked replay. The output directory must be new. The script builds only the standalone native reader, offline. No Python or SymPy is used.

~~~sh
sh main/book/r02/replay.sh /tmp/ao-r02-run
ao=/tmp/ao-r02-run/target/release/ao
r=main/book/r02/receiver.ao
"$ao" motifs "$r"
printf Kai | "$ao" respool "$r" 31:4 kai.aor
printf Kae | "$ao" respool "$r" 31:4 kae.aor
"$ao" unspool kai.aor 31:4 inspect
"$ao" unspool kae.aor 31:4
"$ao" respool "$r" 31:4 section.aor AOD.ao main/book/r01/section4.ao
"$ao" unspool section.aor 31:4 expressions
"$ao" unspool section.aor 31:4 frames
~~~

`respool` receives from the host into a new snapshot. `unspool` exposes retained content. The older static adapter API names these directions from the host side. The CLI takes positive owner and scope numbers, here 31 and 4. These are local read boundaries. Reusing a filename for a new transfer fails.

## How the language changed

In [receiver.ao](receiver.ao), four `initial … ±1` declarations are sensor sockets for an E1 contrast. Receiver mode uses the existing live parser for the topology, strips the placeholder seeds before mounting and requires exactly four different leaf owners. `a ++ b` and `x ++ y` keep their ordered child roles. Their receivers must supply fresh legs for `ab ++ xy`. All three contacts have directed RCD declarations. The substrate decides whether contact and return occur.

Once a candidate closes, the reader walks the actual source links and checks owner, site, port, emission, receipt, hinge, child tip and the subsequent outer return. The four outward signs come from this history. Each outer alternative has its own read scope.

~~~text
scope returns
  relation peers = legs pairs legs on outward take mate=port
  relation links = peers where port != mate
  observe links port mate
end
~~~

The new `pairs` operation in the R01 relation engine preserves **every matching pair of occurrences**. `matching` only answers existence. `link` requires a unique match per key. Neither could express this self-join. Here it gives, for a balanced arrival, eight ordered pairs including four self-pairs. The second relation discards the four self-pairs. Each remaining port must have exactly one reciprocal partner. Removing the filter, changing its key or requiring a unique join breaks the transfer. No per-word syntax, host array or encoding operation enters the authored relation.

This is a narrow receiver profile. `scope returns` admits finite `relation` declarations and one two-column `observe`. Its `legs` input has opaque port IDs and numerical outward signs. The receiver derives these relations for each actual return. The ordinary `read` command also accepts `pairs`. The two new sensor constructs are scoped to receiver mode. The paper, R01 plan and all six substrate crates remain unchanged.

## Discovery and refusal

The ordered ports are indexed from zero in the order a, b, x, y. A row `2301` means 0 is linked to 2 and 1 to 3, with both reverse links present. A global sign reversal preserves the whole row. Discovery enumerates all 16 inputs before sending the test words. Calibration requires exactly two complementary orientations per class. Each subsequent trit uses a fresh fabric with alternating orientation. Only the newly observed links reach the store.

| First port's partner | Matching | Example signs and inverse | External ternary position |
|---:|---|---|---:|
| 1 | 1032 | ++−− and −−++ | 0 |
| 2 | 2301 | +−+− and −+−+ | 1 |
| 3 | 3210 | +−−+ and −++− | 2 |

A matching carries no intrinsic Unicode meaning. The existing BETWEEN adapter gives six ordered base-three positions per octet, least significant first. The zero position travels through a full matching. Its survival is independent of how much dwell a return takes.

| Word | First occurrence | Second occurrence | Third occurrence |
|---|---|---|---|
| Kai | 012200 | 121010 | 022010 |
| Kae | 012200 | 121010 | 202010 |

Deleting zeros gives `221` for both endings. Keeping only their counts also loses the distinction. In a full octet sweep, deleting zero positions leaves only 63 classes. All 256 cold-cell payloads are distinct in the retained representation, even after excluding ordinal and checksum.

For the balanced input ++−− the live finite census gives the following results. The first two columns are the inner and outer comparison horizons.

| Inner | Outer | Leaf support | Direct products | Direct hits | Closed outer alternatives | Outer cuts | Outcome |
|---:|---:|---|---:|---:|---:|---|---|
| 2 | 12 | 1:1:6 | 4 | 0 | 0 | — | No contact |
| 4 | 8 | 1:1:6 | 72 | 4 | 0 | — | Missing outer certificate |
| 4 | 12 | 1:1:6 | 72 | 4 | 2 | 15–16 | 1032 |
| 5 | 12 | 1:1:6 | 314 | 12 | 18 | 15–17 | 1032 |
| 5 | 12 | 1;0;1:6 | 89,610 | 308 | 772 | 15–17 | Ambiguous |

In the last row, 276 closed alternatives lack a balanced partition. The three pairing counts are 424, 36 and 36. There are also 204 open direct cases and 1,542 open nested cases. No majority vote is permitted. A nonempty unanimous class with any open candidate is incomplete. The no-contact count on direct comparisons is products minus hits. Closed alternatives are different possible histories. They cannot be summed into bips or used to duplicate letters.

## What is retained

For each octet occurrence, a native committed carrier stores a leading hinge followed by six groups. Each group carries four directed mate references, each specified by the two left/right choices down the binary fold, then a closing hinge. The **55 non-dwell symbols** pack into 14 bytes. No raw adapter frame is inserted. A 32-entry page of the existing ternary trie is looked up in occurrence order, serialized and explicitly pruned to zero. The next page reuses the trie. The full immutable snapshot and input fields remain buffered in host memory during capture.

The cold format is versioned. Integers are little-endian.

| Field | Size |
|---|---:|
| Magic AO2 and version 1 | 4 bytes |
| Owner, scope | 4 bytes each |
| Schema, then field lengths | 1 byte then one or four 32-bit lengths |
| Consecutive ordinal starting at one, packed links | 4 + 14 bytes per occurrence |
| FNV-1a checksum over all preceding bytes | 8 bytes |

The bound is 65,536 octets combined. Storage grows linearly for this fixed-size profile. The extra link redundancy supports structural validation. The cold representation is a lossless encoding of the observed matchings. It omits absolute signs, source octets, sender seeds, word dictionaries, motion packets and per-step replay logs. It cannot reconstruct a unique original polarity or dwell schedule.

On recovery, each page is validated, inserted into a fresh trie, looked up, converted back through the external convention and pruned. Every field has one exact-length permit tied to the requested owner and scope, consumed once per recovery. A new invocation can read the same snapshot again. The local scope check and accidental-damage checksum provide no authentication, secrecy or global replay prevention. The removal control masks one committed cell, verifies an unrelated probe remains unchanged and then restores the same link.

## §4 and JITUI

The four retained fields are the exact plan, five selected study blocks with line positions, a structured occurrence relation, and a separate expression projection. The event field records cut buckets, occurrence and parent IDs, both vertices, signed token or hinge/dwell, tip, bip and flip. The initial scene is absent. On recovery the reader validates the event tree, rebuilds ancestry, runs the plan and studies over that relation, and only then compares the recovered expressions. Any disagreement suppresses output.

The default study read emits the complete R01 receipt. The `plan` and `studies` views expose source. `events` returns the compact binary field. Use `frames` for readable history. In `expressions` each seven-field TSV row gives cut, prior path with one hex digit per four-bit vertex, horizon expression, immediate expression, signed expression and the two normalized expressions. Scalar results follow. The path `0133` at cut 4 contains the two opposite arrivals 1674 and 1678 with 28 paths each, plus 43 dwell paths. Only 1678 is a tip. The signed zero still has two distinct witnesses.

The sender emits live `page` progress on stderr with receiver, field, completed and total octets. On success it emits `saved` with measured counts excluding calibration. These are transport checkpoints. The receiver's `frames` view is a **verified post-commit feed**. It is constructed once per read, so a UI can retain it and advance by sealed cut without repeating transport or computation on every repaint.

| Record | How to consume it |
|---|---|
| begin | Version, owner, scope, revision, scene and horizon identify the staged read. Treat the 64-bit revision as opaque text. |
| binding | Install global typed bindings. |
| cut, event, seal | Stage each occurrence by revision and ID. Link to its parent in that revision. The event row carries k, id, parent, token, before, after, tip, bip, flip and the visible path through the parent. Verify the count at each seal. |
| horizon, result | Only now attach retrospective rows to their own cut, path and destination. Keep the original measure label. |
| commit | Verify the repeated header and counts of events, bindings and results before replacing the displayed revision. Discard interrupted feeds. |

[The sequential consumer](test/frames.awk) checks those boundaries independently. R02 leaves live layout, invalidation and the display clock to the JITUI work. The sender is a finite fresh-motif construction. Continuous recurrent storage, general self-hosting, arbitrary jitter tolerance and a display frame-rate guarantee remain open.
