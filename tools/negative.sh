#!/bin/sh
# From the repository root, pass an existing private empty scratch directory.
set -eu
export LC_ALL=C
ulimit -c 0
: "${DEC:?Set DEC to the sealed Gen-4 binary}"
scratch=$(cd "$1" && pwd -P)
test "$(ulimit -Hs)" = "$(ulimit -Ss)"
case $(ulimit -Hs) in 2048|8192) ;; *) exit 2 ;; esac
digest=$(sha256sum "$DEC")
test "${digest%% *}" = d365e182bf3c0737f724e7bcf052f1651d83665b34461bdbf9336f94d66b84ad
mkdir "$scratch/controls"
out=$scratch/controls
"$DEC" build tools/negative.dec -o "$out/audit"

# The input path is identical for every case. The executable sees neither
# case names nor the independent stage, code and span expectations.
check_sample() {
    cp "$1" "$out/input.ao"
    mkdir "$out/sink"
    if (cd "$out/sink" && "$out/audit" "$out/input.ao") 3<&- </dev/null >"$out/stdout" 2>"$out/stderr"; then
        rc=0
    else
        rc=$?
    fi
    rmdir "$out/sink"
    cmp "$1" "$out/input.ao"
    if test "$rc" = "$2" && test -f "$out/stdout" && test "$(wc -c < "$out/stdout")" -eq 0 && cmp "$out/wanted" "$out/stderr"; then
        return 0
    fi
    printf 'Refusal audit mismatch in %s (exit %s)\n' "$1" "$rc" >&2
    cat "$out/stderr" >&2
    exit 1
}

n=0
seen=' '
classes=0
# Consume paths and expected rows in lockstep, rejecting extras on either side.
exec 3<tools/negative.expected
for source in tests/corpus/neg/*.ao; do
    read -r file stage code line col <&3
    test "$file" = "${source##*/}"
    case "$code" in 20[1-7]|30[1-6]) ;; *) exit 2 ;; esac
    case "$seen" in *" $code "*) ;; *) seen="$seen$code "; classes=$((classes+1)) ;; esac
    printf 'GATE_FAIL stage=%s gate=%s file_id=1 line=%s col=%s\n' "$stage" "$code" "$line" "$col" >"$out/wanted"
    check_sample "$source" 1
    n=$((n+1))
done
if read -r extra <&3; then exit 2; fi
exec 3<&-
test "$classes" -eq 13
: >"$out/wanted"
positive=0
for source in tests/corpus/pos/*.ao; do
    check_sample "$source" 0
    positive=$((positive+1))
done
test "$positive" -eq 4
# Boundary probes alter one cause at a time. They test the control auditor,
# independently of the four EBNF derivation fixtures.
cat >"$out/neighbors.ao" <<'AO'
"""# // 0o7 packet<trit>
    loop := 3.14"""
substrate host
wiring Reader:
    mount fd_stream at /between/clean as soliton<trit>
    ctl /between/clean set (fd = 2)
rule token() -> soliton<trit>:
    yield "# // := [1] 0o7"
scope Valid at SELF |- e2 over (0, 128]:
    nuclide U = 92.146
    input a as addr
    input b as addr
    input flash as open<num>
    input prior as soliton<trit>
    carrier x as soliton<trit> = 0t+
    a --(RCD)--> b
    boundaries A -> B
    at A:
        a >< b => observe weight
        a <-> b => observe topology
        #flash => observe count
        flash.n_open => observe n
        respool flash => next /between/clean
        fold(x) => next y
    at B:
        fuse(prior) => next x
    audit:
        U == 92.146
        U != 92.145
AO
check_sample "$out/neighbors.ao" 0
while IFS= read -r line; do
    case "$line" in
        "    let x33 ="*) printf '    yield x32\n'; break ;;
        *) printf '%s\n' "$line" ;;
    esac
done <tests/corpus/neg/v03_rank.ao >"$out/rank32.ao"
check_sample "$out/rank32.ao" 0
while IFS= read -r line; do
    case "$line" in
        "    let root ="*) printf '    let root = ArenaCell(1, 128, 1, 1, 64, 0)\n' ;;
        *) printf '%s\n' "$line" ;;
    esac
done <tests/corpus/neg/v05_dangling.ao >"$out/retained.ao"
check_sample "$out/retained.ao" 0
while IFS= read -r line; do
    case "$line" in
        "    green --(RCD)--> blue") ;;
        *) printf '%s\n' "$line" ;;
    esac
done <tests/corpus/neg/c07_clique.ao >"$out/sparse.ao"
check_sample "$out/sparse.ao" 0
printf 'stack_kib=%s exact_refusals=%s classes=%s empty_stdout=%s empty_sink=%s positives=%s neighbors=4\n' "$(ulimit -Hs)" "$n" "$classes" "$n" "$n" "$positive"
