# sprs Flow Ledger (`rattle-opt`)

Working log for `sparsemat/sprs` CSR SpMV optimization (`mul_acc_mat_vec_csr` and `csr_mulacc_dense_colmaj`).

## 1. Repository, License & Policy Audit (Step 1)

- **Upstream:** `https://github.com/sparsemat/sprs` (`upstream/master` = `92f95fd1`)
- **Fork:** `https://github.com/offlineartisan/sprs` (`origin`)
- **Effective License:** Root workspace & `sprs/`: `MIT OR Apache-2.0`. **`sprs-ldl/` is LGPL — strictly untouched.** `rattle-opt` stays permissive and local.
- **AI Policy:** None stated in repo; PR body includes required AI disclosure.
- **Issue-first / Go-ahead rule:** None stated.
- **Base branch & template:** `master`; no PR template in `.github/`.
- **CI Gates:** `cargo fmt -- --check` (`max_width = 80`), `RUSTFLAGS="-D warnings"`, `cargo doc --all-features --workspace`, `cargo clippy --workspace --all-features` with CI lint flags, `cargo test` (default, `--no-default-features`, `--features approx`), `cargo miri test -p sprs --no-default-features --features alga,approx,serde`, MSRV `1.88.0`.
- **Open PRs:**
  - `#299` ("sparse by dense parallel products #298") — touches legacy `src/sparse/prod.rs` (pre-workspace), parallel dense products; no conflict with single-threaded CSR SpMV.
  - `#413` (`approx` bump), `#415` (`Issue 414`), `#416` (`permute_rows`/`permute_cols` identity fix) — unrelated files.
- **Host Environment:**
  - CPU: AMD Ryzen 9 7900X3D 12-Core Processor (x86-64, AVX2, FMA, AVX-512)
  - Rust: `rustc 1.100.1 (20ddd0171 2026-11-25)` / `cargo 1.100.1`
  - Bazel: `8.4.2`

## 2. Numerical Contract & Frozen Oracle

- **Regime:** Regime C for `f64`/`f32` contiguous 4-way unrolled accumulation (exact algebraic equivalence over `ℚ` via `dsp_core::dot_4way_eq_seq_q` + `Near`/`Estimate` forward rounding error bound); exact sequential order preserved for generic/non-float types.
- **Oracle Digests:** _(Populated in Step 2/3 by FFI parity & oracle harness against unmodified `upstream/master` `92f95fd1` and exact Python `fractions.Fraction` reference.)_

## 3. Rattle Proof Reuse & Verdicts (Steps 2–3)

- **Jev proof match:** Attempted `jev_proof_match.py match sprs/src/sparse/prod.rs`; Jev tool failed locally on `dsp_core/src/lib.rt` parser (`failed to locate body for pub fn load_f64x4`), so `$RATTLE_DSP/proofs/dsp_core/` was inspected directly per skill instructions.
- **Reused `@rattle_dsp_proofs//dsp_core` primitives & lemmas (0 duplicates):**
  - `dsp_core::specs::Csr::{valid_csr, u32_at}`
  - `dsp_core::specs::Dot::{dot_seq_q, dot_lane4_q, fir_mac64, fir_mac_fma64, dot4_fma64}`
  - `dsp_core::specs::Lemmas::DotAlgebra::{dot_4way_assoc_q, dot_4way_eq_seq_q}`
  - `dsp_core::specs::Lemmas::{Near, Estimate, ErrorExamples}`
  - `dsp_core::{fir_mac64, fir_mac_fma64, dot4_fma64, load_f64x4}`
- **Proved crates:** _(Populated after `bazel test` + 0-axiom + `dup_scan.py` + planted-bug check.)_

## 4. Optimization Triage (Bucket A vs Bucket B)

- **Bucket A (Native Rust backport on `perf/csr-spmv-unroll`):**
  1. Contiguous slice extraction for sealed `DenseVector` / `DenseVectorMut` (`as_contiguous_slice` / `as_contiguous_slice_mut`), avoiding per-element `ndarray` strided indexing when contiguous.
  2. Hoist row accumulator `res[row]` into a local register (`let mut acc = ...`), avoiding repeated memory store/reload caused by panic-unwind aliasing in inner loop.
  3. Bounds-check elision on `in_vec[col_ind]` and row slices via upfront structural check / `CsMat` validated invariant (verified under Miri).
  4. 4-way striped unrolled accumulation (`s0, s1, s2, s3`) with scalar tail for contiguous `f64`/`f32` slices, breaking the 3–4 cycle FP add latency chain and unlocking 4-way gather MLP (memory-level parallelism).
  5. Share the same fast CSR SpMV path in `csr_mulacc_dense_colmaj` (used by `&CsMat * &Array1` and narrow `&CsMat * &Array2`).
- **Bucket B (Rattle-only):**
  1. Proof-discharged bounds-check elision (`valid_csr` theorem discharging every `indices[p] < ncols` and `row_map[r] <= row_map[r+1] <= nnz` proof obligation with 0 runtime checks).
  2. Verified x86-64 machine-code functional refinement (`rattle_join`) and explicit FMA (`dot4_fma64` / `fir_mac_fma64`) under `@rattle_dsp_proofs//dsp_core` proofs.

## 5. Planted-Bug Checks

- **Rattle (`rattle_opt/`):** _(Recorded in Step 2.)_
- **Native Rust (`perf/csr-spmv-unroll`):** _(Recorded in Step 4.)_

## 6. Parity, Accuracy, Benchmarks & Cost

- _(Populated in Steps 3–5 from pinned `taskset -c 0` runs, 20+ rounds, exact `ℚ` reference comparison, and `size`/`nm` linked cost measurement.)_
