#!/bin/sh
# Run the original study, state, live-source and edition tests first.
set -eu
ulimit -c 0
export LC_ALL=C CARGO_NET_OFFLINE=true RUSTFLAGS="-Dwarnings"
sh "$(dirname -- "$0")/../r05/replay.sh" "$@"
dest=$(CDPATH='' cd -- "$1" && pwd)
cd "$(dirname -- "$0")/../../.."
kit=main/book/r06
bin=$dest/target/release/ao
check=$dest/release-run
"$bin" book AOD.ao "$dest/from-files" --derive "$kit"
diff -qr "$check" "$dest/from-files"
echo 'PASS editable and embedded plans reproduce the same evidence and page'
node "$kit/test/verify.mjs" "$check"
node "$kit/test/surface.mjs" "$check/Main.html"
node "$kit/test/challenges.mjs" "$bin" AOD.ao "$kit"
node "$kit/test/live.mjs" "$bin" AOD.ao "$kit"
cat "$check/coverage-counts.tsv"
echo 'PASS R06'
