#!/usr/bin/env python3
"""打包 Chigui CLI 正式发布版（只写入本仓库的 dist/ 目录）。

用法（仓库根目录）：
    python scripts/package.py [--skip-build]

产物：
    dist/chigui/      展开目录（exe、文档、示例、verify.py、SHA256SUMS.txt）
    dist/chigui.zip   同名压缩包（确定性时间戳，可直接分发；版本号以 `chigui version` 为准）

打包后会：
  1. 扫描包内文本文件，禁止出现本机绝对路径；
  2. 在包目录运行 `python verify.py` 做开箱自检。
"""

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
TEXT_EXT = {".md", ".txt", ".py", ".chigui", ".json", ".toml"}


def read_version():
    body = open(os.path.join(ROOT, "Cargo.toml"), encoding="utf-8").read()
    m = re.search(r'(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"', body)
    if not m:
        raise SystemExit("cannot find workspace.package version in Cargo.toml")
    return m.group(1)


def copy_tree_files():
    """Return list of (src absolute, dest relative path in package)."""
    items = [
        (os.path.join(ROOT, "target", "release", "chigui.exe"), "chigui.exe"),
        (os.path.join(ROOT, "README.md"), "README.md"),
        (os.path.join(ROOT, "README.zh-CN.md"), "README.zh-CN.md"),
        (os.path.join(ROOT, "QUICKSTART.md"), "QUICKSTART.md"),
        (os.path.join(ROOT, "CHANGELOG.md"), "CHANGELOG.md"),
        (os.path.join(ROOT, "LICENSE"), "LICENSE"),
        (os.path.join(ROOT, "scripts", "verify_release.py"), "verify.py"),
    ]
    docs_dir = os.path.join(ROOT, "docs")
    if os.path.isdir(docs_dir):
        for fn in sorted(os.listdir(docs_dir)):
            if fn.lower().endswith(".svg"):
                items.append((os.path.join(docs_dir, fn), os.path.join("docs", fn)))
    ex_dir = os.path.join(ROOT, "examples")
    for fn in sorted(os.listdir(ex_dir)):
        if fn.lower().endswith((".chigui", ".sculta")):
            items.append((os.path.join(ex_dir, fn), os.path.join("examples", fn)))
    return items


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main():
    skip_build = "--skip-build" in sys.argv
    version = read_version()
    name = "chigui"
    stage = os.path.join(DIST, name)
    zip_path = os.path.join(DIST, name + ".zip")
    exe = os.path.join(ROOT, "target", "release", "chigui.exe")

    if not skip_build:
        env = os.environ.copy()
        cargo_bin = os.path.join(os.environ.get("USERPROFILE", ""), ".cargo", "bin")
        if os.path.isdir(cargo_bin) and cargo_bin.lower() not in env.get("PATH", "").lower():
            env["PATH"] = cargo_bin + os.pathsep + env.get("PATH", "")
        print("building release...")
        r = subprocess.run(["cargo", "build", "--release", "--workspace"], cwd=ROOT, env=env)
        if r.returncode != 0:
            raise SystemExit("cargo build failed")
    if not os.path.exists(exe):
        raise SystemExit(f"missing release binary: {exe}")

    ver_run = subprocess.run([exe, "version"], capture_output=True, text=True, encoding="utf-8")
    if ver_run.stdout.strip() != f"chigui {version}":
        raise SystemExit(f"binary version mismatch: {ver_run.stdout.strip()!r} vs cargo {version!r}")

    os.makedirs(DIST, exist_ok=True)
    if os.path.isdir(stage):
        shutil.rmtree(stage)
    os.makedirs(stage)

    items = copy_tree_files()
    for src, rel in items:
        dst = os.path.join(stage, rel)
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        shutil.copy2(src, dst)

    # Install hygiene check: no machine-specific absolute paths in packaged text files.
    abs_re = re.compile(r"(?<![A-Za-z0-9])(?:[A-Za-z]:" + r"[\\/]|file:" + "///|/" + "Users/|/" + "home/)")
    hits = []
    for dp, _, fns in os.walk(stage):
        for fn in sorted(fns):
            if os.path.splitext(fn)[1].lower() not in TEXT_EXT:
                continue
            p = os.path.join(dp, fn)
            for ln, line in enumerate(open(p, encoding="utf-8", errors="replace").read().splitlines(), 1):
                if abs_re.search(line):
                    hits.append(f"{os.path.relpath(p, stage)}:{ln}")
    if hits:
        raise SystemExit("absolute path leaked into package: " + ", ".join(hits[:6]))

    # SHA256SUMS for staged files (sorted, forward slashes).
    sums = []
    for dp, _, fns in os.walk(stage):
        for fn in sorted(fns):
            p = os.path.join(dp, fn)
            rel = os.path.relpath(p, stage).replace(os.sep, "/")
            if rel == "SHA256SUMS.txt":
                continue
            sums.append((rel, sha256_file(p)))
    sums.sort()
    with open(os.path.join(stage, "SHA256SUMS.txt"), "w", encoding="utf-8", newline="\n") as f:
        for rel, digest in sums:
            f.write(f"{digest}  {rel}\n")

    # Deterministic zip (fixed timestamps, sorted entries).
    if os.path.exists(zip_path):
        os.remove(zip_path)
    entries = []
    for dp, _, fns in os.walk(stage):
        for fn in fns:
            p = os.path.join(dp, fn)
            rel = os.path.relpath(p, stage).replace(os.sep, "/")
            entries.append((rel, p))
    entries.sort()
    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
        for rel, p in entries:
            zi = zipfile.ZipInfo(filename=name + "/" + rel, date_time=FIXED_ZIP_TIME)
            zi.compress_type = zipfile.ZIP_DEFLATED
            zi.external_attr = 0o644 << 16
            with open(p, "rb") as f:
                zf.writestr(zi, f.read())

    # Release self-check inside the staged package.
    print("running packaged verify.py ...")
    vr = subprocess.run([sys.executable, "verify.py"], cwd=stage, capture_output=True, text=True, encoding="utf-8", errors="replace")
    print(vr.stdout.rstrip())
    if vr.stderr.strip():
        print(vr.stderr.strip())
    if vr.returncode != 0:
        raise SystemExit("packaged verify.py failed")

    print("\npackage summary:")
    print(f"  version : {version}")
    print(f"  folder  : {os.path.relpath(stage, ROOT)}")
    print(f"  zip     : {os.path.relpath(zip_path, ROOT)}  ({os.path.getsize(zip_path)} bytes)")
    print(f"  files   : {len(entries)}")
    print(f"  exe     : {os.path.getsize(os.path.join(stage, 'chigui.exe'))} bytes")
    print(f"  zip sha : {sha256_file(zip_path)}")


if __name__ == "__main__":
    main()