#!/bin/sh
# From the repository root pass DEC and a private scratch directory.
set -eu
export LC_ALL=C
ulimit -c 0
: "${DEC:?point DEC at the sealed Gen-4 compiler}"
scratch=$(cd "$1" && pwd -P)
test "$(ulimit -Ss)" = "$(ulimit -Hs)"
case $(ulimit -Ss) in 2048|8192) ;; *) exit 2 ;; esac
hash=$(sha256sum "$DEC")
test "${hash%% *}" = d365e182bf3c0737f724e7bcf052f1651d83665b34461bdbf9336f94d66b84ad
out=$scratch/cell-audit
mkdir "$out"
trap 'rm -f "$out/check"; rmdir "$out"' 0
"$DEC" build tools/cell.dec -o "$out/check"
"$out/check" SPEC.md spec/ir/soliton-cell.layout
