#!/bin/sh
# Fresh, offline, local Rust build. Node is used only in the tests.
set -eu
ulimit -c 0
export LC_ALL=C CARGO_NET_OFFLINE=true RUSTFLAGS="-Dwarnings"
test "$#" -ge 1 && test "$#" -le 2 || {
    echo "usage: sh main/book/r05/replay.sh NEW_DIRECTORY [RETAINED_BOOK]" >&2
    exit 2
}
mkdir -- "$1"
dest=$(CDPATH='' cd -- "$1" && pwd)
if test "$#" = 2; then states=$(CDPATH='' cd -- "$2" && pwd); fi
cd "$(dirname -- "$0")/../../.."
root=$PWD
kit=main/book/r05
export CARGO_HOME="$dest/cargo" CARGO_TARGET_DIR="$dest/target"
m=manual1/engine/Cargo.toml
bin=$CARGO_TARGET_DIR/release/ao
rustc -Vv >"$dest/build.txt"
cargo -V >>"$dest/build.txt"
node -v >>"$dest/build.txt"
cat "$dest/build.txt"
for mode in debug release; do
    flags=''
    if test "$mode" = release; then flags=--release; fi
    cargo build $flags --locked --offline --manifest-path "$m" --bin ao
    cargo test $flags --locked --offline --manifest-path "$m" --bin ao > "$dest/$mode.log"
    grep 'test result:' "$dest/$mode.log"
    "$CARGO_TARGET_DIR/$mode/ao" book AOD.ao "$dest/$mode-run"
done
check=$dest/release-run
diff -qr "$dest/debug-run" "$check"
echo 'PASS identical debug/release book, all native observations and all print inputs'
(cd "$check/print" && sha256sum -c "$root/records/book/main-04.sha256") >"$dest/print.log"
test "$(wc -l < "$dest/print.log")" -eq 40
echo 'PASS 40 exact print inputs'
for test in verify transport edition; do node "$kit/test/$test.mjs" "$check"; done
node "$kit/test/surface.mjs" "$check/Main.html"
node "$kit/test/controls.mjs" "$bin" "$check"
node "$kit/test/live.mjs" "$bin" AOD.ao
if "$bin" book AOD.ao "$check" >"$dest/refused" 2>"$dest/overwrite.log"; then exit 1; fi
test ! -s "$dest/refused"
if test "$#" = 1; then
    states=$dest/retained
    sh "$kit/respool.sh" "$bin" AOD.ao "$states"
fi
# Read the states in another process from an otherwise empty directory.
mkdir "$dest/receiver"
cp "$bin" "$dest/receiver/ao"
(cd "$dest/receiver" && env -i PATH="$PATH" LC_ALL=C sh "$root/$kit/unspool.sh" ./ao "$states" received)
cmp AOD.ao "$dest/receiver/received/AOD.ao"
diff -qr "$check" "$dest/receiver/received/run"
if "$bin" unspool "$states/5001.aor" 31:5002 >"$dest/refused" 2>"$dest/scope.log"; then exit 1; fi
test ! -s "$dest/refused"
sha256sum AOD.ao "$dest/receiver/received/AOD.ao" "$check/Main.html"
echo 'PASS whole text recovered, wrong scope refused, every output reproduced from only retained state and the native receiver'
echo 'PASS R05'
