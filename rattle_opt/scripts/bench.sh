#!/usr/bin/env bash
# Pinned CPU-0 multi-arm benchmark & two-reference parity script for sparsemat/sprs.
# Compares unmodified upstream/master vs perf/csr-spmv-unroll vs rattle-base vs rattle-opt.
set -euo pipefail

ROUNDS="${1:-25}"
RATTLE_OPT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
REPO_DIR="$(cd "$RATTLE_OPT_DIR/.." && pwd)"
SO_PATH="$RATTLE_OPT_DIR/build/libsprs_rattle.so"
WORK_DIR="${SPRS_BENCH_WORK:-$HOME/scratch/sprs-bench-run}"

cleanup() {
    rm -rf "$WORK_DIR"
}
trap cleanup EXIT

if [ ! -f "$SO_PATH" ]; then
    echo "Building libsprs_rattle.so via Bazel..."
    DISK_CACHE="${RATTLE_BAZEL_DISK_CACHE:-$HOME/.cache/rattle-bazel-disk-cache}"
    mkdir -p "$RATTLE_OPT_DIR/build" "$DISK_CACHE"
    (cd "$RATTLE_OPT_DIR" && bazel build --disk_cache="$DISK_CACHE" //:sprs_bridge //:libsprs_rattle.so)
    cp -f "$RATTLE_OPT_DIR/bazel-bin/libsprs_rattle.so" "$SO_PATH"
fi

rm -rf "$WORK_DIR"
mkdir -p "$WORK_DIR/upstream" "$WORK_DIR/native" "$WORK_DIR/harness_up" "$WORK_DIR/harness_nat" "$WORK_DIR/lib"
cp -f "$SO_PATH" "$WORK_DIR/lib/libsprs_rattle.so"

UP_SHA="$(git -C "$REPO_DIR" rev-parse --short upstream/master)"
NAT_SHA="$(git -C "$REPO_DIR" rev-parse --short perf/csr-spmv-unroll)"
echo "Host: $(lscpu | awk -F: '/Model name/{gsub(/^ +/,"",$2); print $2; exit}')"
echo "Compiler: $(rustc --version)"
echo "Upstream base: upstream/master ($UP_SHA)"
echo "Native topic : perf/csr-spmv-unroll ($NAT_SHA)"
echo "Rounds: $ROUNDS (pinned to CPU 0 via taskset -c 0)"

git -C "$REPO_DIR" archive upstream/master | tar -x -C "$WORK_DIR/upstream"
git -C "$REPO_DIR" archive perf/csr-spmv-unroll | tar -x -C "$WORK_DIR/native"
cp -r "$RATTLE_OPT_DIR/harness"/* "$WORK_DIR/harness_up/"
cp -r "$RATTLE_OPT_DIR/harness"/* "$WORK_DIR/harness_nat/"
rm -rf "$WORK_DIR/harness_up/target" "$WORK_DIR/harness_nat/target"

sed -i "s|path = \"../../sprs\"|path = \"$WORK_DIR/upstream/sprs\"|" "$WORK_DIR/harness_up/Cargo.toml"
sed -i "s|path = \"../../sprs\"|path = \"$WORK_DIR/native/sprs\"|" "$WORK_DIR/harness_nat/Cargo.toml"

echo "=== Building upstream-shipped + Rattle FFI harness ==="
SPRS_RATTLE_LIB_DIR="$WORK_DIR/lib" cargo build --release --quiet --manifest-path "$WORK_DIR/harness_up/Cargo.toml"
echo "=== Building native-backport harness ==="
SPRS_RATTLE_LIB_DIR="$WORK_DIR/lib" cargo build --release --quiet --manifest-path "$WORK_DIR/harness_nat/Cargo.toml"

BIN_UP="$WORK_DIR/harness_up/target/release/sprs_rattle_harness"
BIN_NAT="$WORK_DIR/harness_nat/target/release/sprs_rattle_harness"

echo "=== Direct FFI Parity & Independent Exact Q Reference ==="
"$BIN_UP" parity "$WORK_DIR/up_dump.txt"
"$BIN_NAT" parity "$WORK_DIR/nat_dump.txt"
python3 "$RATTLE_OPT_DIR/harness/exact_ref.py" "$WORK_DIR/up_dump.txt" "$WORK_DIR/nat_dump.txt"

echo "=== Pinned CPU-0 Benchmarks ($ROUNDS rounds) ==="
echo "--- upstream-shipped (usize, u32, Array1) ---"
taskset -c 0 "$BIN_UP" bench rust-usize "$ROUNDS" | tee "$WORK_DIR/up_usize.log"
taskset -c 0 "$BIN_UP" bench rust-u32 "$ROUNDS" | tee "$WORK_DIR/up_u32.log"
taskset -c 0 "$BIN_UP" bench rust-arr1 "$ROUNDS" | tee "$WORK_DIR/up_arr1.log"

echo "--- native-backport (perf/csr-spmv-unroll: usize, u32, Array1) ---"
taskset -c 0 "$BIN_NAT" bench rust-usize "$ROUNDS" | tee "$WORK_DIR/nat_usize.log"
taskset -c 0 "$BIN_NAT" bench rust-u32 "$ROUNDS" | tee "$WORK_DIR/nat_u32.log"
taskset -c 0 "$BIN_NAT" bench rust-arr1 "$ROUNDS" | tee "$WORK_DIR/nat_arr1.log"

echo "--- rattle FFI (rattle-base, rattle-opt) ---"
taskset -c 0 "$BIN_UP" bench rattle-base "$ROUNDS" | tee "$WORK_DIR/rbase.log"
taskset -c 0 "$BIN_UP" bench rattle-opt "$ROUNDS" | tee "$WORK_DIR/ropt.log"

echo "=== Summary Speedup Table (vs upstream-shipped) ==="
python3 - "$WORK_DIR" <<'PY'
import pathlib, re, sys
wd = pathlib.Path(sys.argv[1])
def parse(fname):
    out = {}
    for line in (wd / fname).read_text().splitlines():
        m = re.match(r"BENCH\s+(\S+)\s+\S+\s+nrows=\s*(\d+)\s+nnz=\s*(\d+)\s+median_us=\s*([0-9.]+)\s+gflops=\s*([0-9.]+)", line)
        if m:
            out[m.group(1)] = (int(m.group(2)), int(m.group(3)), float(m.group(4)), float(m.group(5)))
    return out

up_us = parse("up_usize.log")
up_u32 = parse("up_u32.log")
up_a1 = parse("up_arr1.log")
nat_us = parse("nat_usize.log")
nat_u32 = parse("nat_u32.log")
nat_a1 = parse("nat_arr1.log")
rb = parse("rbase.log")
ro = parse("ropt.log")

print(f"{'Workload':16s} | {'Up(us)':>8s} | {'Nat(us)':>8s} | {'Spd(us)':>7s} | {'Up(u32)':>8s} | {'Nat(u32)':>8s} | {'Spd(u32)':>8s} | {'Up(Arr1)':>8s} | {'Nat(Arr1)':>9s} | {'Spd(A1)':>7s} | {'RBase':>7s} | {'ROpt':>7s}")
print("-" * 124)
for k in up_us:
    u_us = up_us[k][2]; n_us = nat_us[k][2]
    u_32 = up_u32[k][2]; n_32 = nat_u32[k][2]
    u_a1 = up_a1[k][2]; n_a1 = nat_a1[k][2]
    r_b = rb[k][2]; r_o = ro[k][2]
    print(f"{k:16s} | {u_us:8.2f} | {n_us:8.2f} | {u_us/n_us:6.2f}x | {u_32:8.2f} | {n_32:8.2f} | {u_32/n_32:7.2f}x | {u_a1:8.2f} | {n_a1:9.2f} | {u_a1/n_a1:6.2f}x | {r_b:7.2f} | {r_o:7.2f}")
PY
