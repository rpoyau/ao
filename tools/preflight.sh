#!/bin/sh
# Run inside each stack profile with original seed worktrees mounted read-only.
set -eu
export LC_ALL=C GIT_OPTIONAL_LOCKS=0
ulimit -c 0
d=$1 c=$2 k=$3 work=$4
limit=$(ulimit -Ss)
test "$limit" = "$(ulimit -Hs)"
case $limit in 2048|8192) ;; *) exit 1 ;; esac
printf 'stack_kib=%s core=%s locale=%s\n' "$limit" "$(ulimit -c)" "$LC_ALL"
verify_root() {
    test "$(git -C "$1" rev-parse HEAD)" = "$3"
    test "$(git -C "$1" rev-parse "refs/remotes/origin/$2")" = "$3"
    git -C "$1" -c core.fsmonitor=false status --porcelain=v1 --untracked-files=all > "$work/status"
    test -s "$work/status" && { cat "$work/status" >&2; exit 1; }
    printf '%s %s clean\n' "$2" "$3"
}
verify_root "$d" dev 797d790b7d3db8c295f5f721bcff873a06ba5cff
verify_root "$c" dev 05f835b6634471a8fa778274b9973c2a797da2de
verify_root "$k" main b58c2ba8aacba4dfd3931072b84845e610fd8ebc
check_hash() {
    actual=$(sha256sum "$1")
    test "${actual%% *}" = "$2"
    printf '%s %s\n' "$2" "${1##*/}"
}
check_hash "$d/_build/bin/dec" d365e182bf3c0737f724e7bcf052f1651d83665b34461bdbf9336f94d66b84ad
check_hash "$c/_build/bin/ciq" 5dffeebcab7a48479d98655ed95a783d00829b7456e7cef697f2f0dcd0449f62
check_hash "$c/_build/bin/typst" 61f743dccaaf7d763072ae046ad71f2303752e78d499d319043248f894602f45
test "$(wc -c < "$d/_build/bin/dec")" -eq 1246026
test "$(wc -c < "$c/_build/bin/ciq")" -eq 1849887
for root in one two; do
    for stage in b c; do cmp "$d/_build/bin/dec" "$d/_build/d4/$root/stage-$stage"; done
    for stage in B C; do cmp "$c/_build/bin/ciq" "$c/_build/p7_aod_03-final/promoted/$root/ciq-$stage"; done
done
printf 'two_roots B=C=installed dec ciq\n'
(
    cd "$c"
    git ls-files > "$work/tracked"
    grep -Ev '^(_build/|tasks/patches/|tasks/reports/)' "$work/tracked" | sort > "$work/canonical"
    test "$(wc -l < "$work/canonical")" -eq 1039
    xargs -d '\n' sha256sum < "$work/canonical" > "$work/hashes"
    while read -r digest name; do printf '%s\000%s\n' "$name" "$digest"; done < "$work/hashes" > "$work/ciq.tree"
    check_hash "$work/ciq.tree" 2e238b01fa33a0f5623b7ff2dce7889a2940be1fbcc4a9e69c8b457d648092ca
)
check_hash SPEC.md c1da568ef134e45f3fd14afbeae659f09b6b779ab03037ba6bf452814476d0ad
check_hash spec/grammar/ao-v0.1.ebnf 16a52567a43399eb0982cc24a9864333a80b6961b9cf67ad51311c9a0bef9a8e
check_hash baselines/dec-ciq-baseline.json 4b12a003dd838cf6a52cb06963a625ff1adaac65d74f095fac33aca42770ff5a
find . -path ./.git -prune -o \( -name Cargo.toml -o -name '*.rs' -o -name '*.c' -o -name '*.S' -o -name '*.py' -o -name '*.js' -o -name '*.mjs' -o -name '*.cjs' -o -name '*.ts' -o -name package.json -o -path '*/.github/workflows' \) -print > "$work/foreign"
if test -s "$work/foreign"; then cat "$work/foreign" >&2; exit 1; fi
printf 'foreign=0\n'
