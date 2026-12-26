#!/usr/bin/env python3
"""Independent exact rational (Q) reference and two-reference comparator for sprs CSR SpMV."""
import hashlib
import struct
import sys
from fractions import Fraction


def hex_to_f64(h: str) -> float:
    return struct.unpack("<d", bytes.fromhex(h)[::-1])[0]


def sha256_f64s(hex_list) -> str:
    h = hashlib.sha256()
    for hx in hex_list:
        h.update(bytes.fromhex(hx)[::-1])
    return h.hexdigest()


def parse_dump(path: str):
    cases = {}
    cur = None
    with open(path) as f:
        for line in f:
            parts = line.strip().split()
            if not parts:
                continue
            tag = parts[0]
            if tag == "CASE":
                name = parts[1]
                cur = {
                    "name": name,
                    "nrows": int(parts[2]),
                    "ncols": int(parts[3]),
                    "nnz": int(parts[4]),
                }
                cases[name] = cur
            elif tag in ("ROWMAP", "ENTRIES"):
                cur[tag] = [int(x) for x in parts[1:]]
            else:
                cur[tag] = parts[1:]
    return cases


def main():
    if len(sys.argv) < 2:
        print("Usage: exact_ref.py <rattle_dump> [cand_dump]", file=sys.stderr)
        sys.exit(2)

    base_cases = parse_dump(sys.argv[1])
    cand_cases = parse_dump(sys.argv[2]) if len(sys.argv) >= 3 else None

    for name, c in base_cases.items():
        row_map = c["ROWMAP"]
        entries = c["ENTRIES"]
        vals = [hex_to_f64(h) for h in c["VALS"]]
        x = [hex_to_f64(h) for h in c["X"]]
        y0 = [hex_to_f64(h) for h in c["Y0"]]
        y_up = [hex_to_f64(h) for h in c["Y_RUST"]]
        y_rbase = [hex_to_f64(h) for h in c["Y_RBASE"]]
        y_ropt = [hex_to_f64(h) for h in c["Y_ROPT"]]

        # Compute exact rational Q reference per row
        q_ref = []
        for r in range(c["nrows"]):
            acc = Fraction(y0[r])
            for p in range(row_map[r], row_map[r + 1]):
                acc += Fraction(vals[p]) * Fraction(x[entries[p]])
            q_ref.append(acc)

        print(f"=== Case: {name} (nrows={c['nrows']}, nnz={c['nnz']}) ===")
        print(f"  SHA-256 upstream : {sha256_f64s(c['Y_RUST'])}")
        print(f"  SHA-256 rbase    : {sha256_f64s(c['Y_RBASE'])}")
        print(f"  SHA-256 ropt     : {sha256_f64s(c['Y_ROPT'])}")

        def report(label, ys, ys_hex, ref_up):
            max_err_q = 0.0
            worst_q_row = 0
            max_diff_up = 0.0
            worst_up_row = 0
            diff_cnt = 0
            closer = 0
            farther = 0
            for r, (v, u, q) in enumerate(zip(ys, ref_up, q_ref)):
                eq_v = float(abs(Fraction(v) - q))
                eq_u = float(abs(Fraction(u) - q))
                if eq_v > max_err_q:
                    max_err_q = eq_v
                    worst_q_row = r
                du = abs(v - u)
                if ys_hex[r] != c["Y_RUST"][r]:
                    diff_cnt += 1
                    if eq_v < eq_u:
                        closer += 1
                    elif eq_v > eq_u:
                        farther += 1
                if du > max_diff_up:
                    max_diff_up = du
                    worst_up_row = r
            print(
                f"  {label:14s}: diff_vs_up={diff_cnt:4d}/{c['nrows']} "
                f"max_diff_up={max_diff_up:.3e} (row {worst_up_row}) | "
                f"max_err_Q={max_err_q:.3e} (row {worst_q_row}) | "
                f"closer_to_Q={closer} farther={farther}"
            )

        report("upstream", y_up, c["Y_RUST"], y_up)
        report("rattle-base", y_rbase, c["Y_RBASE"], y_up)
        report("rattle-opt", y_ropt, c["Y_ROPT"], y_up)

        if cand_cases and name in cand_cases:
            yc_hex = cand_cases[name]["Y_RUST"]
            yc = [hex_to_f64(h) for h in yc_hex]
            print(f"  SHA-256 native   : {sha256_f64s(yc_hex)}")
            report("native-opt", yc, yc_hex, y_up)


if __name__ == "__main__":
    main()
