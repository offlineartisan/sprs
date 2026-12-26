#!/usr/bin/env bash
# End-to-end verification gate for sparsemat/sprs (rattle-opt + perf/csr-spmv-unroll).
set -euo pipefail

RATTLE_DSP="${RATTLE_DSP:-${RATTLE_DSP:-$HOME/rattle}}"
RATTLE_OPT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
REPO_DIR="$(cd "$RATTLE_OPT_DIR/.." && pwd)"
BUILD_ROOT="$RATTLE_OPT_DIR/build"
DISK_CACHE="${RATTLE_BAZEL_DISK_CACHE:-$HOME/.cache/rattle-bazel-disk-cache}"
CHECK_WORK="${SPRS_CHECK_WORK:-$HOME/scratch/sprs-check-work}"

cleanup() {
    rm -rf "$CHECK_WORK"
}
trap cleanup EXIT

mkdir -p "$BUILD_ROOT" "$DISK_CACHE"

echo "=== [1/6] Portable Rattle proofs + 0-axiom audit + dup_scan + libsprs_rattle.so ==="
(
    cd "$RATTLE_OPT_DIR"
    bazel test --override_module=rattle="${RATTLE_DSP:-$HOME/rattle}/rattle" --override_module=rattle_dsp_proofs="${RATTLE_DSP:-$HOME/rattle}/proofs" --disk_cache="$DISK_CACHE" \
        @rattle_dsp_proofs//dsp_core:dsp_core_test \
        //base:sprs_base_test \
        //opt:sprs_opt_test \
        --nocache_test_results
    bazel build --override_module=rattle="${RATTLE_DSP:-$HOME/rattle}/rattle" --override_module=rattle_dsp_proofs="${RATTLE_DSP:-$HOME/rattle}/proofs" --disk_cache="$DISK_CACHE" //:sprs_bridge //:libsprs_rattle.so
)
cp -f "$RATTLE_OPT_DIR/bazel-bin/libsprs_rattle.so" "$BUILD_ROOT/libsprs_rattle.so"

if grep -rnE 'proved\s*=\s*False|axioms\s*=|\bunproved\b|\badmit\b|\bsorry\b' \
    "$RATTLE_OPT_DIR/BUILD.bazel" "$RATTLE_OPT_DIR/base" "$RATTLE_OPT_DIR/opt" \
    "$RATTLE_OPT_DIR/src" "$RATTLE_OPT_DIR/proofs" "$RATTLE_DSP/proofs/dsp_core"; then
    echo "FAIL: forbidden axiom/unproved token found!"
    exit 1
fi
echo "Zero-axiom audit: PASS"

DUP_OUT="$(cd "$REPO_DIR" && python3 "$RATTLE_DSP/docs/dsp/tools/dup_scan.py" --min 2 --extra rattle_opt)"
echo "$DUP_OUT"
if echo "$DUP_OUT" | grep -q "rattle_opt"; then
    echo "FAIL: duplicate definition found in rattle_opt!"
    exit 1
fi
echo "dup_scan audit: PASS (0 duplicates)"

echo "=== [2/6] Disassembly audit (0 ud2 in proved kernels) ==="
UD2_KERNELS="$(objdump -d "$BUILD_ROOT/libsprs_rattle.so" \
    | awk '/<sprs_(base|opt)::mul_acc_mat_vec_csr_f64_(base|opt)>:/,/^$/' \
    | grep -c 'ud2' || true)"
if [ "$UD2_KERNELS" -ne 0 ]; then
    echo "FAIL: found $UD2_KERNELS ud2 traps in proved kernels!"
    exit 1
fi
echo "Kernel ud2 audit: PASS (0 ud2 traps)"

echo "=== [3/6] Topic branch isolation & copyleft boundary audit ==="
CHANGED_FILES="$(git -C "$REPO_DIR" diff --name-only upstream/master...perf/csr-spmv-unroll)"
echo "Files on perf/csr-spmv-unroll:"
echo "$CHANGED_FILES"
if echo "$CHANGED_FILES" | grep -qE '^(rattle_opt/|sprs-ldl/)|\.rt$|\.antt$|BUILD\.bazel|MODULE\.bazel'; then
    echo "FAIL: forbidden rattle or LGPL sprs-ldl file on perf/csr-spmv-unroll!"
    exit 1
fi
echo "Branch isolation & copyleft boundary audit: PASS"

echo "=== [4/6] Native Rust fmt, clippy, doc, and multi-feature tests on perf/csr-spmv-unroll ==="
rm -rf "$CHECK_WORK"
mkdir -p "$CHECK_WORK/nat_repo"
git -C "$REPO_DIR" archive perf/csr-spmv-unroll | tar -x -C "$CHECK_WORK/nat_repo"
(
    cd "$CHECK_WORK/nat_repo"
    cargo fmt -- --check
    RUSTFLAGS="-D warnings" cargo clippy -p sprs --all-features -- \
        -W clippy::doc_markdown -W clippy::needless_borrow -W clippy::checked_conversions \
        -W clippy::unseparated_literal_suffix -W clippy::unreadable_literal -W clippy::if_not_else \
        -W clippy::needless_continue -W clippy::match_same_arms \
        -W clippy::match_wildcard_for_single_variants -W clippy::explicit_into_iter_loop
    RUSTFLAGS="-D warnings" cargo doc -p sprs --all-features --no-deps
    cargo test -p sprs --release
    cargo test -p sprs --no-default-features
    cargo test -p sprs --features approx
    cargo test -p sprs-tests --release
)
echo "Native Rust gates: PASS"

echo "=== [5/6] Linked binary code size & nm helper cost (upstream/master vs perf/csr-spmv-unroll) ==="
mkdir -p "$CHECK_WORK/up_repo" "$CHECK_WORK/size_up/src" "$CHECK_WORK/size_nat/src"
git -C "$REPO_DIR" archive upstream/master | tar -x -C "$CHECK_WORK/up_repo"
cat > "$CHECK_WORK/size_main.rs" <<'RS'
use sprs::prod::mul_acc_mat_vec_csr;
use sprs::CsMatView;
use std::hint::black_box;
fn main() {
    let indptr: &[usize] = &[0, 9];
    let indices: &[usize] = &[0, 1, 2, 3, 4, 5, 6, 7, 8];
    let data: &[f64] = &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0];
    let mat = CsMatView::new((1, 9), indptr, indices, data);
    let x: &[f64] = &[0.5; 9];
    let mut y = vec![0.0_f64; 1];
    mul_acc_mat_vec_csr(black_box(mat), black_box(x), black_box(&mut y));
    black_box(y[0]);
}
RS
for tag in up nat; do
    cat > "$CHECK_WORK/size_${tag}/Cargo.toml" <<EOF
[package]
name = "size_probe"
version = "0.1.0"
edition = "2021"
[dependencies]
sprs = { path = "$CHECK_WORK/${tag}_repo/sprs", default-features = false }
[workspace]
EOF
    cp "$CHECK_WORK/size_main.rs" "$CHECK_WORK/size_${tag}/src/main.rs"
    cargo build --release --quiet --manifest-path "$CHECK_WORK/size_${tag}/Cargo.toml"
done
echo "size (upstream/master vs perf/csr-spmv-unroll):"
size "$CHECK_WORK/size_up/target/release/size_probe" "$CHECK_WORK/size_nat/target/release/size_probe"
nm -u "$CHECK_WORK/size_up/target/release/size_probe" | sort > "$CHECK_WORK/nm_up.txt"
nm -u "$CHECK_WORK/size_nat/target/release/size_probe" | sort > "$CHECK_WORK/nm_nat.txt"
echo "New undefined runtime symbols (if any):"
comm -13 "$CHECK_WORK/nm_up.txt" "$CHECK_WORK/nm_nat.txt" || true

echo "=== [6/6] Direct FFI parity + exact Q reference + pinned CPU-0 benchmark (20 rounds) ==="
"$RATTLE_OPT_DIR/scripts/bench.sh" 20

echo "=== ALL SPRS RATTLECAGE CHECKS PASSED ==="
