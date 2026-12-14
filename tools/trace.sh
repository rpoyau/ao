#!/bin/sh
# Reconcile each slab with its own successful syscall pair in order.
set -eu
export LC_ALL=C
ulimit -c 0
cd "$(dirname "$0")/.."
work=$(mktemp -d "${TMPDIR:-/tmp}/ao-trace.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM
d=$1
mkdir "$d"
ao=$PWD/_build/bin/ao
rustc -O --edition=2021 bootstrap/src/bin/measure.rs -o "$work/measure"
sha256sum _build/bin/ao > "$d/compiler.sha256"
for stack in 2048 8192; do (
    ulimit -Ss "$stack"
    ulimit -Hs "$stack"
    test "$(ulimit -Ss)" = "$stack"
    test "$(ulimit -Hs)" = "$stack"
    dir=$d/$stack
    mkdir "$dir"
    strace -e trace=mmap,munmap -o "$dir/compiler.trace" "$ao" build \
        --compiler-receipt "$dir/ledger" tests/corpus/pos/window_regimes_rc.ao -o "$work/image"
    "$work/measure" ledger "$dir/ledger" "$dir/compiler.trace" > "$dir/stable"
    sha256sum < "$work/image" > "$dir/image.sha256"
    strace -e trace=mmap,munmap,mremap,brk -o "$dir/native.trace" "$work/image" </dev/null > "$dir/result"
    if grep -E '^(mmap|munmap|mremap|brk)\(' "$dir/native.trace"; then exit 1; fi
    grep -Fqx '+++ exited with 0 +++' "$dir/native.trace"
    printf 'stack_KiB=%s traced_pass_pairs=6 native_memory_syscalls=0\n' "$stack"
); done
for f in stable image.sha256 result; do cmp "$d/2048/$f" "$d/8192/$f"; done
