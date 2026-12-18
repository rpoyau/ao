# R08 · A cut through Main

[Main.ao](../../../Main.ao) is the R08 edition. [AOD.ao](../../../AOD.ao) remains the frozen source for earlier replays. The same reader accepts both. The new edition begins with an unmarked baseline. The inherited label `eq:null-axiom` is kept for cross-references. There are zero `axiom` declarations.

## Read it in three moves

1. Start at **Null**. With no distinguished sites the domain of ordered pairs is empty. The first finite cut distinguishes an inside from its complement. Choosing memory and row weights adds a model. It takes only opposite signs on reversed pairs to cancel the interior.
2. Open **§4 Traversal** and compare the [Manual I experiment](../../../manual1/r08/README.md). Two parents have identical visible paths. Their equally weighted continuations both give $(x+2y)/3$. Keeping the same denominators and retaining fresh returns gives $y/3$ and $0$. Given arrival at $y$, the return probabilities are $1/2$ and $0$. The distinction survives in the retained starts.
3. Choose **Read the paper’s own links**. Each prerequisite points towards the concept that uses it. Choose a stage and expand an edge list. Choose **Figures** for the fifteen illustrations. The illustrated edition also shows the two Manual histories. The unillustrated live view exposes the current source and receipts after each accepted edit.

## The same cut, applied to the declarations

In `unit Book` the optional `inspect manuscript` block feeds the existing `derive` evaluator. The parser exposes term names, kinds, locations, directed prerequisites, motif positions, picture includes and drawing locations. The observation receives no carrier inputs or study facts. Its results never enter the eight native scenes.

~~~ao
relation outgoing = prerequisites fold by parent count as sent
relation incoming = prerequisites fold by child count as received
relation tail = terms zeroLink outgoing on term=parent take sent
relation degrees = tail zeroLink incoming on term=child take received
relation points = degrees calc divergence = sent - received
~~~

The other side joins each edge to both endpoint kinds and counts crossings. In the motif cut, closure → Monon enters, Dion → Duon stays inside, and Duon → slice flux leaves. All twelve internal links cancel. The 16 motifs have eight exits and nine entries. The sum of vertex divergences agrees at $-1$. This is the incidence of the manuscript's dependencies. It assigns no physical dynamics to terms. The baseline node is a name in the document. Its outgoing reference adds no relation to the unmarked domain.

The original order contained ten forward concept links. R08 moves existing declarations within their units. All 141 prerequisite links between the 104 concepts now point forward in reading order. The order check covers concept declarations. Prose, figures and the contents page may point ahead. A monon supplies a certified pivot. A Dion orders the signs. A forward fold carries the Duon current. A Duad records its seating. Recurrence, wavelet, packet, fusion and chain require their own evidence. Higher core names and enclosing seats are distinguished in §3 and Appendix B.

## Reproduce

Use x86-64 Linux with Rust and Cargo, Node.js 24, Git and a POSIX shell. Typst 0.15.1 enables both PDFs and illustrated HTML. All dependencies are local. Use the nested Cargo manifest for this reader.

~~~sh
d=$(mktemp -d)
sh main/book/r08/replay.sh "$d/replay"
~~~

The optional second argument is a directory containing the R08 receiver states. Without it, the script generates them. The old receiver still names its recovered text `AOD.ao`. The script compares its bytes with `Main.ao` before accepting the edition. The executable is `$d/replay/target/release/ao`. For a short run and an editable live copy, run these from the source root.

~~~sh
d=$(mktemp -d)
CARGO_TARGET_DIR="$d/target" cargo build --release --locked --offline --manifest-path manual1/engine/Cargo.toml --bin ao
bin="$d/target/release/ao"
"$bin" book Main.ao "$d/main"
sh manual1/r08/replay.sh "$bin" "$d/manual"
sh main/book/r08/print.sh "$d/main" "$d/manual" "$d/print"
"$bin" book serve Main.ao --derive main/book/r07
~~~

Use a fresh output directory for every build. The last command stays open until interrupted. The seven equation plans are still in [r07](../r07/). The self reading travels with the manuscript. Inspect `manuscript.tsv` for every statement and `concepts.tsv` for every edge. The JavaScript tests and presentation code consume the native outputs. No external algebra or stochastic solver is needed.

## What the checks establish

- In §§1–7 and A–J, 410 text blocks changed. Count whitespace-separated tokens in the text bodies, excluding full-line comments, block delimiters and separate displays. The count falls from 16,217 to 12,812. This includes inline Typst. It measures the size of the authored text blocks. Some short appendices grew to make assumptions explicit.
- All 91 studies, their 360 calculations and 341 checks agree with R07. The same 217 other readings give 1,127 checks. Those 217 include 44 definitions, 19 identities, 41 native readings, 75 conditional readings and 38 models. Their status has not been promoted.
- Of 288 displays, 287 are byte-identical. In the other, Typst consumed a comma in the set of allowed emission counts as an extra cases row. The corrected display has one escaped comma and an explicit digest in [bindings.tsv](bindings.tsv). Four more wide displays have smaller type outside the equation blocks. The first figure now places its retained occurrence after the first mark.
- New negative controls reverse the order of two motifs or two concepts, reuse a drawing, reverse the divergence sign, misclassify crossings, request unavailable events, undo the comma repair and duplicate an inspection. All must fail before a page is published. The earlier 40 AFC cut cases, 20 adversarial changes and live-edit recovery also run.
- The [Manual I companion](../../../manual1/r08/) covers the §4 preparation and its controls. The existing Manual registry keeps its original coverage statuses. No new empirical calibration or full replacement of the Manual is claimed.
