#!/usr/bin/env python3
"""发布包开箱自检（纯标准库，只读写当前发布目录与系统临时目录）。

用法：在解压后的发布包目录执行 `python verify.py`，
或用环境变量 CHIGUI_BIN 指定要验证的 chigui 可执行文件。
"""

import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
# When run from the source tree the script lives in scripts/; in a release zip
# it is copied next to the binary at the package root.
ROOT = os.path.dirname(HERE) if os.path.basename(HERE).lower() == "scripts" else HERE
_bin = os.environ.get("CHIGUI_BIN") or os.path.join(ROOT, "chigui.exe")
EXE = _bin if os.path.isabs(_bin) else os.path.abspath(_bin)
PASS = []
FAIL = []


def check(name, cond, detail=""):
    if cond:
        PASS.append(name)
        print(f"  PASS  {name}" + (f"  ({detail})" if detail else ""))
    else:
        FAIL.append(f"{name}: {detail}")
        print(f"  FAIL  {name}  {detail}")


def run(args, cwd=ROOT):
    return subprocess.run(
        [EXE] + args, cwd=cwd, capture_output=True, text=True,
        encoding="utf-8", errors="replace", timeout=120,
    )


def sha256(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()


def main():
    print(f"chigui release verification: {EXE}")
    if not os.path.exists(EXE):
        print(f"  FAIL  chigui executable not found: {EXE}")
        return 1
    with tempfile.TemporaryDirectory(prefix="chigui_verify_") as tmp:
        # 1. version / help / spec
        p = run(["version"])
        ver = p.stdout.strip()
        check("version", p.returncode == 0 and ver.startswith("chigui "), ver)
        p = run(["help"])
        check("help", p.returncode == 0 and "USAGE:" in p.stdout and "SHEET SCALE:" in p.stdout)
        p = run(["spec"])
        try:
            spec = json.loads(p.stdout)
        except Exception:
            spec = {}
        check("spec version matches binary", p.returncode == 0 and spec.get("version") == ver.split()[-1], str(spec.get("version")))

        # 2. pure-2D plate example: DXF + SVG + JSON
        out_dxf = os.path.join(tmp, "plate.dxf")
        out_svg = os.path.join(tmp, "plate.svg")
        out_json = os.path.join(tmp, "plate.json")
        p = run(["eval", os.path.join("examples", "plate.chigui"),
                 "--out", out_dxf, "--svg", out_svg, "--json", out_json])
        check("plate eval exit 0", p.returncode == 0, (p.stderr or p.stdout).strip()[:160])
        if p.returncode == 0:
            dxf = open(out_dxf, encoding="utf-8", errors="replace").read() if os.path.exists(out_dxf) else ""
            svg = open(out_svg, encoding="utf-8").read() if os.path.exists(out_svg) else ""
            try:
                summ = json.load(open(out_json, encoding="utf-8"))
            except Exception:
                summ = {}
            check("plate DXF R2010 + mm + DIMENSION",
                  os.path.exists(out_dxf) and "AC1024" in dxf and "DIMENSION" in dxf and "$INSUNITS" in dxf)
            check("plate SVG sheet + title block",
                  os.path.exists(out_svg) and "<svg" in svg and "安装底板" in svg and "CG-PLATE-001" in svg)
            check("plate JSON summary", isinstance(summ, dict) and summ.get("count", 0) > 0, str(summ.get("count")))

            # determinism: second run byte-identical
            h1 = sha256(out_dxf), sha256(out_svg)
            p2 = run(["eval", os.path.join("examples", "plate.chigui"),
                      "--out", out_dxf, "--svg", out_svg, "--quiet"])
            h2 = sha256(out_dxf), sha256(out_svg)
            check("deterministic output", p2.returncode == 0 and h1 == h2)

        # 3. bearing 2D example lints clean
        p = run(["check", os.path.join("examples", "bearing_6208.chigui"), "--json"])
        try:
            chk = json.loads(p.stdout)
        except Exception:
            chk = {}
        check("bearing_6208.chigui check ok", p.returncode == 0 and chk.get("valid") is True and not chk.get("warnings"), str(chk.get("warnings"))[:120])

        # 4. strict rollback: assertion failure leaves no files
        bad = os.path.join(tmp, "bad.chigui")
        open(bad, "w", encoding="utf-8").write(
            "layer OUT\nP = rect (0,0) 40 20 layer=OUT\ndim_h (0,0) (40,0) expect=50\n"
        )
        bad_dxf = os.path.join(tmp, "bad.dxf")
        bad_svg = os.path.join(tmp, "bad.svg")
        p = run(["eval", bad, "--out", bad_dxf, "--svg", bad_svg])
        check("assert/dim failure exits 3 and writes nothing",
              p.returncode == 3 and not os.path.exists(bad_dxf) and not os.path.exists(bad_svg), f"rc={p.returncode}")

        # 5. optional Sculta bridge smoke test when sculta CLI is installed
        model = os.path.join(ROOT, "examples", "bearing_6208.sculta")
        sculta_bin = os.environ.get("SCULTA_BIN") or shutil.which("sculta")
        if sculta_bin and os.path.exists(model):
            sdxf = os.path.join(tmp, "b3d.dxf")
            ssvg = os.path.join(tmp, "b3d.svg")
            p = run(["sculta", model, "--sheet", "A4", "--views", "front,right,top",
                     "--bbox-dims", "--dxf", sdxf, "--svg", ssvg])
            svg = open(ssvg, encoding="utf-8").read() if os.path.exists(ssvg) else ""
            check("sculta bridge (bearing_6208.sculta -> 1:2 sheet)",
                  p.returncode == 0 and "warning:" not in p.stderr and ">1:2<" in svg,
                  (p.stderr or "").strip()[:160])
        else:
            print("  SKIP  sculta CLI not found (optional 3D -> 2D bridge check)")

    print(f"\npassed: {len(PASS)}   failed: {len(FAIL)}")
    for f in FAIL:
        print("  FAILED:", f)
    return 1 if FAIL else 0


if __name__ == "__main__":
    sys.exit(main())