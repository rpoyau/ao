#!/bin/sh
# Run from any directory on Linux x86-64. No dec or ciq is needed in A1 mode.
#   tools/baseline.sh [--repeat COUNT]    fresh AO1ARENA dual-stack capture(s)
#   tools/baseline.sh DEC_ROOT CIQ_ROOT   optional isolated historical capture
# BASELINE_EVIDENCE selects a new directory for raw ledgers, diagnostics and peaks.
set -eu
export LC_ALL=C
ulimit -c 0
umask 077
tool=$(CDPATH= cd "$(dirname "$0")" && pwd -P)
root=$(dirname "$tool")
work=$(mktemp -d "${TMPDIR:-/tmp}/ao-baseline.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM
digest() { sha256sum < "$1" | cut -d' ' -f1; }
measure=$work/measure
rustc --edition=2021 -O "$root/bootstrap/src/bin/measure.rs" -o "$measure"
evidence=${BASELINE_EVIDENCE:-$work/raw}
mkdir "$evidence"
evidence=$(CDPATH= cd "$evidence" && pwd -P)

# The signed tuples are a complete set, not just a length constraint.
floor=$root/baselines/dec-ciq-baseline.json
floor_sha=$(digest "$floor")
test "$floor_sha" = 4b12a003dd838cf6a52cb06963a625ff1adaac65d74f095fac33aca42770ff5a
signs=
for p in 0 1 2 3 4 5 6 7 8 9; do
    signs="${signs}${signs:+, }[$p,$((9-p)),0,0]"
done
grep -Fq "\"signatures\":[$signs]" "$floor"
for w in 2 4 6 9; do
    x=$((3*w-18))
    if test "$x" -lt 0; then x=0; fi
    grep -Fq "\"window\": $w, \"rho_omega\": $w, \"p_D\": $((3*w)), \"Q_D\": $((3*(9-w))), \"X_shed_vs_Cclose\": $x}" "$floor"
done

# wait4 collects the specific child even when it finishes before the parent
# resumes. Capture files survive a failed parser when BASELINE_EVIDENCE is set.
capture() {
    destination=$1
    shift
    mkdir "$destination"
    "$measure" run "$destination/peak" "$@" >"$destination/build.stdout" 2>"$destination/build.stderr" || {
        cat "$destination/build.stderr" >&2
        printf 'CAPTURE_FAIL %s\n' "$destination" >&2
        exit 1
    }
    test ! -s "$destination/build.stdout"
    test ! -s "$destination/build.stderr"
}

limits() {
    ulimit -Ss "$1"
    ulimit -Hs "$1"
    test "$(ulimit -Ss)" -eq "$1"
    test "$(ulimit -Hs)" -eq "$1"
    test "$(ulimit -c)" -eq 0
}

capture_ao() (
    limits "$1"
    run=$2
    name=run-$run-stack-$1
    dir=$evidence/$name
    mkdir "$work/$name"
    cd "$work/$name"
    capture "$dir" "$ao" build --compiler-receipt "$dir/ledger" "$module" -o aot
    "$measure" ledger "$dir/ledger" > "$dir/stable"
    if test "$run-$1" != 1-2048; then
        cmp "$evidence/run-1-stack-2048/stable" "$dir/stable"
        cmp "$work/run-1-stack-2048/aot" aot
    fi
    test -x aot
    peak=$(cat "$dir/peak")
    printf '{"run":%s,"soft_KiB":%s,"hard_KiB":%s,"ru_maxrss_KiB":%s,"sequential_munmap":6,' "$run" "$1" "$1" "$peak"
    printf '"stable_ledger_sha256":"%s","elf_sha256":"%s","freed_B":[%s]}' \
        "$(digest "$dir/stable")" "$(digest aot)" "$(cut -d' ' -f5 "$dir/stable" | paste -sd, -)"
)

if test "$#" -eq 0 || test "$1" = --repeat; then
    count=1
    if test "$#" -gt 0; then
        test "$#" -eq 2
        count=$2
        case "$count" in ''|*[!0-9]*|0*) exit 2 ;; esac
    fi
    ao=${AO:-$root/_build/bin/ao}
    case "$ao" in /*) ;; *) ao=$PWD/$ao ;; esac
    test -x "$ao"
    module=$root/tests/corpus/pos/window_regimes_rc.ao
    test -f "$module"
    run=1
    {
        printf '{"schema":"AO1ARENA 1","measurement":"wait4","frozen_sha256":"%s","pairs":%d,"profiles":[\n' "$floor_sha" "$count"
        while test "$run" -le "$count"; do
            if test "$run" -gt 1; then printf ',\n'; fi
            capture_ao 2048 "$run"
            printf ',\n'
            capture_ao 8192 "$run"
            run=$((run+1))
        done
        printf '\n]}\n'
    } > "$work/paired.json"
    cat "$work/paired.json"
    exit 0
fi

# Optional historical mode requires two explicit archive paths. It never
# touches a live checkout, changes the pinned baseline, or builds ao.
test "$#" -eq 2
d=$(CDPATH= cd "$1" && pwd -P)
q=$(CDPATH= cd "$2" && pwd -P)
for dir in "$d" "$q"; do
    case "$dir" in /tmp/*) ;; *) echo 'use isolated /tmp archives' >&2; exit 2 ;; esac
    test ! -e "$dir/.git"
done
dec=$d/_build/bin/dec
ciq=$q/_build/bin/ciq
r2=$d/vendor/r2-candidate
dhash=d365e182bf3c0737f724e7bcf052f1651d83665b34461bdbf9336f94d66b84ad
qhash=5dffeebcab7a48479d98655ed95a783d00829b7456e7cef697f2f0dcd0449f62

# Bind all consumed code before the first invocation in either profile.
pins() {
    test "$(digest "$dec")" = "$dhash"
    test "$(digest "$ciq")" = "$qhash"
    test "$(wc -c < "$dec")" -eq 1246026
    test "$(wc -c < "$ciq")" -eq 1849887
    grep -qw rdtscp /proc/cpuinfo
    grep -qw bmi2 /proc/cpuinfo
    (cd "$d"
     sha256sum -c --status - <<'PINS'
b7d3aec2a5e44d1450b6ffd2bf622bb73667f426b42a41531e43cc8637df70c7  dec/src/swar_v36.dec
85ba7d7f89114feffb014726a24378d9a8bba023211af2689c1e01ff7d108df5  dec/src/dec.dec
cbee7a021e594811adcc4dfa4e101ea44ceb755fbe9954659c56f55f32f10cac  dec/src/pass_arenas.dec
d715ce64ada04a17c270dce493377bbdb4bd23a0fd54ede8a66920c2f8b8dfa3  tests/v36/rc032.dec
3fceb33b2a81e13855918da03009d857253fe51933a9c3ea7074426531c3d9fb  vendor/r2-candidate/uow/trace_two_monons_r2.stdout
PINS
     find vendor/r2-candidate/dec -type f -name '*.dec' | sort | xargs sha256sum > "$work/r2.sha256"
     test "$(digest "$work/r2.sha256")" = 0455b599d49939dc0cd646e9620b6ec402d31c6b5ba36b0cde0bf98fb59a7bde)
    (cd "$q"
     sha256sum -c --status - <<'PINS'
50dfdb17af5d02bf9834477fd8ef675e9d512527dad7c2856ce41b35a813d19c  tests/c2/q4-bare.ciq
1c6fe348073b3513229084b56d92c20854e9d4b75b509058566c6518bbb0a4c9  tests/c2/q4-base.ciq
96b405fa71190cbba1590ef7f7f7d728cecf50421110c43bb9c9499d497b32e3  tests/c2/q4-radial.ciq
5022faecb50e03fcf1e427dabb609ccfa92c3badcbba1174fa3274878e3a4a8b  tests/c2/distance.dec
fe2b7fd56b2879b6ffc577034650747a1e3ae2e242f6eec08ff5f6c8f1f270fd  tests/p4_01/scaling/generate.sh
fa7fe24d33bf0bef978969dbf005ce1ae4321b8b8af4450c9b730d2796817de6  tests/p4_01/compiler/dimer.ciq
PINS
    )
}

# The exact historical reference produces one fixed D3ARENA ledger.
reference() {
    dir=$evidence/legacy-$1
    capture "$dir" "$dec" build -I "$r2" --compiler-receipt "$dir/ledger" "$tool/baseline-reference.dec" -o reference
    cp "$dir/ledger" ledger
    "$measure" legacy ledger > "$dir/stable"
    test "$(digest ledger)" = c242f2916d4d1b87a293b5f75c3923829d480503c4812dc2e89d72409421410a
    peak=$(cat "$dir/peak")
    sed '1,2d' ledger > passes
    released=$(wc -l < passes)
    ./reference > signatures
    "$dec" build -I "$r2" "$r2/dec/examples/uow1/trace_two_monons_r2.dec" -o monons
    ./monons > monons.out
    cmp monons.out "$r2/uow/trace_two_monons_r2.stdout"
}

multicenter() {
    sh "$q/tests/p4_01/scaling/generate.sh" pyramid 128 1 64 > pyramid.ciq
    sed 's/^  cuts .*/  cuts 256/; /policy /s/(.*)/(2, 256, 2, 8192, 2, 64)/' \
        "$q/tests/p4_01/compiler/dimer.ciq" > dimer.ciq
    for f in pyramid dimer; do
        "$ciq" v36 "$f.ciq" 411 "scale-$f" > "$f.spine"
        "$ciq" sup "$f.ciq" 411 "scale-$f" > "$f.sup"
        "$dec" build --multi "$f.spine" "$f.sup" -o "$f.aot"
        "./$f.aot" > "$f.out"
        test "$(tail -1 "$f.out")" = 0
    done
    test "$(wc -l < pyramid.out)" -eq 522
    links=$(grep -c '^link ' pyramid.spine)
    test "$links" -eq 127
    test "$(sed -n 1p pyramid.out)" -eq "$links"
    test "$(sed -n 3p pyramid.out)" -eq "$links"
    comparisons=$(sed -n 2p pyramid.out)
    test "$comparisons" -gt 0
    test "$comparisons" -le 9812
    test "$(wc -l < dimer.out)" -eq 18
    scratch=$(sed -n 4p dimer.out)
    sheds=$(sed -n 5p dimer.out)
    retained=$(sed -n 6p dimer.out)
    test "$scratch" -eq 16
    test "$sheds" -eq 508
    test "$retained" -eq 8192
    test "$(sed -n 13p dimer.out)" -eq "$retained"
    test "$(sed -n 17p dimer.out)" -eq "$retained"
}

markov() {
    for kind in radial base; do
        "$ciq" markov "$q/tests/c2/q4-$kind.ciq" 611 "q4-$kind" verify > "$kind"
        # Transcribe exact integer pairs. The sealed distance kernel sums shells.
        printf 'dec %s() -> [num]:\n    ' "$kind"
        sed -n 's/^.*"distribution":\(\[.*\]\),"first_return_window".*/\1/p' "$kind" |
            sed 's/\[\([0-9][0-9]*\),\([0-9][0-9]*\)\]/\1\/\2/g'
        printf '\n'
    done > distance.dec
    cat "$q/tests/c2/distance.dec" >> distance.dec
    "$dec" build distance.dec -o distance
    ./distance > static
    "$dec" run distance.dec > mapped
    cmp static mapped
    test "$(cat static)" = 37/288
    grep -q '"states":64,' radial
    sed -n 's/.*"coarsest_partition":\[\([^]]*\)\].*/\1/p' radial | tr ',' '\n' > labels
    test "$(wc -l < labels)" -eq 64
    blocks=$(sort -u labels | wc -l)
    test "$blocks" -eq 8
    visits=$(sed -n 's/.*"edge_visits":\([0-9]*\),.*/\1/p' radial)
    tests=$(sed -n 's/.*"block_tests":\([0-9]*\)}.*/\1/p' radial)
    test "$visits" -gt 0
    test "$visits" -le 216
    test "$tests" -gt 0
    test "$tests" -le 512
    mkdir refuse
    code=0
    (cd refuse && "$ciq" markov "$q/tests/c2/q4-bare.ciq" 611 q4-bare verify) > out 2> err || code=$?
    test "$code" -eq 1
    test "$(wc -c < out)" -eq 0
    test -z "$(find refuse -mindepth 1 -print)"
    echo 'GATE_FAIL stage=markov gate=617 file_id=611 line=1 col=1 case=q4-bare witness=block=3 s1=5 s2=8 target_block=1 q1=0/1 q2=1/3' > expected
    cmp expected err
}

profile() (
    limits "$1"
    mkdir "$work/$1"
    cd "$work/$1"
    pins
    reference "$1"
    multicenter
    markov
    cat "$d/dec/src/swar_v36.dec" "$tool/baseline-rx.dec" > rx.dec
    "$dec" build rx.dec -o rx
    ./rx > cuts
    test "$(wc -l < cuts)" -eq 6
    cat > result <<JSON
  {
    "soft_stack_KiB": $1, "hard_stack_KiB": $1,
    "compiler": {"ru_maxrss_KiB": $peak, "samples": 1, "sequential_munmap": $released,
      "ledger_sha256": "$(digest ledger)", "reclaimed_bytes": [$(cut -d' ' -f8 passes | paste -sd, -)]},
    "dimer": {"cuts": 256, "scratch_peak_B": $scratch, "retained_peak_B_per_owner": $retained, "cell_equivalent": $((retained/64)), "ring_sheds": $sheds},
    "pyramid": {"centers": 128, "contacts": $links, "comparisons": $comparisons, "output_sha256": "$(digest pyramid.out)"},
    "markov": {"states": 64, "blocks": $blocks, "edge_visits": $visits, "block_tests": $tests, "TV": "$(cat static)",
      "radial_sha256": "$(digest radial)", "base_sha256": "$(digest base)", "bare_0011": "$(cat err)"},
    "rx": [
$(sed 's/^/      /' cuts)
    ]
  }
JSON
)
profile 8192
profile 2048
for f in ledger signatures monons.out pyramid.out dimer.out radial base static mapped err rx; do
    cmp "$work/8192/$f" "$work/2048/$f"
done
cat <<JSON
{
  "schema": "ao.dec-ciq-baseline.wait4",
  "dec": {"commit": "797d790b7d3db8c295f5f721bcff873a06ba5cff", "elf_sha256": "$dhash"},
  "ciq": {"commit": "05f835b6634471a8fa778274b9973c2a797da2de", "elf_sha256": "$qhash"},
  "platform": {"arch": "$(uname -m)", "kernel": "$(uname -r)", "cpu": "$(sed -n 's/^model name[^:]*: //p' /proc/cpuinfo | head -1)", "LC_ALL": "C", "core_limit": 0},
  "method": {
    "timing": "Gen-4 swar_v36.dec p3_kernel in a single RW then RX mapping with a native observer. One (+1,+1) cut, tagged-result check and loop overhead per interval. CLOCK_MONOTONIC_RAW syscall and fenced RDTSCP run separately. Discard 240 warmup cuts, retain 10000 per tier and clock, use nearest ranks 5000 and 9900, retain all outliers. No timer overhead subtraction or CPU pinning.",
    "memory": "Synchronous wait4 ru_maxrss during Gen-4 build of tools/baseline-reference.dec with pinned r2 imports. Each completed sys_wave_pass requires successful munmap before return in dec/src/dec.dec. Counts follow the ordered compiler ledger, without an external syscall trace.",
    "arena": "The dimer uses the 256-cut P4 grant. Cell equivalent divides measured retained bytes by 64. It does not measure an ao allocator.",
    "markov": "ciq tests/c2 three-step directed radial and four-step base distributions share the same endpoint horizon. TV is evaluated by distance.dec in AOT and mapped modes and checked by r2 independently. The separate invalid vertex partition fails at 617. Limits are 216 edge visits and 512 block tests.",
    "reference": "R05 projections of dec/vendor/r2-candidate outputs, ordered N_plus, N_minus, N_open, n(f). Zero certificate counts are local to the stated projection. The parent tools do not expose native ao cells. Rational pairs are numerator and denominator."
  },
  "Q_4": {"grades": [16,32,24,8,1], "cells": 81, "Euler": 1},
  "window_reference":
$(sed 's/^/    /' "$work/8192/signatures"),
  "profiles": [
$(cat "$work/8192/result"),
$(cat "$work/2048/result")
  ]
}
JSON
