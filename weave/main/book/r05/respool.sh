#!/bin/sh
# Use a fresh receiver boundary per segment. Segmentation belongs to the
# external transport, where all bytes are opaque (including multibyte UTF-8).
set -eu
export LC_ALL=C
test "$#" = 3 || { echo "usage: sh main/book/r05/respool.sh AO PAPER NEW_DIRECTORY" >&2; exit 2; }
ao=$1
paper=$2
out=$3
receiver=$(dirname "$0")/../r02/receiver.ao
size=$(wc -c < "$paper")
test "$size" -gt 0 && test "$size" -le 4194304 || exit 2
mkdir -- "$out"
n=$(( (size + 16383) / 16384 ))
i=0
while test "$i" -lt "$n"; do
    echo "$i"
    i=$((i+1))
done >"$out/indices"
export ao paper out receiver
JOBS=${JOBS:-2}
xargs -n 1 -P "$JOBS" sh -ec '
    i=$1
    key=$((5001+i))
    dd if="$paper" bs=16384 count=1 skip="$i" status=none | "$ao" respool "$receiver" "31:$key" "$out/$key.aor" 2>"$out/$key.log"
    tail -1 "$out/$key.log" | grep "^saved"
' send <"$out/indices" >/dev/null
while read -r i; do
    key=$((5001+i))
    tail -1 "$out/$key.log"
    rm "$out/$key.log"
done <"$out/indices" >"$out/delivery.tsv"
rm "$out/indices"
echo "$n" >"$out/segments"
echo "Retained $size bytes in $n ordered R02 receiver scopes."
