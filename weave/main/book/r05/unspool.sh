#!/bin/sh
# The only inputs are a native binary and the retained scopes. No source,
# library of words, tables of answers or event logs are used to recover text.
set -eu
export LC_ALL=C
test "$#" = 3 || { echo "usage: sh unspool.sh AO STATES NEW_DIRECTORY" >&2; exit 2; }
ao=$1
states=$2
out=$3
mkdir -- "$out"
n=$(cat "$states/segments")
case $n in ''|*[!0-9]*) exit 2;; esac
test "$n" -gt 0 && test "$n" -le 256 || exit 2
i=0
while test "$i" -lt "$n"; do
    key=$((5001+i))
    "$ao" unspool "$states/$key.aor" "31:$key" > "$out/part"
    size=$(wc -c < "$out/part")
    test "$size" -gt 0 && test "$size" -le 16384 || exit 1
    i=$((i+1))
    test "$i" = "$n" || test "$size" = 16384 || exit 1
    cat "$out/part" >> "$out/recovered"
done
rm "$out/part"
"$ao" book "$out/recovered" "$out/run"
cp "$out/recovered" "$out/AOD.ao"
rm "$out/recovered"
