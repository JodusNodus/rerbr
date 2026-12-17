import sys, csv, os, glob, re, math
root = sys.argv[1]
rows = []
for d in sorted(glob.glob(os.path.join(root, "*"))):
    car = os.path.basename(d)
    err = open(os.path.join(d, "stderr.log"), errors="replace").read() if os.path.exists(os.path.join(d,"stderr.log")) else ""
    errs = [l for l in err.splitlines() if l.startswith("car-tests: ") and (car in l) and re.search(r"(import|build|panick|error|Err|failed|refus)", l, re.I) and "worst" not in l and "stage" not in l[:22]]
    done = open(os.path.join(d,"done")).read().strip() if os.path.exists(os.path.join(d,"done")) else "NOT DONE"
    crow = {}
    p = os.path.join(d, "car-tests.csv")
    n = 0; fails = 0; over2 = 0; worst = (0, "")
    missing = []
    vals = {}
    if os.path.exists(p):
        for r in csv.DictReader(open(p)):
            n += 1
            key = r["test"] + "." + r["metric"]
            vals[key] = r
            if r["pass"] != "pass":
                fails += 1
            try:
                ratio = float(r["ratio"])
            except: ratio = float("nan")
            if r["ours"] in ("", "nan", "NaN") or (r["ours"] and not math.isfinite(float(r["ours"]))):
                missing.append(key)
            if math.isfinite(ratio):
                if ratio > 2: over2 += 1
                if ratio > worst[0]: worst = (ratio, key)
    rows.append(dict(car=car, done=done, n=n, fails=fails, over2=over2, worst=f"{worst[1]}={worst[0]:.1f}", missing=";".join(missing), errs=" | ".join(errs)[:300], vals=vals))
w = csv.writer(sys.stdout)
w.writerow(["car","done","metrics","fail","over2x","worst","nonfinite_or_missing","errors"])
for r in rows:
    w.writerow([r["car"], r["done"], r["n"], r["fails"], r["over2"], r["worst"], r["missing"], r["errs"]])
