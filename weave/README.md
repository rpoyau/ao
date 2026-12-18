# AΩD Main · R08 in a|Ω

[Read Main](Main.ao) · [Open the Manual I example](manual1/r08/README.md) · [Run the edition](main/book/r08/README.md)

Start from Null with zero axioms. Declare a finite distinction. Retain the start and follow the return. The same relations give the signed boundary sum, the distribution of continuations and a way to inspect the paper itself.

In §5, take the paper’s motifs as the inside. Twelve internal arrows cancel. Eight leave and nine enter. Select **Read the paper’s own links** in the reader to follow a particular arrow.

~~~sh
d=$(mktemp -d)
sh main/book/r08/replay.sh "$d/replay"
~~~

The native reader builds from `manual1/engine/Cargo.toml` with local dependencies. The script tests the paper and Manual I. With Typst installed it produces A4 and Letter Main, a two-page Manual example and an illustrated offline reader in `$d/replay/publication/`. The older `AOD.ao` is retained for regression tests.
