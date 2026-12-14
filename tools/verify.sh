#!/bin/sh
# Two fresh source paths per stack. No reuse of incremental builds or test ELFs.
set -eu
export LC_ALL=C GIT_OPTIONAL_LOCKS=0
unset AO_BINDINGS AO
ulimit -c 0
umask 077
cd "$(dirname "$0")/.."
home=$(pwd -P)
work=$(mktemp -d "${TMPDIR:-/tmp}/ao-verify.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
trap 'exit 1' INT TERM HUP
log=${1:-$work/report}
mkdir "$log"
log=$(cd "$log" && pwd -P)
git ls-files --cached --others --exclude-standard | sort -u > "$work/paths"
tar -cf "$work/source.tar" --no-recursion -T "$work/paths"
rustc --edition=2021 -O bootstrap/src/bin/measure.rs -o "$work/measure"
digest() { sha256sum < "$1" | cut -d' ' -f1; }
module() {
    src=$1
    name=${src##*/}
    elf=$root/_build/$name
    printf '%s\n' "$src"
    "$ao" check --compiler-receipt "$raw/$name.check" "$src"
    test "$(wc -l < "$raw/$name.check")" -eq 6
    for engine in algebra markov all; do
        "$ao" verify --engine "$engine" "$src" > "$work/$engine"
    done
    cmp "$work/algebra" "$work/markov"
    cmp "$work/algebra" "$work/all"
    "$work/measure" run "$raw/$name.peak" "$ao" build --compiler-receipt "$raw/$name.ledger" "$src" -o "$elf"
    "$work/measure" ledger "$raw/$name.ledger" > "$stable/$name.slab"
    grep -q '^""".*"""$' "$src"
    sed '1d' "$src" > "$work/off.ao"
    { printf '"""swapped // := 0o9 # \\ """\n'; cat "$work/off.ao"; } > "$work/swap.ao"
    for variant in off swap; do
        "$ao" build "$work/$variant.ao" -o "$work/changed"
        cmp "$elf" "$work/changed"
        "$ao" verify "$work/$variant.ao" > "$work/out"
        cmp "$work/algebra" "$work/out"
    done
    readelf -Wl "$elf" > "$work/headers"
    if grep -E 'RWE|INTERP|DYNAMIC' "$work/headers"; then exit 1; fi
    printf 'substrate\n' | "$elf" > "$stable/$name.stdout"
    printf 'substrate\n' | "$ao" run "$src" > "$work/run"
    cmp "$work/algebra" "$stable/$name.stdout"
    cmp "$work/algebra" "$work/run"
    printf '%s\t1\t%s\t%s\t%s\n' "$src" "$(digest "$elf")" "$(digest "$stable/$name.stdout")" "$(digest "$stable/$name.slab")" >> "$stable/modules.tsv"
    if test "$src" = docs/ao_manual.ao; then
        "$ao" weave --format all "$src" --out "$stable/manual"
        for variant in off swap; do
            "$ao" weave "$work/$variant.ao" --out "$work/$variant"
            diff -r "$stable/manual" "$work/$variant"
        done
        for kind in jitui typst jitcli; do "$ao" weave "$src" --format "$kind" --out "$work/single"; done
        diff -r "$stable/manual" "$work/single"
        if test -n "${TYPST:-}"; then test -s "$stable/manual/ao-manual.pdf"; fi
    fi
}
profile() (
    stack=$1
    label=$2
    ulimit -Ss "$stack"
    ulimit -Hs "$stack"
    tag=$stack-$label
    root=$work/$tag
    mkdir "$root" "$log/$tag"
    tar -xf "$work/source.tar" -C "$root"
    raw=$log/$tag/raw
    stable=$log/$tag/stable
    mkdir "$raw" "$stable"
    sh tools/preflight.sh > "$raw/preflight"
    cd "$root"
    sh tools/build.sh
    ao=$root/_build/bin/ao
    sha256sum _build/bin/ao _build/kernel.o > "$stable/compiler.sha256"
    "$ao" audit > "$stable/audit"
    printf 'module\tderivations\telf_on_off_swap_sha256\talgebra_markov_aot_sha256\tpass_sha256\n' > "$stable/modules.tsv"
    for src in tests/corpus/pos/*.ao compiler/*.ao runtime/*.ao docs/ao_manual.ao; do module "$src"; done
    printf 'and\nor\nnot\ndiv\ndot\nsum\nyro\nvkick\nflip0H\npass0\nsum1\n' | _build/lex.ao > "$stable/classified"
    printf 'AND\nOR\nNOT\nDIV\nDOT\nSUM\nYRO\nVKICK\nFLIP\nPASS\nID\n' | cmp - "$stable/classified"
    printf 'substrate\nrespool\n=>\n|-\nother\n' | _build/host_streaming_lexer.ao > "$stable/lexer"
    printf 'SUBSTRATE\nRESPOOL\nCOMMIT\nADDR\nNAME\n' | cmp - "$stable/lexer"
    # Exercise a different journal and populated zero-omitting store. A
    # counterfactual must mask the matching key without mutating the base.
    printf 's 1 0 0 0 1\nR_k 1 2 0 -3\n' > "$work/alternate"
    AO_BINDINGS="$work/alternate" "$ao" build tests/corpus/pos/dn02_operative_kernel.ao -o "$work/populated"
    "$work/populated" </dev/null > "$stable/store"
    grep -Fxq 'without_s=2' "$stable/store"
    grep -Fxq 'changed=1' "$stable/store"
    # The unselected division is partial. A resonance must short-circuit.
    cat > "$work/guards.ao" <<'AO'
substrate pure
rule safe(n: num) -> num:
    resonate n:
        | 0 => 42
        | positive => 42 / positive
scope Fraction over (0, 8]:
    nuclide isotope = 92.146
    at Sample:
        safe(arg(0, 0)) => observe value
    audit:
        isotope == 92.146
        isotope != 92.145
AO
    "$ao" build "$work/guards.ao" -o "$work/guarded"
    "$work/guarded" </dev/null > "$stable/guarded"
    printf '7\n' | "$work/guarded" >> "$stable/guarded"
    printf 'value=42\nvalue=6\n' | cmp - "$stable/guarded"
    for suffix in vkick yro; do
        printf 'substrate pure\nrule Probe() -> num:\n    yield sum %s\n' "$suffix" > "$work/bare.ao"
        status=0
        "$ao" check "$work/bare.ao" > "$work/stdout" 2> "$stable/bare-$suffix" || status=$?
        test "$status" = 1
        test ! -s "$work/stdout"
        printf 'GATE_FAIL stage=parse gate=203 file_id=1 line=3 col=15\n' | cmp - "$stable/bare-$suffix"
    done
    NEGATIVE_LOG=$stable/refusals.log sh tools/negative.sh > "$raw/negatives"
    GATES_LOG=$stable/windows.log sh tools/gates.sh > "$raw/gates"
    if test "$label" = root-one; then
        AO_NATIVE="$root/_build/kernel.o" CARGO_TARGET_DIR="$root/_build/cargo" cargo test --offline --frozen --release --manifest-path bootstrap/Cargo.toml -- --test-threads=1 > "$raw/unit"
        rustc --edition=2021 -O --test bootstrap/src/bin/measure.rs -o _build/ledger-test
        _build/ledger-test >> "$raw/unit"
    fi
    if test "$tag" != 2048-root-one; then
        diff -r "$log/2048-root-one/stable" "$stable"
        original=$work/2048-root-one/_build
        cmp "$original/bin/ao" "$ao"
        for elf in _build/*.ao; do cmp "$elf" "$original/${elf##*/}"; done
    fi
    cat "$stable/audit" "$raw/negatives" "$raw/gates"
    printf '%s compiled %s modules\n' "$tag" "$(($(wc -l < "$stable/modules.tsv")-1))"
)
for stack in 2048 8192; do
    for label in root-one root-two; do profile "$stack" "$label"; done
done
cd "$home"
sh tools/build.sh
cmp "$work/2048-root-one/_build/bin/ao" _build/bin/ao
BASELINE_EVIDENCE="$log/paired" sh tools/baseline.sh --repeat 5 > "$log/baseline.json"
cmp "$log/paired/run-1-stack-2048/stable" "$log/2048-root-one/stable/window_regimes_rc.ao.slab"
# TRACE_DIR allows a ptrace-enabled host to supply the same independent
# syscall evidence when a sandbox cannot grant PTRACE_TRACEME.
if test -n "${TRACE_DIR:-}"; then cp -R "$TRACE_DIR" "$log/trace"
else sh tools/trace.sh "$log/trace"; fi
head -1 "$log/2048-root-one/stable/compiler.sha256" | cmp - "$log/trace/compiler.sha256"
for stack in 2048 8192; do
    d=$log/trace/$stack
    "$work/measure" ledger "$d/ledger" "$d/compiler.trace" > "$work/stable"
    cmp "$log/paired/run-1-stack-2048/stable" "$work/stable"
    cmp "$log/$stack-root-one/stable/window_regimes_rc.ao.stdout" "$d/result"
    sha256sum < "$work/$stack-root-one/_build/window_regimes_rc.ao" | cmp - "$d/image.sha256"
    printf '+++ exited with 0 +++\n' | cmp - "$d/native.trace"
done
printf 'Fresh captures 5/5 at both stack limits. Seed, ledgers, native images and editions match across four builds.\n'
