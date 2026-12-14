#!/bin/sh
# Invoke from the checkout root. Inputs are read-only. No build tree is reused.
set -eu
export LC_ALL=C GIT_OPTIONAL_LOCKS=0
ulimit -c 0
umask 077
d=$(cd "$1" && pwd -P)
c=$(cd "$2" && pwd -P)
k=$(cd "$3" && pwd -P)
tmp=$(mktemp -d /tmp/ao-stage-a0.XXXXXXXX)
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' HUP INT TERM
grammar=spec/grammar/ao-v0.1.ebnf
for s in 2048 8192; do (
    ulimit -Ss "$s"
    ulimit -Hs "$s"
    work=$tmp/$s
    mkdir "$work" "$work/cell" "$work/negative"
    sh tools/preflight.sh "$d" "$c" "$k" "$work"
    cp "$d/_build/bin/dec" "$work/dec"
    export DEC=$work/dec
    cmp "$DEC" "$d/_build/bin/dec"
    git -C "$d" archive 797d790b7d3db8c295f5f721bcff873a06ba5cff vendor/r2-candidate/dec/stdlib | tar -xf - -C "$work"
    "$DEC" build -I "$work/vendor/r2-candidate" tools/record.dec -o "$work/record"
    "$work/record" baselines/dec-ciq-baseline.json
    "$DEC" build tools/grammar.dec -o "$work/grammar"
    "$work/grammar" "$grammar"
    sh tools/cell.sh "$work/cell"
    for stem in pure_duon_respool host_streaming_lexer dn02_operative_kernel kai_and_folio_surface; do
        printf 'fixture=%s.ao\n' "$stem"
        "$work/grammar" "$grammar" "tests/corpus/pos/$stem.ao"
    done
    sh tools/negative.sh "$work/negative"
); done
cmp "$tmp/2048/grammar" "$tmp/8192/grammar"
cmp "$tmp/2048/record" "$tmp/8192/record"
cmp "$tmp/2048/negative/controls/audit" "$tmp/8192/negative/controls/audit"
printf 'dual_stack_auditor_parity=PASS\n'
