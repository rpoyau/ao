# Fedora 45 bare-metal verification

Run the commands below in the workspace root. The reference host is an Intel
Core i7-13700H. CPUs 0 and 2 are distinct performance cores, and 12 is an
efficiency core. Check `lscpu -e`, the allowed CPU mask and the core types
under `/sys/devices/cpu_core` and `/sys/devices/cpu_atom` before using these IDs.

## Prepare physical scratch

Pick a private directory on an NVMe-backed mount. Check the underlying block
devices with `lsblk`, including any encryption or volume mapper layers.
A filesystem name alone cannot establish the transport. The reference host
uses Btrfs on an encrypted NVMe partition.

```bash
set -eu
umask 077
export LC_ALL=C RUSTFLAGS="-D warnings"
ulimit -c 0
mkdir -p "$HOME/.cache"
work=$(mktemp -d "$HOME/.cache/ao-verify.XXXXXXXX")
mkdir "$work/nvme"
findmnt -T "$work/nvme"
lsblk -o NAME,TYPE,TRAN,FSTYPE,MOUNTPOINTS
stat -f -c %T "$work/nvme"
```

## Run and compare

Continue in the same Bash session after confirming NVMe backing.
Each subshell sets its own soft and hard stack limits in KiB. The runner pins
the workspace tests and release audit. Reject fallback or unpinned results.

```bash
verify_pair() (
    ulimit -Ss "$1"
    ulimit -Hs "$1"
    taskset -c "$2" true
    ./kit/run_baremetal_fedora.sh --cpus "$2" --tmpdir "$work/nvme" --outdir "$work/$3"
    cd "$work/$3"
    sha256sum --check SHA256SUMS-baremetal
)
verify_pair 8192 0,2 pcore
verify_pair 2048 0,2 small
cmp "$work/pcore/acceptance-baremetal.json" "$work/small/acceptance-baremetal.json"
verify_pair 8192 0,12 hybrid
```

## Interpret the receipts

- `acceptance-baremetal.json` records G1–G28 and retains the Task 08 schema
  for comparison with the frozen baseline. Require 28 passes on each run.
- `perf-baremetal.json` records the three fused tiers, SafeReg, CPU affinity,
  the live hardware loop, memory and store telemetry. In a 2 ms window,
  each worker completes independent 64-step cuts. The hybrid run requires
  Tier 2 and SafeReg throughput scaling above 1,000 per mille, a Tier 2
  core-0/core-1 cut ratio above 1,000 per mille and zero check failures.
  Compare the cut counts as well as the rates. Check both allocation counters
  over 100,000 steps, maps 1 → 4 → 1 and a successful hole punch.
- `baremetal-receipt.json` summarizes the Task 10 probe. Check the actual pair,
  filesystem, Landlock ABI 11 with positive and negative controls, and passive
  RAPL digest equality. Record the exact permission error if the counter is
  inaccessible. Do not change host permissions to collect energy readings.
- `SHA256SUMS-baremetal` covers the three JSON files. Keep each run separate.
