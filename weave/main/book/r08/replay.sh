#!/bin/sh
# Run this from the source root. All mathematical reads are native.
set -eu
ulimit -c 0
export LC_ALL=C CARGO_NET_OFFLINE=true RUSTFLAGS="-Dwarnings"
if test "$#" -ne 1 && test "$#" -ne 2; then
  echo 'usage: sh main/book/r08/replay.sh NEW_DIRECTORY [RETAINED_STATES]' >&2
  exit 2
fi
if test "$#" -eq 2; then states=$(CDPATH='' cd -- "$2" && pwd); fi
mkdir -- "$1"
dest=$(CDPATH='' cd -- "$1" && pwd)
cd "$(dirname -- "$0")/../../.."
root=$PWD
kit=main/book/r08
export CARGO_HOME="$dest/cargo" CARGO_TARGET_DIR="$dest/target"
manifest=manual1/engine/Cargo.toml
rustc -Vv
cargo -V
node -v
for profile in debug release; do
  flags=''
  if test "$profile" = release; then flags=--release; fi
  cargo build $flags --locked --offline --manifest-path "$manifest" --bin ao
  cargo test $flags --locked --offline --manifest-path "$manifest" --bin ao > "$dest/$profile.log"
  grep 'test result:' "$dest/$profile.log"
  bin="$CARGO_TARGET_DIR/$profile/ao"
  "$bin" book Main.ao "$dest/$profile-run"
done
book="$dest/release-run"
diff -qr "$dest/debug-run" "$book"
"$bin" book Main.ao "$dest/from-files" --derive main/book/r07
diff -qr "$dest/from-files" "$book"
echo 'PASS identical debug, optimized and external equation plans'
mkdir "$dest/r07"
cp AOD.ao "$dest/r07/"
(cd "$dest/r07" && GIT_CEILING_DIRECTORIES="$dest" git apply --no-index "$root/main/book/r07/shorter.diff")
"$bin" book "$dest/r07/AOD.ao" "$dest/previous"
node "$kit/test/verify.mjs" "$dest/previous" "$book"
node main/book/r07/test/verify.mjs "$book" Main.ao
node main/book/r07/test/stokes.mjs "$book"
node main/book/r07/test/surface.mjs "$book/Main.html"
node "$kit/test/surface.mjs" "$book/Main.html"
node "$kit/test/challenges.mjs" "$bin" Main.ao
node main/book/r07/test/challenges.mjs "$bin" Main.ao main/book/r07
node main/book/r06/test/live.mjs "$bin" Main.ao main/book/r07
sh manual1/r08/replay.sh "$bin" "$dest/manual"
if test "$#" -eq 1; then
    states="$dest/retained"
    sh main/book/r05/respool.sh "$bin" Main.ao "$states"
fi
mkdir "$dest/receiver"
cp "$bin" "$dest/receiver/ao"
(cd "$dest/receiver" && env -i PATH="$PATH" LC_ALL=C sh "$root/main/book/r05/unspool.sh" ./ao "$states" recovered)
cmp Main.ao "$dest/receiver/recovered/AOD.ao"
diff -qr "$book" "$dest/receiver/recovered/run"
echo 'PASS all of Main recovered and independently executed from the retained states'
if command -v typst >/dev/null; then
    sh "$kit/print.sh" "$book" "$dest/manual" "$dest/publication"
else
    echo 'Typst absent. Native replay complete. Run print.sh separately for PDF and illustrated HTML.'
fi
echo 'PASS R08'
