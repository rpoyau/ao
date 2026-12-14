#!/bin/sh
# Audit the parent directly from objects. No network or external seed needed.
set -eu
export LC_ALL=C GIT_OPTIONAL_LOCKS=0
ulimit -c 0
cd "$(dirname "$0")/.."
stack=$(ulimit -Ss)
test "$stack" = "$(ulimit -Hs)"
case "$stack" in 2048|8192) ;; *) exit 2 ;; esac
test "$(uname -sm)" = 'Linux x86_64'
work=$(mktemp -d "${TMPDIR:-/tmp}/ao-preflight.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM
base=5f07064d109fe4fbd0530b5a4b27f0d87922c66c
git merge-base --is-ancestor "$base" HEAD
test "$(git rev-parse "$base^{tree}")" = b15335cd37ad88c854f0767b179cbb62c7051798
git ls-tree -r --name-only "$base" | sort > "$work/parent"
test "$(wc -l < "$work/parent")" -eq 88
while IFS= read -r path; do
    git show "$base:$path" > "$work/file"
    printf '%s\0%s\n' "$path" "$(sha256sum < "$work/file" | cut -d' ' -f1)"
    case "$path" in tests/corpus/neg/*.ao) cmp "$work/file" "$path" ;; esac
done < "$work/parent" > "$work/index"
test "$(sha256sum < "$work/index" | cut -d' ' -f1)" = 15f49215e250edebb87c1982a23e4597eb4847dfe62be4026d1e4656db340912
sha256sum --check --status - <<'PINS'
521006925e39896c056120f88ffa4761b95c3d521c72f7dfa195e3e04dec76f4  SPEC.md
4e54e5fc80b3fe7186112f50930c29d2a261d160808452b7ed57c854496bf661  spec/grammar/ao.ebnf
c89bd33031e14fa154835517be3de4d377fb27a2ce4b668a023b18e54ef029f9  spec/ir/soliton-cell.layout
4b12a003dd838cf6a52cb06963a625ff1adaac65d74f095fac33aca42770ff5a  baselines/dec-ciq-baseline.json
PINS
if test -n "${AO_SPEC:-}"; then cmp "$AO_SPEC" SPEC.md; fi
if test -n "${TYPST:-}"; then
    test "$(sha256sum < "$TYPST" | cut -d' ' -f1)" = 61f743dccaaf7d763072ae046ad71f2303752e78d499d319043248f894602f45
fi
{
    sed -n '/6\. Reconciled 64-Byte/,$p' SPEC.md | sed '1s/^.*6\. Reconciled/6. Reconciled/; $d'
    printf '\r\n'
    sed -n '/^1\.2 Six O(1) Cell-Count/,/^3\. Native Tri-Projection/p' SPEC.md | sed '$d'
} > "$work/layout"
cmp spec/ir/soliton-cell.layout "$work/layout"
sed -n '/(\* spec\/grammar/,/^dedent .*DEDENT/p' SPEC.md | tr -d '\r' | sed '/^$/d;1s/^[^(]*//' > "$work/grammar"
cmp spec/grammar/ao.ebnf "$work/grammar"
test ! -e tests/a1
test ! -e .github/workflows
test ! -e tools/negative.dec
git ls-files --cached --others --exclude-standard | sort -u > "$work/tree"
test "$(grep -c '\.ebnf$' "$work/tree")" = 1
test "$(grep -c '^tests/corpus/pos/.*\.ao$' "$work/tree")" = 9
test "$(grep -c '^tests/corpus/neg/.*\.ao$' "$work/tree")" = 110
while IFS= read -r f; do
    test -f "$f" && test ! -L "$f" || exit 1
    case "$f" in
        bootstrap/src/*.rs|bootstrap/Cargo.toml|bootstrap/Cargo.lock) ;;
        *.rs|*Cargo.toml|*Cargo.lock|*.c|*.S|*.s|*.py|*.ts|*.js|*.cpp|*.mjs|*/build.rs|compiler/*.dec|runtime/*.dec|.github/workflows/*|_build/*)
            echo "prohibited source $f" >&2; exit 1 ;;
    esac
    case "$f" in */build.rs|build.rs) exit 1 ;; esac
    test "$(od -An -tx1 -N4 "$f" | tr -d ' ')" != 7f454c46
done < "$work/tree"
if grep -REn 'f32|f64|proc_macro' bootstrap/src; then exit 1; fi
test "$(grep -c '^\[\[package\]\]' bootstrap/Cargo.lock)" = 1
grep -qx '\[dependencies\]' bootstrap/Cargo.toml
test "$(cargo tree --manifest-path bootstrap/Cargo.toml --offline --frozen --depth 1 --prefix none | wc -l)" = 1
printf 'stack_KiB=%s parent=%s files=88 spec=match grammar=match layout=match frozen=match foreign=0 crates=0 floats=0 elf=0\n' "$stack" "$base"
