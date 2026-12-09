#!/usr/bin/env python3
"""same-image.py BASE_BIN NEW_BIN [--session NAME] [--attempt N] [--steps N] [--physics NAME] [rsf_compare options]:
whether two builds of rbr-standalone leave the same image after every step of a recorded drive.

For a change that must not change behaviour: BASE_BIN is the build before it. Each build runs the drive through
harness/rsf_compare.py --fast with RBR_IMAGE_HASH set (rbr-standalone's headless/image_hash.rs: a hash a step of every
word outside the stack, the held typed state lowered). BASE_BIN and NEW_BIN run in parallel; with --base-hash FILE the
base's hashes are read from FILE when present (or written there once and reused across runs of the same base commit).
On the first step that differs both run again to that step with RBR_IMAGE_HASH_AT, and the words that differ are listed.
--physics runs both with that physics profile; the rest goes to rsf_compare (--damage, --setup, ...). Needs the dev.env
folders (scripts/dev-env.sh). Exit 0 when the same.
"""
import argparse, concurrent.futures, os, pathlib, shutil, struct, subprocess, sys, tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("base")
    ap.add_argument("new")
    ap.add_argument("--session", default="drive2")
    ap.add_argument("--attempt", default="5")
    ap.add_argument("--steps", type=int, default=3000)
    ap.add_argument("--physics")
    ap.add_argument("--base-hash", help="cache file for base hashes (reused if non-empty, else written)")
    ap.add_argument("--settings", help="the rsf-settings binary (default: this checkout's, else the main checkout's)")
    args, rest = ap.parse_known_args()
    if not args.settings:
        common = subprocess.run(
            ["git", "rev-parse", "--path-format=absolute", "--git-common-dir"], cwd=ROOT, capture_output=True, text=True
        ).stdout.strip()
        built = [
            r / sub / "rsf-settings"
            for r in (ROOT, pathlib.Path(common).parent)
            for sub in ("target/gate", "target/release")
        ]
        args.settings = str(next((b for b in built if b.exists()), built[0]))
    session = pathlib.Path(os.environ["RBR_RECORDINGS"]) / "rsf" / args.session
    work = pathlib.Path(tempfile.mkdtemp(prefix="same-image-"))

    def unpack(path):
        data = pathlib.Path(path).read_bytes()
        return struct.unpack(f"<{len(data) // 8}Q", data)

    def run(tag, binary, steps, dump_at=None, extra_env=None):
        binary = pathlib.Path(binary).resolve()
        if args.physics:
            shim = work / f"{tag}.sh"
            shim.write_text(f'#!/bin/sh\nexec "{binary}" "$@" --physics {args.physics}\n')
            shim.chmod(0o755)
            binary = shim
        hashes = work / f"{tag}.hash"
        env = dict(os.environ, RBR_IMAGE_HASH=str(hashes))
        if dump_at is not None:
            env["RBR_IMAGE_HASH_AT"] = str(dump_at)
        if extra_env:
            env.update(extra_env)
        command = [sys.executable, "-I", "-B", str(ROOT / "harness/rsf_compare.py"), str(session)]
        command += ["--attempt", args.attempt, "--sections", "physics", "--fast", "--out", str(work / tag)]
        command += ["--standalone", str(binary), "--settings", args.settings, "--steps", str(steps), *rest]
        done = subprocess.run(command, env=env, cwd=ROOT, capture_output=True, text=True)
        if not hashes.exists() or hashes.stat().st_size == 0:
            summary = work / tag / args.attempt / "summary.json"
            why = summary.read_text()[:600] if summary.exists() else ""
            sys.exit(f"{tag}: no hashes written\n{done.stdout[-2000:]}\n{done.stderr[-2000:]}\n{why}")
        return unpack(hashes), hashes

    base_cache = pathlib.Path(args.base_hash) if args.base_hash else None
    if base_cache and base_cache.exists() and base_cache.stat().st_size > 0:
        base = unpack(base_cache)
        new, _ = run("new", args.new, args.steps)
    else:
        with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
            f_base = pool.submit(run, "base", args.base, args.steps)
            f_new = pool.submit(run, "new", args.new, args.steps)
            (base, base_path), (new, _) = f_base.result(), f_new.result()
        if base_cache:
            base_cache.parent.mkdir(parents=True, exist_ok=True)
            tmp = base_cache.with_suffix(f".tmp.{os.getpid()}")
            shutil.copyfile(base_path, tmp)
            os.replace(tmp, base_cache)
    first = next((k for k, (a, b) in enumerate(zip(base, new)) if a != b), None)
    if first is None and len(base) == len(new):
        shutil.rmtree(work, ignore_errors=True)
        print(f"same image: {len(base)} steps of {args.session}/{args.attempt}" + (f", {args.physics}" if args.physics else ""))
        return 0
    if first is None:
        shutil.rmtree(work, ignore_errors=True)
        print(f"the runs differ in length: {len(base)} and {len(new)} steps, the same up to the shorter")
        return 1

    def image(tag, binary):
        _, hashes = run(tag, binary, first + 1, dump_at=first)
        data = pathlib.Path(str(hashes) + ".image").read_bytes()
        pages = {}
        for at in range(0, len(data), 4 + 4096):
            pages[struct.unpack_from("<I", data, at)[0]] = data[at + 4 : at + 4 + 4096]
        return pages

    with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
        fa = pool.submit(image, "base-at", args.base)
        fb = pool.submit(image, "new-at", args.new)
        a, b = fa.result(), fb.result()
    shutil.rmtree(work, ignore_errors=True)
    words = []
    for page in sorted(a.keys() | b.keys()):
        pa, pb = a.get(page), b.get(page)
        if pa is None or pb is None:
            words.append((page, None, None))
            continue
        for k in range(0, 4096, 4):
            if pa[k : k + 4] != pb[k : k + 4]:
                words.append((page + k, struct.unpack_from("<I", pa, k)[0], struct.unpack_from("<I", pb, k)[0]))
    print(f"first differing step: {first} of {args.session}/{args.attempt}, {len(words)} words")
    for at, x, y in words[:40]:
        print(f"  {at:08x}: page in one image only" if x is None else f"  {at:08x}: base {x:08x} new {y:08x}")
    if len(words) > 40:
        print(f"  ... {len(words) - 40} more")
    return 1


if __name__ == "__main__":
    sys.exit(main())
