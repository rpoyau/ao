#!/bin/sh
# Only build the native reader. No publication scripts or external services.
set -eu
ulimit -c 0
export CARGO_NET_OFFLINE=true LC_ALL=C RUSTFLAGS="-Dwarnings"
test "$#" -le 2 || { echo "usage: sh main/book/r03/replay.sh [new-output-directory [R02-states]]" >&2; exit 2; }
if test "$#" -gt 0; then
    mkdir -- "$1"
    out=$(CDPATH='' cd -- "$1" && pwd)
else
    out=$(mktemp -d)
fi
if test "$#" = 2; then states=$(CDPATH='' cd -- "$2" && pwd); fi
cd "$(dirname -- "$0")/../../.."
echo "Evidence in $out"
plan=main/book/r01/section4.ao
kit=main/book/r03
view=$kit/atlas.ao
m=manual1/engine/Cargo.toml
if test "$#" -lt 2; then
    sh main/book/r02/replay.sh "$out/r02"
    states=$out/r02
fi
export CARGO_HOME="$out/cargo" CARGO_TARGET_DIR="$out/target"
ao=$CARGO_TARGET_DIR/release/ao
rustc -Vv >"$out/toolchain.txt"
cargo -V >>"$out/toolchain.txt"
node --version >>"$out/toolchain.txt"
cargo build --release --offline --locked --manifest-path "$m" --bin ao
cargo test --release --offline --locked --manifest-path "$m" --bin ao >"$out/reader.log"
grep 'test result' "$out/reader.log"
sha256sum AOD.ao "$plan" "$view" >"$out/inputs.sha256"
for trial in section4 square; do
    state=$states/$trial.aor
    "$ao" unspool "$state" 31:4 frames >"$out/$trial.frames.tsv"
    "$ao" jitui data "$view" --state "$state" 31:4 >"$out/$trial.json"
    "$ao" jitui export "$view" --state "$state" 31:4 >"$out/$trial.html"
    node "$kit/test/verify.mjs" "$out/$trial.json" "$out/$trial.frames.tsv"
    node "$kit/test/surface.mjs" "$out/$trial.html" "$out/$trial"
done
"$ao" jitui data "$view" AOD.ao "$plan" > "$out/from-paper.json"
node "$kit/test/verify.mjs" "$out/from-paper.json"
node - "$out/from-paper.json" "$out/section4.json" <<'JS'
const [a,b]=process.argv.slice(2).map(path=>JSON.parse(require("fs").readFileSync(path,"utf8")));
const assert=require("node:assert/strict");
assert.equal(a.atlas,b.atlas);
const body=v=>v.feed.split("\n").slice(1,-2).join("\n");
assert.equal(body(a),body(b));
console.log("PASS measured source and isolated receiver have the same layers and frame bodies");
JS
node "$kit/test/live.mjs" "$ao" "$view" "$states/section4.aor" "$states/square.aor"
fail() {
    if "$@" >"$out/refused" 2>>"$out/refusals.log"; then echo "unexpected success" >&2; exit 1; fi
    test ! -s "$out/refused"
}
fail "$ao" jitui export "$view" --state "$states/section4.aor" 32:4
sed 's/radix 24/radix 2/' "$view" >"$out/overlap.ao"
fail "$ao" jitui data "$out/overlap.ao" --state "$states/section4.aor" 31:4
sed 's/^  observe forms /  \/\/ observe forms /' "$plan" >"$out/partial.ao"
fail "$ao" jitui export "$view" AOD.ao "$out/partial.ao"
echo 'PASS R03'
