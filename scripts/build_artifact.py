#!/usr/bin/env python3
"""Build a portable release zip for the current platform (CI and local use).

Usage:
    python scripts/build_artifact.py --name chigui-linux
    python scripts/build_artifact.py --name chigui-windows --skip-verify

Produces dist/<name>.zip with a top-level `chigui/` folder containing the native
binary, documentation, examples, verify.py and SHA256SUMS.txt.
"""

import argparse
import hashlib
import os
import re
import shutil
import subprocess
import sys
import zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DIST = os.path.join(ROOT, "dist")
FIXED_ZIP_TIME = (2026, 12, 29, 0, 0, 0)
BINARY_NAME = "chigui.exe" if os.name == "nt" else "chigui"


def read_version():
    body = open(os.path.join(ROOT, "Cargo.toml"), encoding="utf-8").read()
    m = re.search(r'(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"', body)
    if not m:
        raise SystemExit("cannot find workspace.package version in Cargo.toml")
    return m.group(1)


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--name", default="chigui", help="output zip base name (default: chigui)")
    ap.add_argument("--skip-verify", action="store_true")
    args = ap.parse_args()

    version = read_version()
    binary = os.path.join(ROOT, "target", "release", BINARY_NAME)
    if not os.path.exists(binary):
        raise SystemExit(f"missing release binary: {binary} (run cargo build --release --workspace)")

    vr = subprocess.run([binary, "version"], capture_output=True, text=True, encoding="utf-8")
    if vr.stdout.strip() != f"chigui {version}":
        raise SystemExit(f"binary version mismatch: {vr.stdout.strip()!r} vs Cargo.toml {version!r}")

    stage = os.path.join(DIST, "chigui")
    zip_path = os.path.join(DIST, args.name + ".zip")
    os.makedirs(DIST, exist_ok=True)
    if os.path.isdir(stage):
        shutil.rmtree(stage)
    os.makedirs(os.path.join(stage, "examples"))

    shutil.copy2(binary, os.path.join(stage, BINARY_NAME))
    for fn in ["README.md", "README.zh-CN.md", "QUICKSTART.md", "CHANGELOG.md", "LICENSE", "CONTRIBUTING.md"]:
        src = os.path.join(ROOT, fn)
        if os.path.exists(src):
            shutil.copy2(src, os.path.join(stage, fn))
    docs_dir = os.path.join(ROOT, "docs")
    if os.path.isdir(docs_dir):
        os.makedirs(os.path.join(stage, "docs"), exist_ok=True)
        for fn in sorted(os.listdir(docs_dir)):
            if fn.lower().endswith(".svg"):
                shutil.copy2(os.path.join(docs_dir, fn), os.path.join(stage, "docs", fn))
    shutil.copy2(os.path.join(ROOT, "scripts", "verify_release.py"), os.path.join(stage, "verify.py"))
    ex_dir = os.path.join(ROOT, "examples")
    for fn in sorted(os.listdir(ex_dir)):
        if fn.lower().endswith((".chigui", ".sculta")):
            shutil.copy2(os.path.join(ex_dir, fn), os.path.join(stage, "examples", fn))

    # Path hygiene: no machine-specific absolute paths in packaged text files.
    text_ext = {".md", ".txt", ".py", ".chigui", ".json", ".toml"}
    abs_re = re.compile(r"(?<![A-Za-z0-9])(?:[A-Za-z]:" + r"[\\/]|file:" + "///|/" + "Users/|/" + "home/)")
    for dp, _, fns in os.walk(stage):
        for fn in fns:
            if os.path.splitext(fn)[1].lower() not in text_ext:
                continue
            p = os.path.join(dp, fn)
            for ln, line in enumerate(open(p, encoding="utf-8", errors="replace").read().splitlines(), 1):
                if abs_re.search(line):
                    raise SystemExit(f"absolute path leaked into package: {os.path.relpath(p, stage)}:{ln}")

    sums = []
    for dp, _, fns in os.walk(stage):
        for fn in sorted(fns):
            p = os.path.join(dp, fn)
            rel = os.path.relpath(p, stage).replace(os.sep, "/")
            if rel != "SHA256SUMS.txt":
                sums.append((rel, sha256_file(p)))
    sums.sort()
    with open(os.path.join(stage, "SHA256SUMS.txt"), "w", encoding="utf-8", newline="\n") as f:
        for rel, digest in sums:
            f.write(f"{digest}  {rel}\n")

    entries = []
    for dp, _, fns in os.walk(stage):
        for fn in fns:
            p = os.path.join(dp, fn)
            entries.append((os.path.relpath(p, stage).replace(os.sep, "/"), p))
    entries.sort()
    if os.path.exists(zip_path):
        os.remove(zip_path)
    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
        for rel, p in entries:
            zi = zipfile.ZipInfo(filename="chigui/" + rel, date_time=FIXED_ZIP_TIME)
            zi.compress_type = zipfile.ZIP_DEFLATED
            zi.external_attr = 0o644 << 16
            with open(p, "rb") as f:
                zf.writestr(zi, f.read())

    if not args.skip_verify:
        env = os.environ.copy()
        env["CHIGUI_BIN"] = os.path.join(stage, BINARY_NAME)
        r = subprocess.run([sys.executable, "verify.py"], cwd=stage, env=env, capture_output=True, text=True, encoding="utf-8", errors="replace")
        print(r.stdout.rstrip())
        if r.stderr.strip():
            print(r.stderr.strip())
        if r.returncode != 0:
            raise SystemExit("packaged verify.py failed")

    print(f"artifact: {os.path.relpath(zip_path, ROOT)} ({os.path.getsize(zip_path)} bytes)")
    print(f"sha256:   {sha256_file(zip_path)}")


if __name__ == "__main__":
    main()