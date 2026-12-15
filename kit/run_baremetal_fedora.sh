#!/usr/bin/env bash
# Standalone Offline Bare-Metal Fedora 45 Readiness Runner for a|Omega 2.0 (Task 10 / BND-20261215-10)
#
# Executes zero-network (--offline --locked) verification of all 28/28 gates (F1-F15,
# 20/20 compile-fail, 33/33 hostile fixtures): fused-cut 3-tier W^X RX JIT, live RDTSCP
# /hw/tier0 closed-loop promotion/demotion, real Linux Landlock ruleset probe, passive
# /sys/class/powercap/intel-rapl:0/energy_uj delta probe (V04 = 304), elastic /between/mem
# (/proc/self/maps + VmRSS + 100k zero-malloc hot-cut), wear-safe append-only fallocate SSD
# /between/store (supporting physical NVMe via --tmpdir), and natural-beat fixed-window
# async 1-vs-2 core SPSC / per-core JIT scaling across both P+P and hybrid P+E pairs.
#
# Usage:
#   ./kit/run_baremetal_fedora.sh [--cpus 0,2 | --cpu N] [--tmpdir DIR] [--outdir DIR] [--offline-smoke]
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WORKSPACE_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
MANIFEST="$WORKSPACE_ROOT/Cargo.toml"

ONLINE_CPUS="$(nproc 2>/dev/null || echo 1)"
if [[ "$ONLINE_CPUS" -ge 2 ]]; then
    CPU_PIN="0,1"
else
    CPU_PIN="0"
fi
OUTDIR="$WORKSPACE_ROOT/baremetal-receipts"
CUSTOM_TMPDIR=""
OFFLINE_SMOKE=0

while [[ $# -gt 0 ]]; do
    case "$1" in
        --cpus|--cpu)
            CPU_PIN="$2"
            shift 2
            ;;
        --tmpdir)
            CUSTOM_TMPDIR="$2"
            shift 2
            ;;
        --outdir)
            OUTDIR="$2"
            shift 2
            ;;
        --offline-smoke)
            OFFLINE_SMOKE=1
            shift
            ;;
        -h|--help)
            sed -n '2,16p' "$0"
            exit 0
            ;;
        *)
            echo "ERROR: unknown argument: $1" >&2
            exit 2
            ;;
    esac
done

mkdir -p "$OUTDIR"
if [[ -n "$CUSTOM_TMPDIR" ]]; then
    mkdir -p "$CUSTOM_TMPDIR"
    export TMPDIR="$CUSTOM_TMPDIR"
fi
ACTIVE_TMPDIR="${TMPDIR:-/tmp}"
TMPDIR_FS_HINT="$(stat -f -c %T "$ACTIVE_TMPDIR" 2>/dev/null || echo unknown)"
export AO2_TMPDIR_FS_HINT="$TMPDIR_FS_HINT"

ulimit -c 0
export LC_ALL=C
export RUSTFLAGS="-D warnings"

# Resolve taskset prefix upfront so BOTH cargo test AND afc-audit run pinned to the assigned CPUs
RUN_PREFIX=()
if command -v taskset >/dev/null 2>&1 && taskset -c "$CPU_PIN" true >/dev/null 2>&1; then
    RUN_PREFIX=(taskset -c "$CPU_PIN")
elif command -v taskset >/dev/null 2>&1 && taskset -c 0 true >/dev/null 2>&1; then
    echo "NOTE: taskset -c $CPU_PIN unavailable; falling back to single CPU 0"
    RUN_PREFIX=(taskset -c 0)
else
    echo "NOTE: taskset unavailable; running unpinned"
fi

echo "=== a|Omega 2.0 Bare-Metal Readiness Kit (Task 10 / BND-20261215-10) ==="
echo "Host: $(uname -a)"
echo "Online CPUs: $ONLINE_CPUS | CPU pin: $CPU_PIN | Mode: $([[ $OFFLINE_SMOKE -eq 1 ]] && echo OFFLINE_SMOKE || echo FULL_BAREMETAL)"
echo "TMPDIR: $ACTIVE_TMPDIR (fs=$TMPDIR_FS_HINT)"
echo "Rustc: $(rustc --version)"
echo "Cargo: $(cargo --version)"
echo "Manifest: $MANIFEST"

# 1. Verify afc-core #![no_std] offline & locked
echo "[1/4] Checking afc-core (#![no_std], --offline --locked)..."
cargo check --manifest-path "$MANIFEST" -p afc-core --no-default-features --offline --locked

# 2. Run pinned workspace tests offline & locked (prevents scheduler migration onto unpinned SMT/E-cores)
if [[ $OFFLINE_SMOKE -eq 1 ]]; then
    echo "[2/4] Running pinned core + runtime + Stratum-2 target tests on CPUs $CPU_PIN (--offline --locked)..."
    "${RUN_PREFIX[@]}" cargo test --manifest-path "$MANIFEST" -p afc-core -p ao-runtime -p ao-target-x86_64 --offline --locked
else
    echo "[2/4] Running pinned full workspace tests on CPUs $CPU_PIN (--offline --locked)..."
    "${RUN_PREFIX[@]}" cargo test --manifest-path "$MANIFEST" --workspace --offline --locked
fi

# 3. Build --release offline & locked
echo "[3/4] Building afc-audit --release (--offline --locked)..."
cargo build --release --manifest-path "$MANIFEST" -p afc-audit --offline --locked

AUDIT_BIN="${CARGO_TARGET_DIR:-$WORKSPACE_ROOT/target}/release/afc-audit"
if [[ ! -x "$AUDIT_BIN" ]]; then
    echo "ERROR: built binary not found at $AUDIT_BIN" >&2
    exit 1
fi

# 4. Execute pinned bare-metal verification (28/28 gates) + natural-beat async PERF-01 + Landlock/RAPL/Mem/Store/Multicore receipt
echo "[4/4] Executing afc-audit --verify-all --bare-metal-probe on CPUs $CPU_PIN (TMPDIR fs=$TMPDIR_FS_HINT)..."
"${RUN_PREFIX[@]}" "$AUDIT_BIN" \
    --verify-all \
    --bare-metal-probe \
    --tmpdir-fs-hint "$TMPDIR_FS_HINT" \
    --out "$OUTDIR/acceptance-baremetal.json" \
    --perf-out "$OUTDIR/perf-baremetal.json" \
    --bare-metal-out "$OUTDIR/baremetal-receipt.json"

(
    cd "$OUTDIR"
    sha256sum acceptance-baremetal.json perf-baremetal.json baremetal-receipt.json > SHA256SUMS-baremetal
)

echo "=== BARE-METAL KIT COMPLETE (28/28 GATES · BND-20261215-10) ==="
echo "Receipts written to: $OUTDIR"
cat "$OUTDIR/SHA256SUMS-baremetal"
