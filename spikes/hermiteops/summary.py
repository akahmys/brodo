"""Prints a run's tables, and the ratios and extremes REPORT.md derives from them."""
import csv, pathlib, sys

O = pathlib.Path(sys.argv[1])
rows = [r for r in csv.DictReader(open(O / "cases.tsv"), delimiter="\t")]
direct = {r["case"]: r for r in rows if r["method"] == "direct"}

def f(r, k):
    return float(r[k])

print("# by method: cases, then the most over them; 'beside' is the direct set's own")
print("method\tcases\toff_max\tbeside\tedge_max\tbeside\tedge_mean\tbeside\tgroups\tcrossed\tbeside")
LATTICE = "flush- lattice"  # its direct set holds a skin of no thickness (REPORT.md)
SMALL = "0.1 "
for name, methods, pick in [
    ("combined", ["combined"], lambda c: c != LATTICE),
    ("blended", ["blended"], lambda c: True),
    ("unblended", ["unblended"], lambda c: True),
    ("offset by 0.4 and 2, rebuilt", ["rebuilt"], lambda c: SMALL not in c),
    ("offset by 0.4 and 2, sided", ["sided"], lambda c: SMALL not in c),
    ("offset by 0.4 and 2, newton", ["newton"], lambda c: SMALL not in c),
    ("offset by 0.1, rebuilt", ["rebuilt"], lambda c: SMALL in c),
    ("offset by 0.1, sided", ["sided"], lambda c: SMALL in c),
    ("offset by 0.1, newton", ["newton"], lambda c: SMALL in c),
    ("shell, kept", ["kept"], lambda c: True),
    ("shell, distance", ["distance"], lambda c: True),
    ("chain", ["chain"], lambda c: True),
    ("values", ["values"], lambda c: c != LATTICE),
    ("nets", ["nets"], lambda c: c != LATTICE),
]:
    v = [r for r in rows if r["method"] in methods and pick(r["case"])]
    e = [r for r in v if int(r["edge_points"]) and r["edge_max"] != "inf"]
    d = [direct[r["case"]] for r in v]
    de = [direct[r["case"]] for r in e]
    mean = lambda x: sum(f(r, "edge_mean") for r in x) / max(len(x), 1)
    groups = "-" if v[0]["groups"] == "-" else sum(int(r["groups"]) for r in v)
    print(f"{name}\t{len(v)}\t{max(f(r,'off_max') for r in v):.3f}\t{max(f(r,'off_max') for r in d):.3f}"
          f"\t{max(f(r,'edge_max') for r in e):.3f}\t{max(f(r,'edge_max') for r in de):.3f}"
          f"\t{mean(e):.4f}\t{mean(de):.4f}\t{groups}"
          f"\t{sum(int(r['crossed']) for r in v)}\t{sum(int(r['crossed']) for r in d)}")
print("\n# time.tsv, derived: a set's time without brodo's check, and the check's share")
print("load\toperation\tmethod\trest_ms\tcheck_share_pct")
for r in csv.DictReader(open(O / "time.tsv"), delimiter="\t"):
    if r["of_it_check_ms"]:
        s, c = f(r, "set_ms"), f(r, "of_it_check_ms")
        print(f"{r['load']}\t{r['operation']}\t{r['method']}\t{s - c:.1f}\t{100 * c / s:.0f}")
for f_ in ["triangles.txt", "time.tsv", "peak.tsv", "random.tsv", "small.tsv", "robust.tsv",
           "defect-none.tsv", "defect-normal.tsv", "defect-pick.tsv", "defect-group.tsv", "cases.tsv"]:
    print(f"\n# {f_}")
    print((O / f_).read_text().rstrip())
