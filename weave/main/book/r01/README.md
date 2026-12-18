# One committed relation, two readings

This is the first executable slice of R01. The program in `section4.ao` binds the original `transition` declaration in AOD.ao and executes the paper’s own `conditionHOne`, `memoryIncidence`, `traversalSupport`, `traversalMass` and `historyLaws` blocks. Change a formula in the paper to change the computation. Changing a caption has no effect.

## Run

Run from the repository root on Linux x86-64. The tested toolchain uses Rust and Cargo 1.100.1 and a native linker. The replay needs a POSIX shell, standard Unix utilities and awk. Supply a fresh output directory or omit it to use a temporary directory.

```sh
sh main/book/r01/replay.sh
```

For the calculation alone, use the native reader manifest. The legacy repository root build and publication launcher still use the old toolchain. They are outside this entry point.

```sh
out=$(mktemp -d)
export CARGO_TARGET_DIR="$out/target" CARGO_HOME="$out/home" RUSTFLAGS="-Dwarnings"
cargo build --offline --locked --release --manifest-path manual1/engine/Cargo.toml --bin ao
"$CARGO_TARGET_DIR/release/ao" read AOD.ao main/book/r01/section4.ao > "$out/transition.tsv"
```

The executable takes two a|Ω source files. It has no runtime option to load a saved answer, external kernel, prefix file or expected test result. The independent awk counter is used only after the producer has exited. Tests use the original scope, a changed horizon, a four-vertex boundary, reversed preparation and a different signed axis.

## Why the extra syntax was needed

The paper divides `forward` by `rowCount`, yet that expression by itself leaves both inputs unbound. The missing operation was to select and count a finite relation while keeping occurrence identity. The first two lines below retain the original counts even when the reverse family has many occurrences.

```text
relation support = moving fold by k before after count as multiplicity
relation reciprocal = support matching support on k before=after after=before
relation pair = reciprocal first -k before after
```

The last line declares the paper’s tie-break. Choose the latest cut, then the first pair in ascending vertex order. A selected pair with 40 forward and 76 reverse events has 40 forward occurrences. A Cartesian product would falsely yield 3,040. The theorem, observed values and study names do not enter the selection machinery.

## Finite read scope

One `scope NAME` names the native block. The existing carrier runs to completion before the plan receives control. The only starting relations are the following.

| Input | Meaning |
|---|---|
| events | Unique occurrence and parent IDs, cut, token, projected sign, endpoints, tip, bip, flip and visible vertex sequence through the parent |
| ancestry | Each occurrence paired with itself and each positive-cut ancestor in the same run |
| window | The declared terminal cut |

IDs are opaque and local to this scope. The reader validates role, axis, endpoints, ancestry and flag shape. It never reconstructs the admission or return rule. The carrier alone supplies the gates. The reader has no operation that can write to a live scope. Ancestry consumes at most one pair per occurrence per positive ancestral cut. Full local execution is limited to eight cuts in the existing scene implementation.

### Operations used here

| Form | Semantics |
|---|---|
| `relation R = S where ...` | Retain occurrences meeting typed comparisons. A selector such as `pair.k` needs exactly one row. |
| `first -k before after` | Choose one unique ordered minimum. The minus reverses the cut order. An unresolved tie fails. |
| `matching T on ...` | Require a matching witness. Preserve the multiplicity of S. |
| `link T on ... take ...` | Resolve a unique match and extend the left row. A missing or ambiguous match fails. |
| `zeroLink` | Extend a missing numeric fold with zero. This explicitly counts no surviving horizon descendants. Never use it to invent an outgoing transition. |
| `fold by ... count as ... sum ... as ...` | Partition by a typed tuple. Count occurrences or add exact values in each group. |
| `mark after as letter ...` | Assign an injective commuting symbol to each projected vertex. Unnamed vertices use v followed by their digits. Only the read scope sees these labels. |
| `calc` and `check` | Evaluate exact expressions over numerical columns or paper bindings. A relation check must hold on every row of nonempty support. |
| `fact` and `study` | Export a count or unique integer, then resolve and execute a named study with those facts. A missing input or failed check aborts the receipt. |
| `audit ... by ... across ...` | Compare representatives in each group. The indexed form compares integer fractions exactly. The response form checks whether a tuple is determined. |
| `observe` | Emit a projection. It cannot feed a value to the carrier. |

An audit requires complete rows on positive conditioning support. Absent destinations in such a row have zero mass. An absent row supplies no law. The first discrepancy supplies a witness, with larger probability first at that coordinate. The four integer fields of its witness relation let the paper compute its own cross-product residual. A successful equality audit has no discrepancy to bind. A study requiring one then remains unbound.

## Where the two readings meet

At cut k the earlier visible path stops immediately before the event. Each child contributes one formal symbol for its destination. A second reading multiplies the symbol by the number of distinct compatible descendants that reach the declared horizon. The same key and terminal occurrence determine which suffix may be paired with which child. A signed reading applies the local orientation. Its cancellations do not remove the original occurrences.

The program computes each unnormalized polynomial before collecting probabilities. Independently, it groups by destination, divides by the row mass and recomposes the symbolic expression. It checks equality coefficient by coefficient after clearing the denominator, and checks both totals against one. The direct counts pool child occurrences within a visible history. A uniform walk over locally available choices need not give those weights. The horizon interpretation is a retrospective conditional measure.

A second test groups individual parents by cut and candidate state. The same partition is applied to the next state. The matched-input tests keep the next token fixed and compare the full certificate flags. Agreement on destination mass is weaker than reconstructing a return.

## Reading the TSV

Every record begins with a tag. `binding` rows give the compiled read dependencies, result schemas and resolved paper inputs. `events` contains the original nine prefix fields after its tag. `sample` shows the contributing cut-4 edges, flags and suffix counts. The two occurrences behind the same arrival coefficient remain distinguishable there.

| Tag | Fields following the tag |
|---|---|
| forms | cut, prior visible path, horizon polynomial, direct polynomial, direct count, horizon mass |
| laws | cut, path, destination, direct numerator, direct denominator, direct probability, terminal numerator, terminal denominator, terminal probability |
| equivalence | cut, path, normalized horizon polynomial, normalized direct polynomial |
| residual | cut, path, nonzero signed horizon polynomial |
| audit | name, groups, groups with multiple representatives, disagreeing groups |
| witness | name, class, distinguishing coordinate, first representative, numerator and denominator, second representative, numerator and denominator, residual |
| verified | relation, number of rows tested, identity |
| calc / check | original study, binding and value or check result, original expression |

## Limits

The extension interprets finite reads through the Rust bootstrap. It uses the existing checked rational backend with reduced i128 components. Polynomial products are commutative only after projection. The implementation bounds degree, term count and input size, rejects symbolic divisors and refuses overflow and undefined powers. It accepts integer powers from zero through 64, subject to a polynomial degree bound of 32, and refuses zero to zero. Its limits are independent of the legacy publication engine.

Only the selected local scene and study subset use this path. The full publication reader, text retention, self-hosting and cross-target equivalence remain separate work. None of the results establishes a universal Markov law or derives a probability measure without stating a counting convention.
