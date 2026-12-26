> **AI disclosure:** AI agents wrote this patch, its tests and this description, working under my direction.

This patch speeds up CSR matrix-vector products on contiguous `f64` vectors by 1.31x to 6.29x on Linux x86-64. It covers `mul_acc_mat_vec_csr`, `&CsMat * &Array1`, and narrow `&CsMat * &Array2` calls with fewer than 8 columns.

## What users get

Benchmarks ran on Linux x86-64 (AMD Ryzen 9 7900X3D) with `rustc 1.100.1` and default `cargo build --release` (`alga,multi_thread`). Each arm ran 20 rounds pinned to CPU 0 (`taskset -c 0`) after 20 warm-up iterations.

`mul_acc_mat_vec_csr` median times (µs) on `usize` and `u32` indices:

| Workload | `usize` base | `usize` opt | Speedup | `u32` base | `u32` opt | Speedup |
|---|---:|---:|---:|---:|---:|---:|
| `small_5pt_10k` | 33.59 | 25.67 | 1.31x | 31.52 | 23.36 | 1.35x |
| `med_band16_8k` | 161.73 | 48.02 | 3.37x | 162.12 | 40.26 | 4.03x |
| `med_dense32_4k` | 192.74 | 38.02 | 5.07x | 194.89 | 36.27 | 5.37x |
| `large_fem64_16k` | 1961.74 | 332.12 | 5.91x | 1950.53 | 309.93 | 6.29x |
| `large_var_16k` | 625.03 | 129.87 | 4.81x | 646.14 | 119.23 | 5.42x |

`&CsMat * &Array1` median times (µs) via `csr_mulacc_dense_colmaj`:

| Workload | `nrows` | `nnz` | Base (µs) | Opt (µs) | Speedup |
|---|---:|---:|---:|---:|---:|
| `small_5pt_10k` | 10,000 | 49,600 | 39.04 | 24.83 | 1.57x |
| `med_band16_8k` | 8,192 | 131,007 | 174.86 | 43.12 | 4.06x |
| `med_dense32_4k` | 4,096 | 130,828 | 200.27 | 38.39 | 5.22x |
| `large_fem64_16k` | 16,384 | 1,047,418 | 1994.66 | 469.08 | 4.25x |
| `large_var_16k` | 16,384 | 371,385 | 664.27 | 128.75 | 5.16x |

Callers using CSC matrices, sparse-by-sparse products, or strided `ndarray` views see no change. Wide dense products (`cols >= 8`) dispatch to `csr_mulacc_dense_rowmaj` and also see no change.

Cost on a minimal linked binary calling `mul_acc_mat_vec_csr` (`--release --no-default-features`):
- Linked code size (`size`): `.text` grew by 369 bytes (`315,492` to `315,861` B). Total size grew by 17 bytes (`329,638` to `329,655` B).
- Runtime helpers (`nm -u`): 0 new undefined symbols.
- Stack: 4 scalar register accumulators (`s0..s3`, 32 B for `f64`) and zero stack arrays.
- Diff: +490 / -6 lines across 3 files, including about 240 lines of unit tests. No new dependencies or Cargo features were added.

## What changed

- `sprs/src/dense_vector.rs`: Added `#[doc(hidden)]` `as_contiguous_slice` on sealed `DenseVector` and `as_contiguous_slice_mut` on sealed `DenseVectorMut`. Slices, `Vec`, and contiguous `ndarray::ArrayBase<_, Ix1>` return `Some`.
- `sprs/src/mul_acc.rs`: Added `#[doc(hidden)]` `unsafe fn mul_acc_csr_row_unchecked` on `MulAcc`. Its default method keeps exact sequential `self.mul_acc` order for custom `MulAcc` implementations. The blanket `Mul + AddAssign` impl uses 4-way striped accumulators (`s0..s3`) for rows with at least 8 nonzeros. Shorter rows (`len < 8`) and tail elements keep sequential order.
- `sprs/src/sparse/prod.rs`: Added `mul_acc_mat_vec_csr_slices`, resolving the `// TODO: unsafe access to value? needs bench` comment. It checks `indptr` and `indices`/`data` lengths upfront and relies on `CsMat`'s documented structural invariant (`CsMatBase::new_unchecked`). It subtracts `indptr[0]` so sliced outer views work. Both `mul_acc_mat_vec_csr` and `csr_mulacc_dense_colmaj` call this fast path for contiguous vectors and fall back to the existing loop for strided views. Added unit tests covering row lengths `0..=33`, `usize`/`u32` indices, `f64`/`f32`, non-zero initial accumulators, sliced outer views, strided views, custom `MulAcc` ordering, and `csr_mulacc_dense_colmaj`.

## Testing

Rows with fewer than 8 nonzeros keep exact sequential floating-point summation order (0 differences on `small_5pt_50`, 2,500 rows). For rows with 8 or more nonzeros, 4-way accumulation reassociates floating-point sums. Output stays within `1.776e-15` of sequential summation and lowers worst error against an exact rational (`fractions.Fraction`) reference:

- `edge_var_256` (256 rows): 94/256 rows differ by at most `8.882e-16` (row 91). 60 rows moved closer to exact rational and 34 moved farther. Max rational error is `1.123e-15` (was `1.106e-15`).
- `med_band16` (1,024 rows): 704/1,024 rows differ by at most `1.776e-15` (row 642). 409 moved closer to exact rational and 295 moved farther. Max rational error dropped from `1.861e-15` to `7.358e-16`.
- `med_dense32` (1,024 rows): 733/1,024 rows differ by at most `1.776e-15` (row 136). 433 moved closer to exact rational and 300 moved farther. Max rational error dropped from `2.221e-15` to `1.567e-15`.

Checks run on Linux x86-64 (`rustc 1.100.1`):
- `cargo fmt -- --check`: run, pass.
- `RUSTFLAGS="-D warnings" cargo clippy -p sprs --all-features` with CI lint flags: run, pass.
- `RUSTFLAGS="-D warnings" cargo doc -p sprs --all-features --no-deps`: run, pass.
- `cargo test -p sprs --release`: run, 252 lib + 8 integration + 23 doc passed.
- `cargo test -p sprs --no-default-features`: run, pass.
- `cargo test -p sprs --features approx`: run, 257 lib + 8 integration + 23 doc passed.
- `cargo test -p sprs-tests --release`: run, 7 passed.
- Miri, macOS, Windows, and ARM64 targets: not tested locally (covered by CI matrix).

## Proof

> **Proof scope:** the proofs cover our separate Rattle kernels, not this patch.

Our local `rattle-opt` branch (not published upstream) holds two `#![total]` Rattle kernels (`mul_acc_mat_vec_csr_f64_base` and `mul_acc_mat_vec_csr_f64_opt`) proved with 0 axioms:
- `valid_csr` discharges all `row_map`, `entries`, `vals`, `x`, and `y` index bounds without runtime checks.
- `csr_row_4way_tail_eq_seq_q` proves exact rational equivalence between 4-way striped accumulation with scalar tail and sequential dot products via `@rattle_dsp_proofs//dsp_core::dot_4way_eq_seq_q`.
- `fir_mac64_near` and `dot4_fma64_near` establish binary64 forward rounding error bounds via `dsp_core::Near` and `Estimate`.
- Checked locally with `bazel test @rattle_dsp_proofs//dsp_core:dsp_core_test //base:sprs_base_test //opt:sprs_opt_test --nocache_test_results`.
