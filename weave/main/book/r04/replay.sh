#!/bin/sh
# Use only the local reader workspace, the native observer and Node tests.
set -eu
ulimit -c 0
export CARGO_NET_OFFLINE=true LC_ALL=C RUSTFLAGS="-Dwarnings"
test "$#" -le 2 || { echo 'usage: sh main/book/r04/replay.sh [fresh-directory [states-directory]]' >&2; exit 2; }
if test "$#" -gt 0; then
    mkdir -- "$1"
    out=$(CDPATH='' cd -- "$1" && pwd)
else
    out=$(mktemp -d)
fi
if test "$#" = 2; then states=$(CDPATH='' cd -- "$2" && pwd); fi
cd "$(dirname -- "$0")/../../.."
if test "$#" -lt 2; then
    sh main/book/r02/replay.sh "$out/r02"
    states=$out/r02
fi
echo "Evidence in $out"
export CARGO_HOME="$out/cargo" CARGO_TARGET_DIR="$out/target"
kit=main/book/r04
view=$kit/atlas.ao
plan=main/book/r01/section4.ao
e2=$kit/emissions.ao
m=manual1/engine/Cargo.toml
ao=$CARGO_TARGET_DIR/release/ao
rustc -Vv >"$out/toolchain.txt"
cargo -V >>"$out/toolchain.txt"
node --version >>"$out/toolchain.txt"
sha256sum AOD.ao "$plan" "$view" "$e2" "$kit/port.ao" lang/evidence/native.json manual1/fields/current.ao records/manual1/fields/current.txt ao/fixtures/binding/slit.ao >"$out/inputs.sha256"
cargo build --release --offline --locked --manifest-path "$m" --bin ao
cargo test --release --offline --locked --manifest-path "$m" --bin ao >"$out/reader.log"
grep 'test result:' "$out/reader.log"
"$ao" run manual1/fields/current.ao >"$out/current.txt"
cmp "$out/current.txt" records/manual1/fields/current.txt
"$ao" delivery "$kit/port.ao" seeds 3 6 >"$out/port.tsv"
ui(){ mode=$1;shift; "$ao" jitui "$mode" "$view" --receipts "$out/port.tsv" "$e2" "$@"; }
verify(){
    node main/book/r03/test/verify.mjs "$@"
    node "$kit/test/verify.mjs" "$1" lang/evidence/native.json
}
for trial in section4 square; do
    state=$states/$trial.aor
    "$ao" unspool "$state" 31:4 frames >"$out/$trial.frames.tsv"
    ui data --state "$state" 31:4 >"$out/$trial.json"
    ui export --state "$state" 31:4 >"$out/$trial.html"
    verify "$out/$trial.json" "$out/$trial.frames.tsv"
    node "$kit/test/surface.mjs" "$out/$trial.html" "$out/$trial"
done
ui data AOD.ao "$plan" >"$out/from-paper.json"
verify "$out/from-paper.json"
node - "$out/from-paper.json" "$out/section4.json" <<'JS'
const [a,b]=process.argv.slice(2).map(p=>JSON.parse(require("fs").readFileSync(p,'utf8')));
const assert=require('node:assert/strict');
assert.equal(a.atlas,b.atlas);
assert.equal(a.feed.split('\n').slice(1,-2).join('\n'),b.feed.split('\n').slice(1,-2).join('\n'));
console.log('PASS identical direct and retained layers and frame bodies');
JS
node "$kit/test/delivery.mjs" "$ao" "$out" "$states"
node "$kit/test/live.mjs" "$ao" "$view" "$e2" "$kit/port.ao" "$states/section4.aor" "$states/square.aor"
node main/book/r03/test/live.mjs "$ao" "$view" "$states/section4.aor" "$states/square.aor"
sed 's/hops < 2/hops < 1/' "$view" >"$out/single.ao"
"$ao" jitui data "$out/single.ao" --state "$states/section4.aor" 31:4 >"$out/single.json"
verify "$out/single.json" "$out/section4.frames.tsv"
fail(){
    if "$@" >"$out/refused" 2>>"$out/refusals.log"; then echo 'unexpected successful projection' >&2; exit 1; fi
    test ! -s "$out/refused"
}
for change in 's/through 0000/through 0020/' 's/through .*/through 0011/' \
    's/ - arrival/ + arrival/' 's/sum emitted as shed/sum transverse as shed/' \
    's/observe motion/\/\/ observe motion/' 's/observe trail/\/\/ observe trail/' \
    's/initial - final/final - initial/'; do
    sed "$change" "$view" >"$out/partial.ao"
    fail "$ao" jitui data "$out/partial.ao" --state "$states/section4.aor" 31:4
done
fail "$ao" delivery "$kit/port.ao" seeds 4 6
fail "$ao" jitui data main/book/r03/atlas.ao --receipts "$out/port.tsv" "$e2" --state "$states/section4.aor" 31:4
echo 'PASS R04'
