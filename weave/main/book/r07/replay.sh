#!/bin/sh
# Native arithmetic belongs to a|Ω. Node validates the receipts and drives the UI tests.
set -eu
ulimit -c 0
export LC_ALL=C CARGO_NET_OFFLINE=true RUSTFLAGS="-Dwarnings"
if test "$#" -ne 1 && test "$#" -ne 3; then
    echo 'usage: sh main/book/r07/replay.sh NEW_DIRECTORY [ORIGINAL_STATES SHORT_STATES]' >&2
    exit 2
fi
if test "$#" -eq 3; then
    short=$(CDPATH='' cd -- "$3" && pwd)
    sh "$(dirname -- "$0")/../r05/replay.sh" "$1" "$2"
else
    sh "$(dirname -- "$0")/../r05/replay.sh" "$1"
fi
dest=$(CDPATH='' cd -- "$1" && pwd)
cd "$(dirname -- "$0")/../../.."
root=$PWD
kit=main/book/r07
bin=$dest/target/release/ao
book=$dest/release-run

# Execute the three actual unmarked definitions with no carrier or study inputs.
mkdir "$dest/empty"
{
    echo 'scope origin'
    sed -n '/^derive <equation:Title:02>/,/^derive <eq:first-anchor>/{ /^derive <eq:first-anchor>/!p; }' "$kit/origin.ao"
    echo end
} > "$dest/empty/Null.ao"
(cd "$dest/empty" && env -i LC_ALL=C "$bin" derive Null.ao > Null.tsv)
awk -F '\t' 'NR==1 || $1=="equation:Title:02" || $1=="eq:null-axiom" || $1=="eq:null-presentation"' "$book/derivations.tsv" > "$dest/projected.tsv"
cmp "$dest/projected.tsv" "$dest/empty/Null.tsv"
sed 's/empty unmarked vertex:Vertex/relation unmarked = occurrences where k == 1/' "$dest/empty/Null.ao" > "$dest/forbidden.ao"
if "$bin" derive "$dest/forbidden.ao" >"$dest/refused" 2>"$dest/no-input.log"; then exit 1; fi
grep -q 'unknown relation occurrences' "$dest/no-input.log"
test ! -s "$dest/refused"
echo 'PASS three Null readings reproduce independently, isolated process with no paper, no givens and no observed relation'

"$bin" book AOD.ao "$dest/old" --derive main/book/r06
node main/book/r06/test/verify.mjs "$dest/old"
node main/book/r06/test/challenges.mjs "$bin" AOD.ao main/book/r06
"$bin" book AOD.ao "$dest/from-files" --derive "$kit"
diff -qr "$book" "$dest/from-files"
node "$kit/test/verify.mjs" "$book"
node "$kit/test/stokes.mjs" "$book"
node "$kit/test/surface.mjs" "$book/Main.html"

mkdir "$dest/proposal"
cp AOD.ao "$dest/proposal/"
(cd "$dest/proposal" && GIT_CEILING_DIRECTORIES="$dest" git apply --no-index "$root/$kit/shorter.diff")
paper=$dest/proposal/AOD.ao
"$bin" book "$paper" "$dest/short" --derive "$kit"
node "$kit/test/verify.mjs" "$dest/short" "$paper"
node "$kit/test/compare.mjs" "$book" "$dest/short"
node "$kit/test/surface.mjs" "$dest/short/Main.html"
node "$kit/test/challenges.mjs" "$bin" "$paper" "$kit"
node main/book/r06/test/live.mjs "$bin" "$paper" "$kit"
if test "$#" -eq 1; then
    short="$dest/short-states"
    sh main/book/r05/respool.sh "$bin" "$paper" "$short"
fi
(cd "$dest/receiver" && env -i PATH="$PATH" LC_ALL=C sh "$root/main/book/r05/unspool.sh" ./ao "$short" compact)
cmp "$paper" "$dest/receiver/compact/AOD.ao"
diff -qr "$dest/short" "$dest/receiver/compact/run"
echo 'PASS short manuscript and complete output recovered from the new native states'
cat "$book/coverage-counts.tsv"
echo 'PASS R07'
