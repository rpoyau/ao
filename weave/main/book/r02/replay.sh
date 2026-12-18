#!/bin/sh
# Producer, receiver and oracle are separate invocations. All builds are local.
set -eu
ulimit -c 0
export LC_ALL=C CARGO_NET_OFFLINE=true RUSTFLAGS="-Dwarnings"
test "$#" -le 1 || { echo "usage: sh main/book/r02/replay.sh [new-directory]" >&2; exit 2; }
if test "$#" = 1; then
    mkdir -- "$1"
    out=$(CDPATH='' cd -- "$1" && pwd)
else
    out=$(mktemp -d)
fi
echo "Evidence in $out"
cd "$(dirname -- "$0")/../../.."
kit=main/book/r02
r=$kit/receiver.ao
plan=main/book/r01/section4.ao
m=manual1/engine/Cargo.toml
export CARGO_HOME="$out/cargo" CARGO_TARGET_DIR="$out/target"
ao=$CARGO_TARGET_DIR/release/ao
rustc -Vv >"$out/toolchain.txt"
cargo -V >>"$out/toolchain.txt"
cargo build --release --locked --offline --manifest-path "$m" --bin ao
cargo test --release --locked --offline --manifest-path "$m" --bin ao >"$out/tests.log"
grep 'test result:' "$out/tests.log"
sha256sum "$r" "$plan" AOD.ao >"$out/inputs.sha256"
"$ao" motifs "$r" >"$out/ports.tsv"
sed 's/(0,4]/(0,5]/' "$r" >"$out/long.ao"
sed 's/1:1:6/1;0;1:6/g' "$out/long.ao" >"$out/wide.ao"
sed 's/(0,12]/(0,8]/' "$r" >"$out/short.ao"
for name in long wide short; do
    "$ao" motifs "$out/$name.ao" >"$out/$name.tsv"
done
awk -F '\t' 'NR>1 && $9=="paired" {n++;g[$8]++;if ($5!=2 || $6!=15 || $7!=16) exit 1}
    END {if (NR!=17 || n!=6 || g["1032"]!=2 || g["2301"]!=2 || g["3210"]!=2) exit 1}' "$out/ports.tsv"
awk -F '\t' '$1=="++--" && $5==772 && $9=="ambiguous" && $10==1542 {ok++} END{exit ok!=1}' "$out/wide.tsv"
awk -F '\t' '$9=="no-return"{n++} END{exit n!=16}' "$out/short.tsv"
echo 'PASS anonymous census, jitter, missing outer return and multiaxis disagreement'
fail_closed() {
    if "$@" </dev/null >"$out/unwanted" 2>>"$out/refusals.log"; then echo "unexpected success $*" >&2; exit 1; fi
    test ! -s "$out/unwanted"
}
for kind in short wide; do
    fail_closed "$ao" respool "$out/$kind.ao" 31:4 "$out/refused.aor"
    test ! -e "$out/refused.aor"
done
# New receiver per snapshot. Its working directory has only the binary and the state.
isolate() {
    room="$out/$1.room"
    mkdir "$room"
    cp "$ao" "$room/ao"
    cp "$out/$1.aor" "$room/receiver"
}
recv() {
    (cd "$room" && env -i LC_ALL=C ./ao unspool receiver 31:4 "$@" </dev/null)
}
for name in Kai Kae; do
    printf '%s' "$name" | "$ao" respool "$r" 31:4 "$out/$name.aor" 2>"$out/$name.progress"
    isolate "$name"
    recv >"$out/$name.word"
    printf '%s' "$name" | cmp - "$out/$name.word"
    recv inspect >"$out/$name.links.tsv"
    recv | cmp - "$out/$name.word"
    fail_closed "$ao" unspool "$room/receiver" 31:7
    fail_closed "$ao" unspool "$room/receiver" 32:4
    fail_closed "$ao" respool "$r" 31:4 "$out/$name.aor"
    cmp "$out/$name.aor" "$room/receiver"
    echo "PASS $name recovered, including repeat read and receiver mismatches"
done
head -n 2 "$out/Kai.links.tsv" >"$out/prefix"
head -n 2 "$out/Kae.links.tsv" | cmp "$out/prefix" -
awk -F '\t' 'NR==3{a=$3;b=$4} NR==6 && a==$4 && b==$3 && a!=b {ok=1}
    END{if(!ok)exit 1}' "$out/Kai.links.tsv" "$out/Kae.links.tsv"
"$ao" respool "$out/long.ao" 31:4 "$out/delayed.aor" <"$out/Kai.word" 2>"$out/delayed.progress"
cmp "$out/Kai.aor" "$out/delayed.aor"
echo 'PASS same ordered relations under changed return timing'
# Recover the receiver source verbatim, then use that recovered source.
"$ao" respool "$r" 31:4 "$out/self.aor" <"$r" 2>"$out/self.progress"
isolate self
recv >"$out/recovered.ao"
cmp "$r" "$out/recovered.ao"
"$ao" motifs "$out/recovered.ao" | cmp - "$out/ports.tsv"
echo 'PASS recovered receiver source and executed the same projection'

# Vary the scene while keeping the read plan fixed.
awk -v scene="main/book/r01/test/square.ao" '
    /^native transition at / {print; while ((getline s < scene)>0) print s; skip=1; next}
    skip && $0=="end" {skip=0}
    !skip {print}
' AOD.ao >"$out/square.ao"
for run in section4 square; do
    book=AOD.ao
    if test "$run" = square; then book=$out/square.ao; fi
    "$ao" respool "$out/recovered.ao" 31:4 "$out/$run.aor" "$book" "$plan" 2>"$out/$run.progress"
    isolate "$run"
    recv >"$out/$run.tsv"
    recv plan | cmp - "$plan"
    recv expressions >"$out/$run.expressions.tsv"
    recv frames >"$out/$run.frames.tsv"
    recv | cmp - "$out/$run.tsv"
    "$ao" read "$book" "$plan" >"$out/$run.direct"
    cmp "$out/$run.direct" "$out/$run.tsv"
    head -c 50 "$room/receiver" >"$out/partial.aor"
    fail_closed "$ao" unspool "$out/partial.aor" 31:4 frames
    awk -F '\t' -f "$kit/test/frames.awk" "$out/$run.frames.tsv"
    tail -1 "$out/$run.progress"
    echo "PASS $run independent recomposition and complete receipt parity"
done
awk -F '\t' '$1=="4" && $2=="0133" && $3=="56*x + 43*y" && $4=="2*x + y" &&
    $5=="0" && $6=="56/99*x + 43/99*y" && $7=="2/3*x + 1/3*y" {a++}
    $1=="4" && $2=="0113" && $3=="86*y" && $4=="2*y" {b++}
    NF==7 {count++} END{if(a!=1 || b!=1 || count!=100)exit 1}' "$out/section4.expressions.tsv"
awk -F '\t' '$1=="sample" && $2=="0000,0001,0011,0011" && $5==152 && $11==28 {
    if($6==1674 && $7=="+2" && $8==0)a++
    if($6==1678 && $7=="-2" && $8==1)b++
} END{if(a!=1 || b!=1)exit 1}' "$out/section4.tsv"
echo 'PASS 100 formal histories and distinct cancelling contributions'
sha256sum "$out/section4.tsv"
echo 'PASS R02'
