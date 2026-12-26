#ifndef SPRS_RATTLE_H
#define SPRS_RATTLE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/**
 * Baseline proved scalar CSR SpMV: y += A * x (exact sequential IEEE-754 f64 order).
 *
 * Preconditions (from `dsp_core::valid_csr`):
 * - `row_map_ptr` non-NULL, `row_map_len == nrows + 1`, monotonically non-decreasing,
 *   and `row_map_ptr[r + 1] <= nnz` for all `0 <= r < nrows`.
 * - `entries_ptr` non-NULL (when `nnz > 0`), `entries_len == nnz`, and
 *   `entries_ptr[p] < ncols` for all `0 <= p < nnz`.
 * - `vals_ptr` non-NULL (when `nnz > 0`), `vals_len == nnz`.
 * - `x_ptr` non-NULL (when `ncols > 0`), `x_len == ncols`.
 * - `y_ptr` non-NULL (when `nrows > 0`), `y_len == nrows`, non-aliasing with all inputs.
 */
void sprs_rattle_csr_spmv_f64_base(
    size_t nrows,
    size_t ncols,
    size_t nnz,
    const uint32_t *row_map_ptr,
    size_t row_map_len,
    const uint32_t *entries_ptr,
    size_t entries_len,
    const double *vals_ptr,
    size_t vals_len,
    const double *x_ptr,
    size_t x_len,
    double *y_ptr,
    size_t y_len
);

/**
 * Optimized proved 4-way striped AVX2/FMA CSR SpMV: y += A * x.
 *
 * Preconditions: identical to `sprs_rattle_csr_spmv_f64_base`.
 * Numerical contract: Regime C — algebraically equivalent over Q via
 * `dsp_core::dot_4way_eq_seq_q` with proved `Near`/`Estimate` forward error bounds.
 */
void sprs_rattle_csr_spmv_f64_opt(
    size_t nrows,
    size_t ncols,
    size_t nnz,
    const uint32_t *row_map_ptr,
    size_t row_map_len,
    const uint32_t *entries_ptr,
    size_t entries_len,
    const double *vals_ptr,
    size_t vals_len,
    const double *x_ptr,
    size_t x_len,
    double *y_ptr,
    size_t y_len
);

#ifdef __cplusplus
}
#endif

#endif /* SPRS_RATTLE_H */
