import sys, zipfile, os, glob
src, dst = sys.argv[1], sys.argv[2]
for z in sorted(glob.glob(os.path.join(src, "*.zip"))):
    name = os.path.basename(z)[:-4]
    with zipfile.ZipFile(z) as zf:
        for info in zf.infolist():
            p = info.filename.replace("\\", "/")
            if p.endswith("/"): continue
            parts = p.split("/")
            if parts[0] == name: parts = parts[1:]
            out = os.path.join(dst, name, *parts)
            os.makedirs(os.path.dirname(out), exist_ok=True)
            with open(out, "wb") as f: f.write(zf.read(info))
