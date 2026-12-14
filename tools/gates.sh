#!/bin/sh
# Numerical oracles for the changed programs. Run once per hard/soft stack.
set -efu
export LC_ALL=C
ulimit -c 0
umask 077
ao=${AO:-_build/bin/ao}
test -x "$ao"
stack=$(ulimit -Hs)
test "$stack" = "$(ulimit -Ss)"
case $stack in 2048|8192) ;; *) exit 2 ;; esac
out=$(mktemp -d "${TMPDIR:-/tmp}/ao-gates.XXXXXXXX")
trap 'rm -rf "$out"' EXIT
trap 'exit 1' HUP INT TERM
pos=tests/corpus/pos
dn=dn02_operative_kernel
win=window_regimes_rc
q4=q4_radial_quotient
owners=multicenter_dimer_and_pyramid
z4=z4_stokes_and_duad
op=operator_keywords_and_parens

# Pin the original measurements and the independent R10 remediation table.
sha256sum -c --status - <<'PINS'
4b12a003dd838cf6a52cb06963a625ff1adaac65d74f095fac33aca42770ff5a  baselines/dec-ciq-baseline.json
e010397712f4c1dd21200303f8e87f6ca0f32d877912bf71965b5f9b145471a2  tools/windows.tsv
PINS

capture() {
    dest=$1
    shift
    "$@" > "$dest" 2>"$out/stderr" || {
        printf 'Failed numerical projection %s\n' "$*" >&2
        cat "$out/stderr" >&2
        exit 1
    }
    test ! -s "$out/stderr"
}
expect() {
    cmp -s "$out/expected" "$1" || {
        printf 'Mismatch %s in %s\n' "$case_id" "${1##*/}" >&2
        diff -u "$out/expected" "$1" >&2 || :
        exit 1
    }
}
project() {
    # Specialize only the operand inputs in scratch. The verify command
    # consumes source defaults, while the unmodified ELF receives stdin.
    for engine in algebra markov; do
        capture "$out/$engine" "$ao" verify --engine "$engine" "$1" </dev/null
        expect "$out/$engine"
    done
}
for module in "$q4" "$owners" "$z4" "$op" "$win" "$dn"; do
    capture "$out/status" "$ao" build "$pos/$module.ao" -o "$out/$module" </dev/null
    test ! -s "$out/status"
    capture "$out/$module.result" "$out/$module" </dev/null
    cp "$out/$module.result" "$out/expected"
    case_id=$module
    project "$pos/$module.ao"
    printf 'module=%s\n' "$module" >> "$out/log"
    cat "$out/$module.result" >> "$out/log"
done

case_id=$q4
read -r label g1 g2 g3 g4 total euler states blocks visits tests rest < "$out/$q4.result"
test "$visits" -gt 0
test "$visits" -le 216
test "$tests" -gt 0
test "$tests" -le 512
cat >"$out/expected" <<END
radial=16 32 24 8 1 81 1 64 8 $visits $tests 37 288 617
distance=37/288
END
expect "$out/$q4.result"

case_id=$owners
read -r label retained shed copies dangling alloc contacts comparisons burns store_sheds < "$out/$owners.result"
test "$comparisons" -gt 0
test "$comparisons" -le 9812
test "$store_sheds" -gt 0
cat >"$out/expected" <<END
watermarks=16 8192 508 0 0 0 127 $comparisons 512 $store_sheds
layout_numbers=64 64 13 608 4
END
expect "$out/$owners.result"

case_id=$z4
cat >"$out/expected" <<'END'
spectrum=0 216 0 1 1 2 0 1 1 2 1 1 0 2
net=0
occupied=2
weight=2*log(2)
reduced=-5 3
absent=0 0
deepest=2 39
END
expect "$out/$z4.result"

case_id=$op
cat >"$out/expected" <<'END'
weight=1
signed=-1
unit=1
reverse=-2
cycle=0
phases_count=2
END
expect "$out/$op.result"

# Witness fields, in order:
# all splits, boundaries, five bin counts, RC-014 burden/surplus/bips,
# RC-027 sensor/bips, RC-032 signed flux/union/delayed total, and
# seat cut, paired and delayed intervals, bips, standing cuts and net flux.
witnesses='40 16 1 3 4 3 45 37 50 19 100 0 31 50 0 13 -13 0 13 37 10 10 10 11 2 24 0'
i=0
splits=0
bounds=0
tab=$(printf '\t')
{
    read -r header
    while IFS="$tab" read -r case_id p m o f w cap rho pressure pending paid num den regime flow coupling; do
        if test "$i" -lt 40; then
            case $((i/10)) in 0) width=2 ;; 1) width=4 ;; 2) width=6 ;; 3) width=9 ;; esac
            sign=$((i%10))
            test "$case_id" = "RC038-w$width-p$sign"
            test "$p $m $o $f $w $cap" = "$sign $((9-sign)) 0 0 $width 18"
            splits=$((splits+1))
        else
            bounds=$((bounds+1))
            test "$case_id" = "$(printf 'B%02d' "$bounds")"
        fi
        case "$flow" in Shedded) shed=1 ;; Kept) shed=0 ;; *) exit 2 ;; esac
        case "$coupling" in Coupled) coupled=1 ;; Free) coupled=0 ;; *) exit 2 ;; esac
        test "$((num*w))" -eq "$(((p-m)*den))"
        if test "$den" = 1; then current=$num; else current=$num/$den; fi
        args="$p $m $o $f $w $cap"
        partition="$regime $rho $pressure $pending $paid $num $den $shed $coupled"

        # Query the indexed reference through the native ELF, then supply
        # its *six input counts only* to the separate DN02 classifier.
        printf '%s\n' "$i" >"$out/frame"
        printf 'witnesses=%s\nsample=%s %s\n' "$witnesses" "$args" "$partition" >"$out/expected"
        capture "$out/indexed" "$out/$win" <"$out/frame"
        expect "$out/indexed"
        sed "s/arg(0, 0)/$i/" "$pos/$win.ao" > "$out/$win.ao"
        project "$out/$win.ao"
        if test "$i" = 0; then expect "$out/$win.result"; fi

        printf '%s\n' "$args" >"$out/frame"
        cat >"$out/expected" <<END
without_s=0
changed=0
flow_state=$shed $coupled $((regime-1))
current=$current
partition=$partition
END
        capture "$out/operative" "$out/$dn" <"$out/frame"
        expect "$out/operative"
        sed "s/arg(0, 4)/$p/; s/arg(1, 5)/$m/; s/arg(2, 0)/$o/;
             s/arg(3, 0)/$f/; s/arg(4, 6)/$w/; s/arg(5, 18)/$cap/" \
            "$pos/$dn.ao" > "$out/$dn.ao"
        project "$out/$dn.ao"
        if test "$args" = '4 5 0 0 6 18'; then expect "$out/$dn.result"; fi
        printf 'case=%s index=%s\n' "$case_id" "$i" >>"$out/log"
        sed -n '2p' "$out/indexed" >>"$out/log"
        sed -n '3,5p' "$out/operative" >>"$out/log"
        i=$((i+1))
    done
} <tools/windows.tsv
test "$i $splits $bounds" = '56 40 16'
if test -n "${GATES_LOG:-}"; then cp "$out/log" "$GATES_LOG"; fi
printf 'stack_kib=%s programs=6 RC038=%s boundaries=%s DN02=%s visits=%s block_tests=%s contacts=127 comparisons=%s\n' "$stack" "$splits" "$bounds" "$i" "$visits" "$tests" "$comparisons"
