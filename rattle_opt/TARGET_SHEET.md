# sprs Target Sheet (Rattlecage)

Complete execution-environment, numerical-contract, and upstream-policy dossier for `sparsemat/sprs`.
Every target claim, exactness claim, and benchmark in `rattle_opt/` traces to a configuration recorded here.

## 1. Repository & Upstream Policy

| Field | Value | Source |
|---|---|---|
| **Upstream repository** | `https://github.com/sparsemat/sprs` | `sprs/Cargo.toml` |
| **Scratchpad fork** | `https://github.com/offlineartisan/sprs` (`origin`) | Local clone |
| **License & Copyleft Boundary** | Root workspace & `sprs/` crate: **`MIT OR Apache-2.0`** (permissive). **`sprs-ldl/` is `LGPL`** (`LICENSE-LGPL`) — **DO NOT TOUCH `sprs-ldl/`**. Every file touched by this work lives strictly inside `sprs/` (`MIT OR Apache-2.0`). `rattle-opt` branch is permissive-only (`MIT OR Apache-2.0` target). | `Cargo.toml`, `sprs/Cargo.toml`, `LICENSE-MIT`, `LICENSE-APACHE` |
| **PR base branch** | **`master`** | `.github/workflows/ci.yml`, `git branch -r` |
| **Branch convention** | Clean topic branch (`perf/csr-spmv-unroll`) off `upstream/master`; all Rattle/Bazel/ledger/harness files isolated on local `rattle-opt` | Workflow policy |
| **Rust Edition & MSRV** | Edition `2021`, `sprs` MSRV **`1.88.0`** (workspace root `1.64`) | `sprs/Cargo.toml`, `.github/workflows/ci.yml` |
| **Formatting gate** | `cargo fmt -- --check` (`rustfmt.toml`: `max_width = 80`) | `Guidelines.rst`, `.github/workflows/ci.yml`, `rustfmt.toml` |
| **Compiler warning & Clippy gate** | `RUSTFLAGS="-D warnings"`, `cargo doc --all-features --workspace`, `cargo clippy --workspace --all-features -- -W clippy::doc_markdown -W clippy::needless_borrow -W clippy::checked_conversions -W clippy::unseparated_literal_suffix -W clippy::unreadable_literal -W clippy::if_not_else -W clippy::needless_continue -W clippy::match_same_arms -W clippy::match_wildcard_for_single_variants -W clippy::explicit_into_iter_loop -W clippy::needless_borrow` | `.github/workflows/ci.yml` |
| **Sanitizer / UB gate** | `cargo miri test -p sprs --no-default-features --features alga,approx,serde` | `.github/workflows/ci.yml` |
| **Unsafe policy** | Minimal, documented `unsafe` allowed when backed by `CsMat`'s documented structural safety invariant (`CsMatBase::new_unchecked` explicitly permits unchecked slice access on validated CSR structure; `sprs/src/sparse/prod.rs:123` has `// TODO: unsafe access to value? needs bench`). Must pass Miri with zero UB. Prefer zero-`unsafe` or validated-once `unsafe` with clear `// SAFETY:` comments. | `sprs/src/sparse/csmat.rs:259-264`, `sprs/src/sparse/prod.rs:123` |
| **Error policy** | Contract violations (dimension mismatch, storage mismatch) panic via `assert!`. | `Guidelines.rst` |
| **AI policy** | None stated in repo; disclose AI authorship explicitly in PR body per rattlecage-pr policy. | Repo audit |
| **Issue-first requirement** | None stated. | Repo audit |
| **Changelog** | `changelog.rst` (updated at release time; PRs normally do not edit unless requested). | `changelog.rst` |
| **Work in flight (open PRs)** | `#299` ("sparse by dense parallel products #298", legacy pre-workspace path `src/sparse/prod.rs`, stale/unrelated to single-threaded CSR SpMV); `#413` (`approx` dep bump); `#415` (`Issue 414`); `#416` (`permute_rows`/`permute_cols` identity fix). No open PR touches `mul_acc_mat_vec_csr` or `csr_mulacc_dense_colmaj` in `sprs/src/sparse/prod.rs`. | `gh pr list --repo sparsemat/sprs --state open` |

## 2. Intended Execution Environments & Build Matrix

| Target / Profile | Hot-Path Backend | Compiler / Arch | Default FP Contraction | Stack Constraints | Verification Method |
|---|---|---|---|---|---|
| **Linux x86-64 release (default)** | Native Rust `sprs::prod::mul_acc_mat_vec_csr` / `csr_mulacc_dense_colmaj` | `rustc 1.100.1` (`cargo --release`, `-C opt-level=3`, x86-64 baseline SSE2) | OFF (Rust `a * b + c` does not contract to FMA without explicit `mul_add`) | Standard OS thread stack (8 MB); zero hot-path stack arrays | **Run** (native tests, clippy, fmt, doc, benchmarks on AMD Ryzen 9 7900X3D) |
| **Linux x86-64 Miri** | Native Rust interpreter | `rustc nightly` + Miri | N/A (IEEE-754 non-contracted) | Miri stack | **Run** (`cargo +nightly miri test -p sprs --no-default-features --features alga,approx,serde`) |
| **Linux x86-64 `--no-default-features` & `--features approx`** | Native Rust | `rustc 1.100.1` | OFF | 8 MB | **Run** (`cargo test --no-default-features -p sprs`, `cargo test --features approx -p sprs`) |
| **Linux x86-64 Rattle FFI oracle** | Proved Rattle x86-64 kernels (`libsprs_rattle.so`, AVX2/FMA via `rattle_join(o3=True)`) | Rattle (`#![total]`, `proved = True`, 0 axioms) | Explicit in spec (`fir_mac64` non-FMA in base; `fir_mac_fma64` / `dot4_fma64` FMA in opt) | Fixed small register accumulators | **Run** (Bazel proofs + direct Rust FFI parity & benchmark harness) |
| **macOS / ARM64 / Windows** | Same portable Rust code (no arch-specific unsafe required, or optional runtime-detected SIMD with portable fallback) | `rustc` stable / MSRV 1.88.0 | OFF (Rust does not auto-contract `a * b + c`) | Standard OS stack | **Not tested** on remote macOS/Windows hardware (portable Rust verified natively + Miri on Linux x86-64) |

## 3. Configuration Options

| Option / Feature | Default | Effect on output | Effect on speed or memory | Upstream tests that build it |
|---|---|---|---|---|
| `default = ["alga", "multi_thread"]` | **ON** (headline) | None for CSR SpMV | Enables `rayon`/`num_cpus` for `smmp` parallel ops; CSR SpMV is single-threaded | `cargo test -p sprs` |
| `--no-default-features` | OFF | None | Drops `alga`, `rayon`, `num_cpus` | `ci.yml` `optional_none` |
| `--features approx` | OFF | Enables `approx` traits | None | `ci.yml` `optional_approx` |
| `--features serde` | OFF | Enables serialization | None | `ci.yml` `miri` |
| `--all-features` | OFF | All optional traits | None | `ci.yml` `clippy`, `documentation` |

## 4. Shipped-Build Impact Truth Table

- **`sprs/src/sparse/prod.rs` (`mul_acc_mat_vec_csr` and `csr_mulacc_dense_colmaj`)**:
  - **Callers:**
    - Direct public API: `sprs::prod::mul_acc_mat_vec_csr(mat, in_vec, res_vec)` (accepts slices `&[T]`, `Vec<T>`, `ArrayView1<T>`, `Array1<T>` via sealed `DenseVector`/`DenseVectorMut`).
    - Operator overload: `&CsMat * &Array1` and `CsMat::dot(&Array1)` (`sprs/src/sparse/csmat.rs:2135`) call `prod::csr_mulacc_dense_colmaj`.
    - Narrow dense-matrix products: `&CsMat * &Array2` for `cols < 8` (`sprs/src/sparse/csmat.rs:2013`) and `Array2::dot(&CsMat)` for `cols < 8` (`csmat.rs:2072`) call `prod::csr_mulacc_dense_colmaj`.
  - **Helps:** Every build of `sprs` (all feature sets, all OS/CPU targets) executing CSR SpMV or narrow CSR-by-dense products with contiguous `f64`/`f32` or generic dense vectors.
  - **Does NOT speed up:** CSC products (`mul_acc_mat_vec_csc`, `csc_mulacc_dense_*`), wide dense-matrix products (`cols >= 8`, which use `csr_mulacc_dense_rowmaj`), or sparse-by-sparse products (`smmp`, `csr_mul_csvec`). Non-contiguous strided `ndarray` views fall back cleanly to the exact generic path.

## 5. Numerical & Cross-Backend Contract

- **Precision Regime: Regime C** (for `f64`/`f32` contiguous 4-way unrolled accumulation) + **Exact sequential order preserved** for non-float / custom `MulAcc` types (including signed/unsigned integers where reassociation could change debug overflow behavior, and custom non-associative `MulAcc` implementations).
- **Algebraic Equivalence (over `ℚ`):** Proved via `@rattle_dsp_proofs//dsp_core::dot_4way_eq_seq_q`:
  `(dot_lane4_q x y 0 b + dot_lane4_q x y 1 b) + (dot_lane4_q x y 2 b + dot_lane4_q x y 3 b) ≡ dot_seq_q x y (b * 4)`, extended to arbitrary row length `len = 4 * b + r` (`r < 4`) by adding the scalar tail elements.
- **Forward Rounding Error Bound:** Proved via `@rattle_dsp_proofs//dsp_core::Near` / `Estimate` for `fir_mac64` / `fir_mac_fma64` / `dot4_fma64` steps (single rounding per FMA vs two roundings unfused; explicit `Near` bound composed across 4-way striped accumulation).
- **Two References:**
  1. **Compatibility reference (previous upstream implementation):** Unmodified `upstream/master` (`92f95fd1`) `mul_acc_mat_vec_csr` / `csr_mulacc_dense_colmaj` sequential accumulation.
  2. **Independent accuracy reference:** High-precision rational / extended-precision (`f128` / Python `fractions.Fraction` exact `ℚ`) dot product per row, reporting worst absolute/relative error and count of rows closer vs farther from exact `ℚ`.
- **Edge cases covered:**
  - Empty matrices (`0x0`, `0x5`, `5x0`), empty rows (`nnz_row == 0`), row lengths `0, 1, 2, 3, 4, 5, 7, 8, 9, 15, 16, 17, 33`.
  - Non-zero initial `res_vec` (verifying accumulate `y += A * x`, not overwrite `y = A * x`).
  - Sliced outer views (`mat.slice_outer(start..end)`) where `indptr.raw_storage()[0] != 0`.
  - Multiple index types (`usize`, `u32`, `u16`, `i32`, `i64`).
  - Multiple scalar types (`f64`, `f32`, `i32` overflow-order test, custom `MulAcc` non-float type).
  - Non-contiguous / strided `ndarray::ArrayView1` (`slice(s![..;2])`).
  - Dimension mismatch and storage mismatch panics.

## 6. Stack Frame Budget

- Zero stack-allocated arrays or VLAs added on the hot path; only 4 scalar register accumulators (`s0..s3`, 32 bytes for `f64`). Well under the 4 KB / 8 KB / 32 KB limits.

## 7. Role of Rattle on Each Target

- **x86-64 Linux (`rattle-opt` branch):** Proved `#![total]`, `proved = True`, 0-axiom Rattle crates `//base:sprs_base` (scalar CSR SpMV) and `//opt:sprs_opt` (4-way striped FMA CSR SpMV with proved `valid_csr` bounds-check elision and `dot_4way_eq_seq_q` algebraic equivalence + `Near` forward-error bound), exported via `libsprs_rattle.so` and verified directly from Rust FFI.
- **Upstream PR branch (`perf/csr-spmv-unroll`):** Zero Rattle files, zero Bazel files, zero `.so` dependencies. Clean, idiomatic Rust optimization verified by `cargo test`, `cargo clippy`, `cargo fmt`, `cargo doc`, and `cargo miri test`. Never called "formally verified".
