use ndarray::Array1;
use sprs::prod::mul_acc_mat_vec_csr;
use sprs::{CsMatI, CsMatViewI};
use std::env;
use std::fs::File;
use std::hint::black_box;
use std::io::{BufWriter, Write};
use std::time::Instant;

#[cfg(feature = "rattle-ffi")]
extern "C" {
    fn sprs_rattle_csr_spmv_f64_base(
        nrows: usize,
        ncols: usize,
        nnz: usize,
        row_map_ptr: *const u32,
        row_map_len: usize,
        entries_ptr: *const u32,
        entries_len: usize,
        vals_ptr: *const f64,
        vals_len: usize,
        x_ptr: *const f64,
        x_len: usize,
        y_ptr: *mut f64,
        y_len: usize,
    );

    fn sprs_rattle_csr_spmv_f64_opt(
        nrows: usize,
        ncols: usize,
        nnz: usize,
        row_map_ptr: *const u32,
        row_map_len: usize,
        entries_ptr: *const u32,
        entries_len: usize,
        vals_ptr: *const f64,
        vals_len: usize,
        x_ptr: *const f64,
        x_len: usize,
        y_ptr: *mut f64,
        y_len: usize,
    );
}

#[derive(Clone)]
struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Deterministic dyadic float in [-2.0, 2.0) with exact rational representation.
    fn next_f64(&mut self) -> f64 {
        let bits = (self.next_u64() >> 11) as i64;
        // Scale to [-2.0, 2.0)
        ((bits as f64) * (1.0 / ((1u64 << 52) as f64))) - 1.0
    }
}

struct CsrCase {
    name: &'static str,
    nrows: usize,
    ncols: usize,
    indptr_u32: Vec<u32>,
    indices_u32: Vec<u32>,
    indptr_usize: Vec<usize>,
    indices_usize: Vec<usize>,
    vals: Vec<f64>,
    x: Vec<f64>,
    y0: Vec<f64>,
}

impl CsrCase {
    fn view_u32(&self) -> CsMatViewI<'_, f64, u32, u32> {
        CsMatViewI::new(
            (self.nrows, self.ncols),
            &self.indptr_u32,
            &self.indices_u32,
            &self.vals,
        )
    }

    fn view_usize(&self) -> CsMatViewI<'_, f64, usize, usize> {
        CsMatViewI::new(
            (self.nrows, self.ncols),
            &self.indptr_usize,
            &self.indices_usize,
            &self.vals,
        )
    }

    fn to_owned_usize(&self) -> CsMatI<f64, usize, usize> {
        CsMatI::new(
            (self.nrows, self.ncols),
            self.indptr_usize.clone(),
            self.indices_usize.clone(),
            self.vals.clone(),
        )
    }
}

fn build_2d_5pt(name: &'static str, grid: usize, seed: u64) -> CsrCase {
    let mut rng = SplitMix64(seed);
    let n = grid * grid;
    let mut indptr = Vec::with_capacity(n + 1);
    let mut indices = Vec::with_capacity(5 * n);
    let mut vals = Vec::with_capacity(5 * n);
    indptr.push(0u32);
    for r in 0..grid {
        for c in 0..grid {
            let idx = r * grid + c;
            let mut cols = Vec::with_capacity(5);
            if r > 0 {
                cols.push((r - 1) * grid + c);
            }
            if c > 0 {
                cols.push(r * grid + (c - 1));
            }
            cols.push(idx);
            if c + 1 < grid {
                cols.push(r * grid + (c + 1));
            }
            if r + 1 < grid {
                cols.push((r + 1) * grid + c);
            }
            for col in cols {
                indices.push(col as u32);
                vals.push(rng.next_f64());
            }
            indptr.push(indices.len() as u32);
        }
    }
    let x: Vec<f64> = (0..n).map(|_| rng.next_f64()).collect();
    let y0: Vec<f64> = (0..n).map(|_| rng.next_f64()).collect();
    let indptr_usize = indptr.iter().map(|&v| v as usize).collect();
    let indices_usize = indices.iter().map(|&v| v as usize).collect();
    CsrCase {
        name,
        nrows: n,
        ncols: n,
        indptr_u32: indptr,
        indices_u32: indices,
        indptr_usize,
        indices_usize,
        vals,
        x,
        y0,
    }
}

fn build_banded_random(
    name: &'static str,
    nrows: usize,
    ncols: usize,
    nnz_per_row: usize,
    variable: bool,
    seed: u64,
) -> CsrCase {
    let mut rng = SplitMix64(seed);
    let mut indptr = Vec::with_capacity(nrows + 1);
    let mut indices = Vec::with_capacity(nrows * nnz_per_row);
    let mut vals = Vec::with_capacity(nrows * nnz_per_row);
    indptr.push(0u32);
    let mut row_cols = Vec::with_capacity(nnz_per_row * 4);
    for r in 0..nrows {
        let k = if variable {
            // Mix of empty, tiny (1..3), medium (4..19), and wide (32..96) rows
            match r % 16 {
                0 => 0,
                1 => 1,
                2 => 2,
                3 => 3,
                4 => 4,
                5 => 5,
                6 => 7,
                7 => 8,
                8 => 9,
                9..=13 => nnz_per_row,
                14 => nnz_per_row * 2 + 3,
                _ => nnz_per_row * 3 + 1,
            }
        } else {
            nnz_per_row
        };
        let k = k.min(ncols);
        row_cols.clear();
        // Mix local band + scattered columns (realistic FEM + graph)
        let half = (k / 2).max(1);
        let center = r % ncols;
        let band_start = center.saturating_sub(half);
        for j in 0..k {
            let col = if j % 3 == 0 {
                (rng.next_u64() as usize) % ncols
            } else {
                (band_start + j) % ncols
            };
            row_cols.push(col as u32);
        }
        row_cols.sort_unstable();
        row_cols.dedup();
        for &c in &row_cols {
            indices.push(c);
            vals.push(rng.next_f64());
        }
        indptr.push(indices.len() as u32);
    }
    let x: Vec<f64> = (0..ncols).map(|_| rng.next_f64()).collect();
    let y0: Vec<f64> = (0..nrows).map(|_| rng.next_f64()).collect();
    let indptr_usize = indptr.iter().map(|&v| v as usize).collect();
    let indices_usize = indices.iter().map(|&v| v as usize).collect();
    CsrCase {
        name,
        nrows,
        ncols,
        indptr_u32: indptr,
        indices_u32: indices,
        indptr_usize,
        indices_usize,
        vals,
        x,
        y0,
    }
}

fn fnv1a_f64(xs: &[f64]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &v in xs {
        for b in v.to_bits().to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

fn ulp_diff(a: f64, b: f64) -> u64 {
    if a == b {
        return 0;
    }
    let ia = a.to_bits() as i64;
    let ib = b.to_bits() as i64;
    let oa = if ia < 0 { i64::MIN - ia } else { ia };
    let ob = if ib < 0 { i64::MIN - ib } else { ib };
    oa.abs_diff(ob)
}

fn run_parity(dump_path: Option<&str>) {
    let cases = vec![
        build_banded_random("edge_var_256", 256, 256, 16, true, 0x1111_2222),
        build_2d_5pt("small_5pt_50", 50, 0x3333_4444),
        build_banded_random("med_band16", 1024, 1024, 16, false, 0x5555_6666),
        build_banded_random("med_dense32", 1024, 1024, 32, false, 0x7777_8888),
        build_banded_random("large_var_4096", 4096, 4096, 32, true, 0x9999_aaaa),
    ];

    let mut dump_file = dump_path.map(|p| BufWriter::new(File::create(p).unwrap()));

    for case in &cases {
        let mut y_rust_usize = case.y0.clone();
        mul_acc_mat_vec_csr(case.view_usize(), case.x.as_slice(), &mut y_rust_usize);

        let mut y_rust_u32 = case.y0.clone();
        mul_acc_mat_vec_csr(case.view_u32(), case.x.as_slice(), &mut y_rust_u32);

        // Verify usize and u32 index types give identical bits
        assert_eq!(
            y_rust_usize.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            y_rust_u32.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            "usize vs u32 mismatch on {}",
            case.name
        );

        // Verify `&CsMat * &Array1` (starts from y=0) matches mul_acc_mat_vec_csr with y=0
        let mat_owned = case.to_owned_usize();
        let x_arr = Array1::from_vec(case.x.clone());
        let y_mul = &mat_owned * &x_arr;
        let mut y_zero_acc = vec![0.0f64; case.nrows];
        mul_acc_mat_vec_csr(case.view_usize(), case.x.as_slice(), &mut y_zero_acc);
        assert_eq!(
            y_mul.as_slice().unwrap().iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            y_zero_acc.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            "&CsMat * &Array1 mismatch on {}",
            case.name
        );

        #[cfg(feature = "rattle-ffi")]
        {
            let mut y_rbase = case.y0.clone();
            let mut y_ropt = case.y0.clone();
            unsafe {
                sprs_rattle_csr_spmv_f64_base(
                    case.nrows,
                    case.ncols,
                    case.vals.len(),
                    case.indptr_u32.as_ptr(),
                    case.indptr_u32.len(),
                    case.indices_u32.as_ptr(),
                    case.indices_u32.len(),
                    case.vals.as_ptr(),
                    case.vals.len(),
                    case.x.as_ptr(),
                    case.x.len(),
                    y_rbase.as_mut_ptr(),
                    y_rbase.len(),
                );
                sprs_rattle_csr_spmv_f64_opt(
                    case.nrows,
                    case.ncols,
                    case.vals.len(),
                    case.indptr_u32.as_ptr(),
                    case.indptr_u32.len(),
                    case.indices_u32.as_ptr(),
                    case.indices_u32.len(),
                    case.vals.as_ptr(),
                    case.vals.len(),
                    case.x.as_ptr(),
                    case.x.len(),
                    y_ropt.as_mut_ptr(),
                    y_ropt.len(),
                );
            }

            let mut max_abs_base = 0.0f64;
            let mut max_ulp_base = 0u64;
            let mut diff_rows_base = 0usize;
            let mut max_abs_opt = 0.0f64;
            let mut max_ulp_opt = 0u64;
            let mut diff_rows_opt = 0usize;
            let mut worst_row_opt = 0usize;

            for r in 0..case.nrows {
                let d_b = (y_rust_usize[r] - y_rbase[r]).abs();
                let u_b = ulp_diff(y_rust_usize[r], y_rbase[r]);
                if u_b > 0 {
                    diff_rows_base += 1;
                }
                if d_b > max_abs_base {
                    max_abs_base = d_b;
                }
                if u_b > max_ulp_base {
                    max_ulp_base = u_b;
                }

                let d_o = (y_rust_usize[r] - y_ropt[r]).abs();
                let u_o = ulp_diff(y_rust_usize[r], y_ropt[r]);
                if u_o > 0 {
                    diff_rows_opt += 1;
                }
                if d_o > max_abs_opt {
                    max_abs_opt = d_o;
                    worst_row_opt = r;
                }
                if u_o > max_ulp_opt {
                    max_ulp_opt = u_o;
                }
            }

            println!(
                "PARITY {:16} nrows={:5} nnz={:7} | rust_fnv={:016x} rbase_fnv={:016x} ropt_fnv={:016x} | rust_vs_rbase: diff_rows={:4} max_abs={:.3e} max_ulp={:3} | rust_vs_ropt: diff_rows={:4} max_abs={:.3e} max_ulp={:3} (worst_row={})",
                case.name,
                case.nrows,
                case.vals.len(),
                fnv1a_f64(&y_rust_usize),
                fnv1a_f64(&y_rbase),
                fnv1a_f64(&y_ropt),
                diff_rows_base,
                max_abs_base,
                max_ulp_base,
                diff_rows_opt,
                max_abs_opt,
                max_ulp_opt,
                worst_row_opt,
            );
            assert!(
                max_abs_base < 1e-12 && max_abs_opt < 1e-12,
                "Regime C parity failed on {}",
                case.name
            );

            if let Some(ref mut w) = dump_file {
                // Dump compact case for Python exact Q reference (edge_var_256 and small_5pt_50)
                if case.nrows <= 2500 {
                    writeln!(
                        w,
                        "CASE {} {} {} {}",
                        case.name,
                        case.nrows,
                        case.ncols,
                        case.vals.len()
                    )
                    .unwrap();
                    write!(w, "ROWMAP").unwrap();
                    for &v in &case.indptr_u32 {
                        write!(w, " {}", v).unwrap();
                    }
                    writeln!(w).unwrap();
                    write!(w, "ENTRIES").unwrap();
                    for &v in &case.indices_u32 {
                        write!(w, " {}", v).unwrap();
                    }
                    writeln!(w).unwrap();
                    write!(w, "VALS").unwrap();
                    for &v in &case.vals {
                        write!(w, " {:016x}", v.to_bits()).unwrap();
                    }
                    writeln!(w).unwrap();
                    write!(w, "X").unwrap();
                    for &v in &case.x {
                        write!(w, " {:016x}", v.to_bits()).unwrap();
                    }
                    writeln!(w).unwrap();
                    write!(w, "Y0").unwrap();
                    for &v in &case.y0 {
                        write!(w, " {:016x}", v.to_bits()).unwrap();
                    }
                    writeln!(w).unwrap();
                    write!(w, "Y_RUST").unwrap();
                    for &v in &y_rust_usize {
                        write!(w, " {:016x}", v.to_bits()).unwrap();
                    }
                    writeln!(w).unwrap();
                    write!(w, "Y_RBASE").unwrap();
                    for &v in &y_rbase {
                        write!(w, " {:016x}", v.to_bits()).unwrap();
                    }
                    writeln!(w).unwrap();
                    write!(w, "Y_ROPT").unwrap();
                    for &v in &y_ropt {
                        write!(w, " {:016x}", v.to_bits()).unwrap();
                    }
                    writeln!(w).unwrap();
                }
            }
        }

        #[cfg(not(feature = "rattle-ffi"))]
        {
            println!(
                "PARITY {:16} nrows={:5} nnz={:7} | rust_fnv={:016x}",
                case.name,
                case.nrows,
                case.vals.len(),
                fnv1a_f64(&y_rust_usize),
            );
            if let Some(ref mut w) = dump_file {
                if case.nrows <= 2500 {
                    writeln!(
                        w,
                        "CASE {} {} {} {}",
                        case.name,
                        case.nrows,
                        case.ncols,
                        case.vals.len()
                    )
                    .unwrap();
                    write!(w, "Y_RUST").unwrap();
                    for &v in &y_rust_usize {
                        write!(w, " {:016x}", v.to_bits()).unwrap();
                    }
                    writeln!(w).unwrap();
                }
            }
        }
    }
}

fn median_us(mut times_us: Vec<f64>) -> f64 {
    times_us.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = times_us.len();
    if n % 2 == 1 {
        times_us[n / 2]
    } else {
        0.5 * (times_us[n / 2 - 1] + times_us[n / 2])
    }
}

fn run_bench(arm: &str, rounds: usize) {
    let workloads: Vec<(CsrCase, usize)> = vec![
        (build_2d_5pt("small_5pt_10k", 100, 0x1010_2020), 200),
        (
            build_banded_random("med_band16_8k", 8_192, 8_192, 16, false, 0x3030_4040),
            100,
        ),
        (
            build_banded_random("med_dense32_4k", 4_096, 4_096, 32, false, 0x5050_6060),
            100,
        ),
        (
            build_banded_random("large_fem64_16k", 16_384, 16_384, 64, false, 0x7070_8080),
            15,
        ),
        (
            build_banded_random("large_var_16k", 16_384, 16_384, 32, true, 0x9090_a0a0),
            20,
        ),
    ];

    println!("ARM={} ROUNDS={}", arm, rounds);
    for (case, iters) in &workloads {
        let mut y = vec![0.0f64; case.nrows];
        let mut times = Vec::with_capacity(rounds);
        let mat_usize = case.view_usize();
        let mat_u32 = case.view_u32();
        let mat_owned = case.to_owned_usize();
        let x_arr = Array1::from_vec(case.x.clone());

        // Warmup (stabilize CPU boost & caches before timed rounds)
        for _ in 0..20 {
            y.copy_from_slice(&case.y0);
            match arm {
                "rust-usize" => {
                    mul_acc_mat_vec_csr(mat_usize, case.x.as_slice(), &mut y);
                    black_box(&y);
                }
                "rust-u32" => {
                    mul_acc_mat_vec_csr(mat_u32, case.x.as_slice(), &mut y);
                    black_box(&y);
                }
                "rust-arr1" => {
                    let res = &mat_owned * &x_arr;
                    black_box(&res);
                }
                #[cfg(feature = "rattle-ffi")]
                "rattle-base" => {
                    unsafe {
                        sprs_rattle_csr_spmv_f64_base(
                            case.nrows,
                            case.ncols,
                            case.vals.len(),
                            case.indptr_u32.as_ptr(),
                            case.indptr_u32.len(),
                            case.indices_u32.as_ptr(),
                            case.indices_u32.len(),
                            case.vals.as_ptr(),
                            case.vals.len(),
                            case.x.as_ptr(),
                            case.x.len(),
                            y.as_mut_ptr(),
                            y.len(),
                        );
                    }
                    black_box(&y);
                }
                #[cfg(feature = "rattle-ffi")]
                "rattle-opt" => {
                    unsafe {
                        sprs_rattle_csr_spmv_f64_opt(
                            case.nrows,
                            case.ncols,
                            case.vals.len(),
                            case.indptr_u32.as_ptr(),
                            case.indptr_u32.len(),
                            case.indices_u32.as_ptr(),
                            case.indices_u32.len(),
                            case.vals.as_ptr(),
                            case.vals.len(),
                            case.x.as_ptr(),
                            case.x.len(),
                            y.as_mut_ptr(),
                            y.len(),
                        );
                    }
                    black_box(&y);
                }
                _ => panic!("unknown arm: {}", arm),
            }
        }

        for _ in 0..rounds {
            y.copy_from_slice(&case.y0);
            let t0 = Instant::now();
            for _ in 0..*iters {
                match arm {
                    "rust-usize" => {
                        mul_acc_mat_vec_csr(
                            black_box(mat_usize),
                            black_box(case.x.as_slice()),
                            black_box(&mut y),
                        );
                    }
                    "rust-u32" => {
                        mul_acc_mat_vec_csr(
                            black_box(mat_u32),
                            black_box(case.x.as_slice()),
                            black_box(&mut y),
                        );
                    }
                    "rust-arr1" => {
                        let res = black_box(&mat_owned) * black_box(&x_arr);
                        black_box(res);
                    }
                    #[cfg(feature = "rattle-ffi")]
                    "rattle-base" => unsafe {
                        sprs_rattle_csr_spmv_f64_base(
                            case.nrows,
                            case.ncols,
                            case.vals.len(),
                            case.indptr_u32.as_ptr(),
                            case.indptr_u32.len(),
                            case.indices_u32.as_ptr(),
                            case.indices_u32.len(),
                            case.vals.as_ptr(),
                            case.vals.len(),
                            case.x.as_ptr(),
                            case.x.len(),
                            y.as_mut_ptr(),
                            y.len(),
                        );
                    },
                    #[cfg(feature = "rattle-ffi")]
                    "rattle-opt" => unsafe {
                        sprs_rattle_csr_spmv_f64_opt(
                            case.nrows,
                            case.ncols,
                            case.vals.len(),
                            case.indptr_u32.as_ptr(),
                            case.indptr_u32.len(),
                            case.indices_u32.as_ptr(),
                            case.indices_u32.len(),
                            case.vals.as_ptr(),
                            case.vals.len(),
                            case.x.as_ptr(),
                            case.x.len(),
                            y.as_mut_ptr(),
                            y.len(),
                        );
                    },
                    _ => unreachable!(),
                }
            }
            let dt = t0.elapsed().as_secs_f64() * 1e6 / (*iters as f64);
            times.push(dt);
        }

        let med = median_us(times);
        let gflops = (2.0 * case.vals.len() as f64) / (med * 1e3);
        println!(
            "BENCH {:16} {:12} nrows={:5} nnz={:7} median_us={:9.2} gflops={:6.2}",
            case.name,
            arm,
            case.nrows,
            case.vals.len(),
            med,
            gflops
        );
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: sprs_rattle_harness parity [dump_path] | bench <arm> [rounds]");
        std::process::exit(2);
    }
    match args[1].as_str() {
        "parity" => {
            let dump = args.get(2).map(|s| s.as_str());
            run_parity(dump);
        }
        "bench" => {
            let arm = args.get(2).map(|s| s.as_str()).unwrap_or("rust-usize");
            let rounds: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(25);
            run_bench(arm, rounds);
        }
        other => {
            eprintln!("Unknown mode: {}", other);
            std::process::exit(2);
        }
    }
}
