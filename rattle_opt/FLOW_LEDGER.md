# sprs Flow Ledger (`rattle-opt`)

Working log for `sparsemat/sprs` CSR SpMV optimization (`mul_acc_mat_vec_csr` and `csr_mulacc_dense_colmaj`).

## 1. Repository, License & Policy Audit (Step 1)

- **Upstream:** `https://github.com/sparsemat/sprs` (`upstream/master` = `92f95fd1`)
- **Fork:** `https://github.com/offlineartisan/sprs` (`origin`)
- **Topic branch:** `perf/csr-spmv-unroll` (`0bdf6f8d`, off `upstream/master` `92f95fd1`)
- **Effective License:** Root workspace & `sprs/`: `MIT OR Apache-2.0`. **`sprs-ldl/` is LGPL — strictly untouched.** `rattle-opt` stays permissive and local.
- **AI Policy:** None stated in repo; PR body includes required AI disclosure.
- **Issue-first / Go-ahead rule:** None stated.
- **Base branch & template:** `master`; no PR template in `.github/`.
- **CI Gates:** `cargo fmt -- --check` (`max_width = 80`), `RUSTFLAGS="-D warnings"`, `cargo doc --all-features --workspace`, `cargo clippy --workspace --all-features` with CI lint flags, `cargo test` (default, `--no-default-features`, `--features approx`), `cargo miri test` (CI nightly; local host lacks `miri` rustup component so Miri is marked not run locally), MSRV `1.88.0`.
- **Open PRs:**
  - `#299` ("sparse by dense parallel products #298") — touches legacy `src/sparse/prod.rs` (pre-workspace), parallel dense products; no conflict with single-threaded CSR SpMV.
  - `#413` (`approx` bump), `#415` (`Issue 414`), `#416` (`permute_rows`/`permute_cols` identity fix) — unrelated files.
- **Host Environment:**
  - CPU: AMD Ryzen 9 7900X3D 12-Core Processor (x86-64, AVX2, FMA, AVX-512)
  - Rust: `rustc 1.100.1 (20ddd0171 2026-11-25)` / `cargo 1.100.1`
  - Bazel: `8.4.2`

## 2. Numerical Contract & Frozen Oracle

- **Regime:** Regime C for contiguous `Mul + AddAssign` rows with `len >= 8` (exact algebraic equivalence over `ℚ` proved in Rattle via `@rattle_dsp_proofs//dsp_core::dot_4way_eq_seq_q` + `Near`/`Estimate` forward rounding error bounds). Exact sequential order is preserved for rows with `len < 8`, non-contiguous strided views, and custom non-blanket `MulAcc` implementations.
- **Frozen Oracle Digests (SHA-256 over little-endian `f64` output vectors, `upstream/master` `92f95fd1`):**

| Case | `nrows` | `nnz` | `upstream/master` SHA-256 | `rattle-base` SHA-256 | `rattle-opt` SHA-256 | `perf/csr-spmv-unroll` SHA-256 |
|---|---|---|---|---|---|---|
| `edge_var_256` | 256 | 3,153 | `71f99dcb24af820503ec62e13ba35a5bc2e7ea7865092784f9b55f6a43b85ced` | identical (0 ULP) | `dbd9cf48590eed33a0ac3c9a0e590f935f2b7b613b23ad67dcef8bb9a618199a` | `ad2d0b9ef6a30ee50bbfa4cb79cb8f6473fc661e3640d60e12cb6bbca9222220` |
| `small_5pt_50` | 2,500 | 12,300 | `f85e984ce5ae19e281929f43f53c029b3bc0b22724b440b23e6c4d7d5664f6c7` | identical (0 ULP) | `e56990053151db58766c50b3dfbc0ca855d519950f3b3b929a19077ee6417bc2` | identical (0 ULP) |
| `med_band16` | 1,024 | 16,325 | `d0169b862066ac426c59f6461cb5002b9780a48e2f4652b7e172e84c57126755` | identical (0 ULP) | `f711df340ca48630027e47faaef08fd91cc74bdbe34fd4a8a35eb37c740af535` | `00d4c7fd4ce846b8ece3b4522c84a889bdd143558f031445af4c262bdf73940d` |
| `med_dense32` | 1,024 | 32,486 | `0e6d63b7cc9c954e5963fb46b38277c0681ebc7424d21565f4898095dae2260b` | identical (0 ULP) | `1a132c81c0890055ddf028c95008090f804f5da1db21021e1c2e6ea0f97c2e20` | `7d7beb1a483367fa5626ae8eb4d5f1bddd587278a6bbafd0526cb39f5aad2776` |

## 3. Rattle Proof Reuse & Verdicts (Steps 2–3)

- **Jev proof match:** Attempted `jev_proof_match.py match sprs/src/sparse/prod.rs`; Jev parser errored locally (`failed to locate body for pub fn load_f64x4`), so `$RATTLE_DSP/proofs/dsp_core/` was inspected directly.
- **Reused `@rattle_dsp_proofs//dsp_core` primitives & lemmas (0 duplicates via `dup_scan.py --min 2 --extra rattle_opt`):**
  - `dsp_core::specs::Csr::{valid_csr, u32_at}`
  - `dsp_core::specs::Dot::{dot_seq_q, dot_lane4_q, fir_mac64, fir_mac_fma64, dot4_fma64}`
  - `dsp_core::specs::Lemmas::DotAlgebra::{dot_4way_eq_seq_q}`
  - `dsp_core::specs::Lemmas::{Near, Estimate, ErrorFloats, ErrorLinear, Canon, SimdLanes64}`
  - `dsp_core::{add64, fir_mac64, fir_mac_fma64, fir_mac_fma_f64x4, load_f64x4}`
- **Proved crates (`#![targets("x86_64-linux")]`, `#![total]`, `proved = True`, 0 axioms):**
  - `@rattle_dsp_proofs//dsp_core:dsp_core_test`: PASSED
  - `//base:sprs_base` (`//base:sprs_base_test`): PASSED — exact sequential IEEE-754 `csr_row_acc_base` postcondition and `valid_csr` bounds-check discharge on `mul_acc_mat_vec_csr_f64_base`.
  - `//opt:sprs_opt` (`//opt:sprs_opt_test`): PASSED — exact 4-way striped `f64x4` FMA + pairwise reduction + scalar FMA tail postcondition (`csr_row_acc_opt`) on `mul_acc_mat_vec_csr_f64_opt`, plus mechanized theorems in `opt/proofs/CsrTheorems.antt`:
    * `csr_row_4way_tail_eq_seq_q` & `csr_row_spmv_4way_eq_seq_q` (exact `ℚ` equivalence via `dsp_core::dot_4way_eq_seq_q`)
    * `fir_mac64_near` (2-rounding binary64 forward error bound via `Near`/`Estimate`)
    * `dot4_fma64_near` (4-rounding binary64 `dot4_fma64` forward error bound `≤ 10 * ulp binary64 * (s * t)` via `Near`/`Estimate`)
  - `//:sprs_bridge` & `//:libsprs_rattle.so`: BUILT cleanly; `objdump -d` confirms **0 `ud2` traps** in `mul_acc_mat_vec_csr_f64_base` and `mul_acc_mat_vec_csr_f64_opt`, with packed `vfmadd231pd` in the 4-way loop and `vfmadd231sd` in the tail.

## 4. Optimization Triage (Bucket A vs Bucket B)

- **Bucket A (Native Rust backport on `perf/csr-spmv-unroll`):**
  1. Contiguous slice extraction (`as_contiguous_slice` / `as_contiguous_slice_mut`, `#[doc(hidden)]`) on sealed `DenseVector` / `DenseVectorMut`, avoiding strided `ndarray` indexing when dense vectors are contiguous.
  2. Elide inner-loop bounds checks and per-row sub-slice checks in `mul_acc_mat_vec_csr_slices` using `CsMat`'s documented structural safety invariant (`CsMatBase::new_unchecked`) + upfront O(1) `assert_eq!` on `indptr` and `indices`/`data` lengths, enabling LLVM to keep the row accumulator in registers.
  3. 4-way striped accumulators (`s0, s1, s2, s3`) with pairwise reduction for rows with `len >= 8` in `MulAcc`'s blanket `Mul + AddAssign` impl (breaking the 3–4 cycle FP add dependency chain and enabling 4-way gather MLP), while keeping exact sequential `self.mul_acc` order for custom `MulAcc` impls and short rows (`len < 8`).
  4. Share `mul_acc_mat_vec_csr_slices` in `csr_mulacc_dense_colmaj` (speeding up `&CsMat * &Array1`, `CsMat::dot(&Array1)`, and narrow `&CsMat * &Array2` for `cols < 8`).
- **Bucket B (Rattle-only):**
  1. Proof-discharged bounds-check elision (`valid_csr` theorem).
  2. Verified x86-64 machine-code lowering (`rattle_join`) and explicit AVX2 `f64x4` FMA (`vfmadd231pd`) without runtime target-feature dispatch.

## 5. Planted-Bug Checks

- **Rattle (`rattle_opt/`):**
  1. `sprs_base`: replaced `x[col]` with `vals[p]` in `fir_mac64(acc, vals[p], x[col])` -> **REFUSED** by Rattle prover (`bazel test //base:sprs_base_test`). Restored -> PASS.
  2. `sprs_opt`: replaced `lanes[3]` with `lanes[2]` in `add64(lanes[2], lanes[3])` -> **REFUSED** by Rattle prover (`bazel test //opt:sprs_opt_test`). Restored -> PASS.
- **Native Rust (`perf/csr-spmv-unroll`):**
  1. Dropped `- offset` in `prod.rs` -> **CAUGHT** (`cargo test -p sprs --lib sparse::prod` failed `mul_csr_vec_sliced_outer_and_empty`). Restored -> PASS.
  2. Corrupted `s2.add_assign(s3)` to `s2.add_assign(s2)` in `mul_acc.rs` -> **CAUGHT** (`mul_csr_vec_row_lengths_and_accumulate`). Restored -> PASS.
  3. Disabled scalar tail `while p < len` in `mul_acc.rs` -> **CAUGHT** (`mul_csr_vec_row_lengths_and_accumulate`). Restored -> PASS.
  4. Corrupted custom `MulAcc` sequential order in `mul_acc.rs` -> **CAUGHT** (`mul_csr_vec_custom_mul_acc_preserves_order`). Restored -> PASS.
  5. Disabled strided fallback loop in `prod.rs` -> **CAUGHT** (`mul_csr_vec_row_lengths_and_accumulate`). Restored -> PASS.

## 6. Two-Reference Accuracy & Compatibility Results

Comparing every row against both `upstream/master` (`92f95fd1`, compatibility) and exact Python `fractions.Fraction` over `ℚ` (accuracy):

| Case | Arm | Differing rows vs upstream | Max `\|diff\|` vs upstream | Max `\|err\|` vs exact `ℚ` | Rows closer to `ℚ` | Rows farther from `ℚ` |
|---|---|---|---|---|---|---|
| `edge_var_256` (256 rows) | `upstream` | 0 / 256 | `0.000e+00` | `1.106e-15` (row 255) | — | — |
| `edge_var_256` (256 rows) | `rattle-base` | 0 / 256 | `0.000e+00` | `1.106e-15` (row 255) | 0 | 0 |
| `edge_var_256` (256 rows) | `rattle-opt` | 142 / 256 | `1.110e-15` (row 217) | `1.204e-15` (row 79) | 93 | 49 |
| `edge_var_256` (256 rows) | `native-opt` | 94 / 256 | `8.882e-16` (row 91) | `1.123e-15` (row 143) | 60 | 34 |
| `small_5pt_50` (2,500 rows) | `upstream` | 0 / 2,500 | `0.000e+00` | `5.657e-16` (row 453) | — | — |
| `small_5pt_50` (2,500 rows) | `rattle-base` | 0 / 2,500 | `0.000e+00` | `5.657e-16` (row 453) | 0 | 0 |
| `small_5pt_50` (2,500 rows) | `rattle-opt` | 1,144 / 2,500 | `8.882e-16` (row 2174) | `5.840e-16` (row 2174) | 651 | 493 |
| `small_5pt_50` (2,500 rows) | `native-opt` | 0 / 2,500 | `0.000e+00` | `5.657e-16` (row 453) | 0 | 0 |
| `med_band16` (1,024 rows) | `upstream` | 0 / 1,024 | `0.000e+00` | `1.861e-15` (row 642) | — | — |
| `med_band16` (1,024 rows) | `rattle-base` | 0 / 1,024 | `0.000e+00` | `1.861e-15` (row 642) | 0 | 0 |
| `med_band16` (1,024 rows) | `rattle-opt` | 727 / 1,024 | `1.776e-15` (row 642) | `9.562e-16` (row 238) | 447 | 280 |
| `med_band16` (1,024 rows) | `native-opt` | 704 / 1,024 | `1.776e-15` (row 642) | `7.358e-16` (row 816) | 409 | 295 |
| `med_dense32` (1,024 rows) | `upstream` | 0 / 1,024 | `0.000e+00` | `2.221e-15` (row 136) | — | — |
| `med_dense32` (1,024 rows) | `rattle-base` | 0 / 1,024 | `0.000e+00` | `2.221e-15` (row 136) | 0 | 0 |
| `med_dense32` (1,024 rows) | `rattle-opt` | 780 / 1,024 | `2.665e-15` (row 136) | `1.567e-15` (row 845) | 496 | 284 |
| `med_dense32` (1,024 rows) | `native-opt` | 733 / 1,024 | `1.776e-15` (row 136) | `1.567e-15` (row 845) | 433 | 300 |

## 7. Pinned CPU-0 Multi-Arm Benchmarks & Complete Cost

- **Setup:** Linux x86-64, AMD Ryzen 9 7900X3D, `rustc 1.100.1 (20ddd0171 2026-11-25)`, default `cargo build --release` (x86-64 SSE2, default features `alga,multi_thread`), pinned to CPU 0 (`taskset -c 0`), 20 rounds after 20 warm-up iterations (`rattle_opt/scripts/bench.sh 20`).
- **Commits:** `upstream/master` (`92f95fd1`) vs `perf/csr-spmv-unroll` (`0bdf6f8d`) vs `rattle-base` / `rattle-opt` (`libsprs_rattle.so`, `u32` indices).

| Workload (`nrows`, `nnz`) | Upstream `usize` (µs) | Native `usize` (µs) | Speedup (`usize`) | Upstream `u32` (µs) | Native `u32` (µs) | Speedup (`u32`) | Upstream `&A*&x` (µs) | Native `&A*&x` (µs) | Speedup (`&A*&x`) | `rattle-base` (µs) | `rattle-opt` (µs) | Native `u32` vs `rattle-opt` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `small_5pt_10k` (10,000 / 49,600) | 33.59 | 25.67 | **1.31×** | 31.52 | 23.36 | **1.35×** | 39.04 | 24.83 | **1.57×** | 17.29 | 23.19 | 99.3% |
| `med_band16_8k` (8,192 / 131,007) | 161.73 | 48.02 | **3.37×** | 162.12 | 40.26 | **4.03×** | 174.86 | 43.12 | **4.06×** | 43.50 | 44.91 | 111.5% |
| `med_dense32_4k` (4,096 / 130,828) | 192.74 | 38.02 | **5.07×** | 194.89 | 36.27 | **5.37×** | 200.27 | 38.39 | **5.22×** | 45.50 | 40.56 | 111.8% |
| `large_fem64_16k` (16,384 / 1,047,418) | 1961.74 | 332.12 | **5.91×** | 1950.53 | 309.93 | **6.29×** | 1994.66 | 469.08 | **4.25×** | 443.63 | 308.13 | 99.4% |
| `large_var_16k` (16,384 / 371,385) | 625.03 | 129.87 | **4.81×** | 646.14 | 119.23 | **5.42×** | 664.27 | 128.75 | **5.16×** | 149.24 | 122.26 | 102.5% |

- **Complete Cost (`upstream/master` vs `perf/csr-spmv-unroll`):**
  - **Linked code size (`size` on minimal linked `size_probe` calling `mul_acc_mat_vec_csr`, `--release`, `--no-default-features`):**
    * Before: `text = 315,492 B`, `data = 12,464 B`, `bss = 1,682 B`, `dec = 329,638 B`
    * After: `text = 315,861 B` (`+369 B`), `data = 12,456 B` (`-8 B`), `bss = 1,338 B` (`-344 B`), `dec = 329,655 B` (`+17 B`)
  - **Runtime helpers (`nm -u` diff):** 0 new undefined symbols.
  - **Stack usage:** 4 scalar register accumulators (`s0..s3`, 32 B for `f64`), 0 stack arrays/allocations.
  - **Maintenance / LoC:** `+490 / -6` across 3 files (`sprs/src/dense_vector.rs`, `sprs/src/mul_acc.rs`, `sprs/src/sparse/prod.rs`), including ~240 lines of new unit tests and 0 new crate dependencies or Cargo features.
