#!/bin/sh
# Build only the native reader with its local crates. The checks run after
# the producer exits. No fixture or expected table is passed to the reader.
set -eu
export LC_ALL=C CARGO_NET_OFFLINE=true RUSTFLAGS="-Dwarnings"
ulimit -c 0
root=$(CDPATH='' cd -- "$(dirname -- "$0")/../../.." && pwd)
if [ "$#" -gt 1 ]; then echo "usage: $0 [new-output-directory]" >&2; exit 2; fi
if [ "$#" = 1 ]; then
    mkdir -- "$1"
    out=$(CDPATH='' cd -- "$1" && pwd)
else
    out=$(mktemp -d)
fi
printf 'Evidence in %s\n' "$out"
cd "$root"
kit=main/book/r01
manifest=manual1/engine/Cargo.toml
export CARGO_TARGET_DIR="$out/target"
export CARGO_HOME="$out/cargo-home"
rustc -Vv > "$out/toolchain.txt"
cargo -V >> "$out/toolchain.txt"
cargo build --locked --offline --release --manifest-path "$manifest" --bin ao
ao=$CARGO_TARGET_DIR/release/ao
sha256sum "$ao" AOD.ao "$kit/section4.ao" > "$out/source.sha256"
"$ao" read AOD.ao "$kit/section4.ao" > "$out/transition.tsv"

# The second preparation changes only the scene in a temporary copy.
awk -v scene="$kit/test/square.ao" '
  /^native transition at / {
    print
    while ((getline s < scene) > 0) print s
    skip=1
    next
  }
  skip && $0=="end" {skip=0}
  !skip {print}
' AOD.ao > "$out/square-book.ao"
"$ao" read "$out/square-book.ao" "$kit/section4.ao" > "$out/square.tsv"
# Matched sign intervention and an independent axis relabeling.
sed 's/initial wave +1/initial wave -1/' "$kit/test/square.ao" > "$out/reverse.ao"
sed '/^native transition at /,/^end$/s/initial wave +1/initial wave -1/' "$out/square-book.ao" > "$out/reverse-book.ao"
"$ao" read "$out/reverse-book.ao" "$kit/section4.ao" > "$out/reverse.tsv"
sed 's/{0000,0001,0011}/{0000,0100,0110}/;s/initial wave +1/initial wave -3/' main/book/review/transition.ao > "$out/axis.ao"
sed '/^native transition at /,/^end$/ {s/{0000,0001,0011}/{0000,0100,0110}/;s/initial wave +1/initial wave -3/;}' AOD.ao > "$out/axis-book.ao"
"$ao" read "$out/axis-book.ao" "$kit/section4.ao" > "$out/axis.tsv"
"$ao" read AOD.ao "$kit/section4.ao" > "$out/repeated.tsv"
cmp "$out/transition.tsv" "$out/repeated.tsv"
echo "PASS deterministic reading"

# Compare with the isolated scene, preserving distinct parallel occurrences.
check_run() {
    name=$1
    scene=$2
    "$ao" prefixes "$scene" > "$out/$name.prefixes.tsv"
    "$ao" run "$scene" > "$out/$name.census"
    raw=$out/$name.prefixes.tsv
    result=$out/$name.tsv
    tail -n +2 "$raw" | sort > "$out/expected.events"
    awk -F '\t' '$1=="events"{sub(/^events\t/,"");print}' "$result" | sort > "$out/actual.events"
    cmp "$out/expected.events" "$out/actual.events"
    echo "PASS $name occurrence parity"
    awk -f "$kit/test/oracle.awk" "$raw" > "$out/$name.oracle.tsv"
    sort "$out/$name.oracle.tsv" > "$out/expected.rows"
    awk -F '\t' '$1=="pair" || ($1=="fact" && $2~/^kernel/) || $1=="history"' "$result" | sort > "$out/actual.rows"
    cmp "$out/expected.rows" "$out/actual.rows"
    echo "PASS $name independent counts and conditionals"
    awk -F '\t' '
      $1=="study" {s++}
      $1=="check" && $3=="pass" {p++}
      $1=="verified" && $3>0 {v++; n+=$3}
      $1=="calc" {c++}
      END {
        if (s!=5 || p!=24 || c!=21 || v!=4) exit 1
        printf "PASS %d studies, %d calculations, %d paper checks, %d per-history checks\n",s,c,p,n
      }
    ' "$result"
}
check_run transition main/book/review/transition.ao
check_run square "$kit/test/square.ao"
check_run reverse "$out/reverse.ao"
check_run axis "$out/axis.ao"
for trial in transition square reverse axis; do
    awk -F '\t' '$1=="binding"' "$out/$trial.tsv" > "$out/$trial.bindings.tsv"
    cmp "$out/transition.bindings.tsv" "$out/$trial.bindings.tsv"
done
for trial in square reverse; do
    awk -F '\t' '$1~/^(calc|forms|laws|equivalence|audit)$/' "$out/$trial.tsv" > "$out/$trial.unsigned"
    awk -F '\t' '$1=="residual"' "$out/$trial.tsv" > "$out/$trial.signed"
done
cmp "$out/square.unsigned" "$out/reverse.unsigned"
# Every nonzero residual here is a single monomial. Require all six,
# reversing precisely the sign of each under the matched preparation.
awk -F '\t' 'BEGIN{OFS=FS} NF!=4 || $4~/^[-0]/ || $4~/ /{exit 1} {$4="-" $4; print} END{if(NR!=6) exit 1}' "$out/square.signed" > "$out/negated"
cmp "$out/negated" "$out/reverse.signed"
echo "PASS identical bindings, unsigned parity and six opposite residuals"
cargo test --offline --locked --manifest-path "$manifest" --bin ao > "$out/reader.tests"
grep 'test result:' "$out/reader.tests"
echo "PASS native section 4 replay"
