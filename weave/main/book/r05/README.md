# Read AΩD Main with a|Ω

Start with **§5 Sweep**. The first table reads the paper’s own `native motion` declaration. Switch from **Moving** to **Core**. Both start with the same four vertices. On the same 21 alternatives the crossing count stays at 6. The moving set loses 0000 and gains 0100. Its net outward occupancy changes from 6 to 7.

Open **Inspect 21 passages** and follow the three highlighted events. Events 221 and 225 reach 0000 through two different occurrences. Each loses membership. Event 155 reaches 0100 and gains membership. The signed sweep is −1. The complement gives −7 and the whole system gives 0. The reader retains the identities even when both endpoints agree.

## What is being measured

For a committed occurrence from u to v, read x and y as the old memberships of u and v. Read z as the new membership of v. The three differences are

- Crossing, x − y
- Sweep, z − y
- Outward occupancy, x − z

[transport.ao](transport.ao) independently folds the signed endpoints inside the old set and the subset facing outside. Both totals are 6 in the moving example. Each internal incidence has its opposite, including the two ends of a stay. The internal total vanishes. This finite cancellation is the Stokes check on these channels. There is no Stokes update in the carrier.

The recorded occupancy histogram supplies an independent representation of the same run. [measures.ao](measures.ao) weights its bins by the observed multiplicities. `movingAccount` obtains 7/21 = 1/3 per alternative. The paper supplies no separate emission witness here. Manual I’s RC-032 also gives 7, this time from 8 − 3 + 2 in its own units. The port read in the tesseract has its own receiver and timing. The three scopes remain separate.

The Appendix G link opens `stokesVector`. That study supplies named components as a premise. Both sums are {first: 0, second: 6}. Omit the second outlet and the residual becomes {first: −3, second: 2}. The observer is sensitive to the omission. It cannot certify the physical completeness of an arbitrary choice of channels.

## Reading the rest of Main

- **§4 Traversal** opens `conditionHOne`. Of 96 row occurrences, 40 traverse and 56 stay. The observed fraction is 5/12. Conditioning on a traversal gives 40/40. Open the tesseract to see individual occurrences and their continuation weights. The two weightings and history comparisons share one 681-row event relation with the algebra.
- In **§2**, find `cadence` and follow the returns read. The chosen history closes at cuts 3, 7 and 12. The first tip establishes the origin. The gaps are 4 and 5. [returns.ao](returns.ao) uses ancestry, return identity and shared seals. A matching display or trit does not merge two events.
- In **§6** open the tower scene. The upper fold has 10,822 certified closures among 21,354 attempts. The selection follows the two child owners.
- The index covers sections 1–7 and Appendices A–J. Select **Concepts** to follow the 104 concepts and their 141 immediate prerequisite edges. Source labels and printed cross-references remain distinct from these edges. Weave 05 calls `nullSameness` an `axiom`. That word classifies a manuscript block. Renaming the concept consistently changes no carrier observation or calculation. The code makes no claim to derive a particular apparatus or boundary from Null.
- Filter the studies by basis. The manuscript contains 24 native studies, 38 conditional studies, 9 identities and 20 model studies. A conditional calculation can combine a native read with a declared premise. A successful check certifies the calculation under those premises.
- Of 288 equation blocks, 71 have a study attached directly to a label in that block. The other 217 are listed under **No direct study**. Some studies attach to headings or other passages. A link does not establish a proof of a displayed equation. `equations.tsv` lists every equation, its location and the directly attached studies.

## Run from the source root

Use the native Rust workspace on Linux x86-64. The reader has only local dependencies. Use a new output directory for each export.

~~~sh
export CARGO_NET_OFFLINE=true
export CARGO_TARGET_DIR="$PWD/target-main"
cargo build --release --locked --offline --manifest-path manual1/engine/Cargo.toml --bin ao
a="$CARGO_TARGET_DIR/release/ao"
"$a" book AOD.ao result
"$a" book serve AOD.ao
~~~

The second command prints a loopback URL. Open it locally and edit the file in your own editor. The server watches the paper, re-evaluates the edition on each settled save, and keeps the last verified page if an edit fails. It accepts read requests only. The offline export opens directly and has no polling. Both versions present the completed native readings. The tesseract can replay its cuts independently of paper edits.

For the matched edit, copy the paper. In the motion declaration replace both `move moving OLD -> NEW` and `move exterior OLD -> NEW` by `region moving OLD` and `region exterior OLD`, keeping each old set. The fixed read should recover 6 with the same 168 old endpoint records. The other 90 studies should remain unchanged.

The command writes the source extracts, unmodified carrier output, named fact bindings, study receipts, concept edges, equation index, interactive HTML and 40 inert print inputs. The Typst source tree is under `print/`. Its 39 Typst files match the supplied aod-lint snapshot. The bibliography and all Typst inputs match the frozen print manifest. No print compiler runs. The A4 link in the reader points to the existing Weave 05 edition.

## Verification and transfer

~~~sh
sh main/book/r05/replay.sh /tmp/ao-main-new /path/to/retained
~~~

Omit the second argument to create the receiver states anew. This longer replay uses `JOBS` parallel workers, default 2. It needs Rust, Cargo, a native linker, standard GNU utilities, a POSIX shell and Node with built-in fetch. Node runs the independent tests. Neither Python nor SymPy is involved. For only the transfer, run

~~~sh
JOBS=4 sh main/book/r05/respool.sh "$a" AOD.ao retained
sh main/book/r05/unspool.sh "$a" retained recovered
cmp AOD.ao recovered/AOD.ao
~~~

The receiver accepts up to 65,536 bytes at once. The external transport segments the 541,386 bytes into 34 ordered pieces of at most 16 KiB. It uses owner 31 and scopes 5001–5034. Each byte goes through the R02 receiver. The transport can split a multibyte character. The reader decodes the reassembled sequence only after recovery. This tests preservation of the entire source, including Unicode, layout, drawing definitions and bibliography. The segment count orders the states and the delivery log records the run. The receiver needs no original paper, historic results or study values.

## Scope and limits

The native reader implements the Weave 05 manuscript profile, including its eight named native bindings. It accepts edits consistent with those observation contracts. Changing the profile or sensor topology can require a new binding. Observer plans are compiled into the binary. Rebuild it to change the plans. Rust supplies the syntax, checked arithmetic, validation and native stream adapters. The authored folds, selections, comparisons and studies are in a|Ω. Rust also validates the signs, projections, clips and carrier certificates before exposing them. There are no new admission, gate, emission or return rules.

The study evaluator uses exact reduced ratios backed by checked i128 operations and up to 32 named components. This is narrower than the earlier 1024-bit publication profile. Unsupported and overflowing values fail the read. The tests cover every existing study, including all 360 output expressions and 341 checks. They exercise the offline DOM in Node and the actual loopback service. Browser painting, hard realtime deadlines and physical validation are outside that evidence.
