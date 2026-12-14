#!/bin/sh
# Run from the repository root with a single fixed soft and hard stack.
set -eu
export LC_ALL=C
ulimit -c 0
umask 077
ao=${AO:-_build/bin/ao}
case $ao in /*) ;; *) ao=$PWD/$ao ;; esac
test -x "$ao"
test "$(ulimit -Hs)" = "$(ulimit -Ss)"
case $(ulimit -Hs) in 2048|8192) ;; *) exit 2 ;; esac
out=$(mktemp -d "${TMPDIR:-/tmp}/ao-negative.XXXXXXXX")
trap 'rm -rf "$out"' EXIT
trap 'exit 1' HUP INT TERM

# Check both roots of trust before enumerating in lockstep. Even removal
# of a source and its corresponding expected diagnostic must fail closed.
sha256sum tests/corpus/neg/*.ao > "$out/digests"
digest=$(sha256sum < "$out/digests")
test "${digest%% *}" = 46bbe30f004df460f7244ea0113a3b2c8030b3c1e0d4e9e83879d90c7f486818
digest=$(sha256sum < tools/negative.expected)
test "${digest%% *}" = c9f2388b468f67d452fdeb6725544a0e8a9b38f60eefd385e8e2598bec19654d

# The compiler sees identical paths, no expectations and a fresh empty sink.
# Keep stdout and stderr outside its workspace. Check both directory levels.
check_sample() {
    source=$1
    expected_status=$2
    shift 2
    if test "$#" = 0; then set -- check; fi
    mkdir "$out/run" "$out/run/sink"
    cp "$source" "$out/run/input.ao"
    rc=0
    (cd "$out/run/sink" && "$ao" "$@" ../input.ao) 3<&- </dev/null >"$out/stdout" 2>"$out/stderr" || rc=$?
    cmp "$source" "$out/run/input.ao"
    rm "$out/run/input.ao"
    rmdir "$out/run/sink" "$out/run"
    if test "$rc" = "$expected_status" && test "$(wc -c < "$out/stdout")" -eq 0 && cmp "$out/wanted" "$out/stderr"; then
        printf '%s exit=%s stdout=0 artifacts=0 ' "${source##*/}" "$rc" >> "$out/cases"
        if test "$rc" = 0; then echo OK >> "$out/cases"; else cat "$out/stderr" >> "$out/cases"; fi
        return 0
    fi
    printf 'Audit mismatch in %s (exit %s)\n' "$source" "$rc" >&2
    cat "$out/stderr" >&2
    exit 1
}

n=0
seen=' '
classes=0
exec 3<tools/negative.expected
for source in tests/corpus/neg/*.ao; do
    read -r file stage code line col <&3
    test "$file" = "${source##*/}"
    case "$seen" in *" $code "*) ;; *) seen="$seen$code "; classes=$((classes+1)) ;; esac
    printf 'GATE_FAIL stage=%s gate=%s file_id=1 line=%s col=%s\n' "$stage" "$code" "$line" "$col" >"$out/wanted"
    case "$code" in
        20[1-7]|30[1-6]) check_sample "$source" 1 ;;
        601|617|621) check_sample "$source" 1 verify --engine all ;;
        *) exit 2 ;;
    esac
    n=$((n+1))
done
if read -r extra <&3; then exit 2; fi
exec 3<&-
test "$classes" -eq 16
test "$n" -eq 110
: >"$out/wanted"

# Recover the previously undeclared edge. Preserve this declaration
# through grouping, including 32 nested pairs on the first operand.
grouped=0
for depth in 0 1 2 8 32; do
    operand=a
    d=$depth
    while test "$d" -gt 0; do
        operand="($operand)"
        d=$((d-1))
    done
    sed '4a\
    a --(RCD)--> b' tests/corpus/neg/v02_contact.ao |
        sed "s/a >< b/$operand >< b/" > "$out/linked-$depth.ao"
    check_sample "$out/linked-$depth.ao" 0
    grouped=$((grouped+1))
done
test "$grouped" -eq 5
positive=0
for source in tests/corpus/pos/*.ao; do
    check_sample "$source" 0
    positive=$((positive+1))
done
test "$positive" -eq 9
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

if test -n "${NEGATIVE_LOG:-}"; then cp "$out/cases" "$NEGATIVE_LOG"; fi
printf 'stack_kib=%s exact_refusals=%s classes=%s empty_stdout=%s empty_sink=%s positives=%s grouping=%s neighbors=4\n' "$(ulimit -Hs)" "$n" "$classes" "$n" "$n" "$positive" "$grouped"
