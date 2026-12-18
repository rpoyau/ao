#!/bin/sh
# Run from the source tree root. Each read starts with the declaration.
set -eu
export LC_ALL=C
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
    echo 'usage: sh manual1/r08/replay.sh AO ABSOLUTE_NEW_DIRECTORY [PAPER]' >&2
    exit 2
fi
ao=$1
dest=$2
paper=${3:-Main.ao}
kit=manual1/r08
case "$dest" in /*) ;; *) echo 'Expected an absolute destination' >&2; exit 2;; esac
mkdir "$dest"

# The three unmarked readings have no event input.
{
    echo 'scope origin'
    sed -n '/^derive <equation:Title:02>/,/^derive <eq:first-anchor>/{ /^derive <eq:first-anchor>/!p; }' main/book/r07/origin.ao
    echo end
} > "$dest/Null.ao"
"$ao" derive "$dest/Null.ao" > "$dest/Null.tsv"
grep -q 'orderedPairs' "$dest/Null.tsv"

# Test the preparation, then compare the full paper and an isolated excerpt.
sed -n '/^native transition /,/^end$/p' "$paper" > "$dest/scene.ao"
sed '1d;$d' "$dest/scene.ao" > "$dest/body.ao"
cmp "$dest/body.ao" manual1/fields/closure.ao
"$ao" prefixes manual1/fields/closure.ao > "$dest/prefixes.tsv"
"$ao" read "$paper" "$kit/return.ao" > "$dest/read.tsv"
"$ao" read "$dest/scene.ao" "$kit/return.ao" > "$dest/excerpt.tsv"
cmp "$dest/read.tsv" "$dest/excerpt.tsv"

# Change one aspect of the declared preparation at a time.
control() {
    sed "$2" "$dest/scene.ao" > "$dest/$1.ao"
    "$ao" read "$dest/$1.ao" "$kit/return.ao" > "$dest/$1.tsv"
}
control mirror 's/initial wave +1/initial wave -1/'
control wider 's/{0000,0001,0011}/{0000,0001,0011,0010}/'
control shorter 's/(0,6]/(0,5]/;s/(4,8]/(4,5]/'
sed 's/(0,6]/(0,4]/;s/(4,8]/(3,4]/' "$dest/scene.ao" > "$dest/early.ao"
if "$ao" read "$dest/early.ao" "$kit/return.ao" >"$dest/early.tsv" 2>"$dest/early.log"; then
    echo 'Unexpected mixed group through cut four' >&2
    exit 1
fi
test ! -s "$dest/early.tsv"
grep -q 'relation firstSplit .*unbound first on empty relation' "$dest/early.log"

# Invert the certificate bit on one side of the polynomial comparison.
sed 's/certified = site \* tip/certified = site * (1 - tip)/' "$kit/return.ao" > "$dest/inverted.ao"
if "$ao" read "$dest/scene.ao" "$dest/inverted.ao" >"$dest/inverted.tsv" 2>"$dest/inverted.log"; then
    echo 'Inverted carrier flag passed the cross-check' >&2
    exit 1
fi
test ! -s "$dest/inverted.tsv"
grep -q 'failed relation check .*kept == Q' "$dest/inverted.log"

node "$kit/check.mjs" "$dest"
cmp "$dest/return.svg" "$kit/return.svg"
echo 'PASS Manual I  •  Null, shared preparation, paired histories, four changed preparations, inverted flag and figure'
