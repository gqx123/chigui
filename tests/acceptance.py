"""尺规 Chigui 验收脚本（黑盒，针对已构建的 chigui 可执行文件）。

用法（在项目根目录）：
    python tests/acceptance.py            # 默认用 target/release/chigui.exe，没有则用 debug

检查项：
  1. examples/plate.chigui  eval → DXF/SVG，ezdxf 审计 0 错误，标注实测值正确
  2. examples/flange.chigui Sculta 3D 配套出图（project() 脚本路径），审计 0 错误
  3. Sculta 桥接一致性：截面 DXF 环数/面积 与 `sculta eval --json` 的 sections 一致
  4. 失败回滚：断言失败 → 退出码 3、不产生任何输出文件；语法错误退出码 1；用法错误退出码 2
  5. 确定性：同一脚本两次运行 DXF/SVG 字节完全一致
  6. 性能：10,000 图元 解析+校验+DXF+SVG < 200 ms
  7. MCP：initialize / tools/list / tools/call（eval / export / tx / sculta）；mcp --root 工作区限制
  8. 限值：超长文本 → code=limit
  9. 仓库卫生：源码/文档/示例/测试中不得出现本机绝对路径（使用相对路径或环境变量）
 10. CLI 成品：版本/spec 一致、--help、sculta --sheet 自动比例
"""

import hashlib
import json
import math
import os
import subprocess
import sys
import tempfile
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SCULTA_EXAMPLE = os.path.normpath(
    os.path.join(ROOT, "..", "sculta", "examples", "quickstart", "flange.sculta")
)
EXE = os.environ.get("CHIGUI_BIN") or os.path.join(
    ROOT, "target", "release", "chigui.exe"
)
if not os.path.exists(EXE):
    EXE = os.path.join(ROOT, "target", "debug", "chigui.exe")

FAILS = []
PASSES = []


def check(name, cond, detail=""):
    if cond:
        PASSES.append(name)
        print(f"  PASS  {name}" + (f"  ({detail})" if detail else ""))
    else:
        FAILS.append(f"{name}: {detail}")
        print(f"  FAIL  {name}  {detail}")


def run(args, **kw):
    return subprocess.run(
        [EXE] + args, capture_output=True, text=True, encoding="utf-8", errors="replace", **kw
    )


def sha(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()


def audit_dxf(path):
    """Return (errors, fixes, msp) using ezdxf; skips if ezdxf unavailable."""
    try:
        import ezdxf
    except Exception as e:  # pragma: no cover
        print("  SKIP  ezdxf not installed:", e)
        return None
    doc = ezdxf.readfile(path)
    auditor = doc.audit()
    msp = doc.modelspace()
    return len(auditor.errors), len(auditor.fixes), msp


def dxf_dim_values(msp):
    vals = []
    for e in msp.query("DIMENSION"):
        vals.append(round(float(e.get_measurement()), 3))
    return vals


def poly_area(pts):
    s = 0.0
    n = len(pts)
    for i in range(n):
        x1, y1 = pts[i]
        x2, y2 = pts[(i + 1) % n]
        s += x1 * y2 - x2 * y1
    return s * 0.5


def main():
    print(f"chigui: {EXE}")
    tmp = tempfile.mkdtemp(prefix="chigui_acc_")

    # ---------------------------------------------------------------- 1. plate
    print("[1] examples/plate.chigui")
    dxf = os.path.join(tmp, "plate.dxf")
    svg = os.path.join(tmp, "plate.svg")
    p = run(["eval", os.path.join(ROOT, "examples", "plate.chigui"), "--out", dxf, "--svg", svg])
    check("plate eval exit 0", p.returncode == 0, p.stderr.strip())
    if p.returncode == 0:
        res = audit_dxf(dxf)
        if res:
            errs, fixes, msp = res
            check("plate dxf audit 0 errors/0 fixes", errs == 0 and fixes == 0, f"{errs}/{fixes}")
            check("plate dxf AC1024 + mm", msp.doc.dxfversion == "AC1024" and msp.doc.header.get("$INSUNITS") == 4)
            dims = dxf_dim_values(msp)
            for want in (120.0, 70.0, 90.0, 40.0, 8.0, 30.0, 45.0, 45.0, 10.0):
                check(f"plate dim {want}", want in dims, f"dims={dims}")
            radials = [
                e for e in msp.query("DIMENSION")
                if int(e.dxf.dimtype) in (163, 164)
            ]
            check("plate hole dims are callouts (leader flag 128)", len(radials) == 2,
                  str([(e.dxf.dimtype, e.dxf.text) for e in radials]))
            dim_texts = [e.dxf.text for e in msp.query("DIMENSION")]
            check("plate callout texts kept", "4×Φ8" in dim_texts and "Φ30 H7" in dim_texts, str(dim_texts))
            check("plate blocks include CM", "CM" in [b.name for b in msp.doc.blocks])
            check("plate layers", {"OUTLINE", "CENTER", "DIM", "TEXT", "HATCH"} <= {l.dxf.name for l in msp.doc.layers})
            check("plate hatch count 2", len(msp.query("HATCH")) == 2)
        s = open(svg, encoding="utf-8").read()
        check("plate svg has title block", "安装底板" in s and "CG-PLATE-001" in s and "<svg" in s)
        check("plate svg centered dim text", 'text-anchor="middle"' in s and "4×Φ8" in s and "Φ30 H7" in s)

    # --------------------------------------------------------------- 2. flange
    print("[2] examples/flange.chigui (Sculta 3D -> 2D)")
    fdxf = os.path.join(tmp, "flange.dxf")
    fsvg = os.path.join(tmp, "flange.svg")
    p = run(
        ["eval", os.path.join(ROOT, "examples", "flange.chigui"), "--out", fdxf, "--svg", fsvg],
        cwd=ROOT,
    )
    check("flange.chigui eval exit 0", p.returncode == 0, (p.stderr or p.stdout).strip()[:300])
    if p.returncode == 0:
        check("flange fits A4 1:50 (no fit warning)", "exceeds the A4" not in p.stderr, p.stderr.strip()[:200])
        res = audit_dxf(fdxf)
        if res:
            errs, fixes, msp = res
            check("flange dxf audit 0 errors/0 fixes", errs == 0 and fixes == 0, f"{errs}/{fixes}")
            dims = dxf_dim_values(msp)
            for want in (4000.0, 2000.0, 400.0, 500.0, 1000.0):
                check(f"flange dim {want}", want in dims, f"dims={dims}")
            radials = [
                e for e in msp.query("DIMENSION")
                if (int(e.dxf.dimtype) & 7) in (3, 4)
            ]
            check("flange radial dims grouped to 2 (Φ1000 + 4×Φ500)", len(radials) == 2,
                  str([(e.dxf.dimtype, e.dxf.text) for e in radials]))
            check(
                "flange callouts 4×Φ500 and Φ1000 both routed outside",
                all(int(e.dxf.dimtype) == 163 for e in radials)
                and {e.dxf.text for e in radials} == {"4×Φ500", "Φ1000"},
                str([(e.dxf.dimtype, e.dxf.text) for e in radials]),
            )
            layers = {l.dxf.name for l in msp.doc.layers}
            check(
                "flange layers VIEW_*/SECTION_Z0/HATCH/DIM/TEXT",
                {"VIEW_FRONT", "VIEW_TOP", "VIEW_RIGHT", "SECTION_Z0", "HATCH", "DIM", "TEXT"} <= layers,
                str(sorted(layers)),
            )
            check("flange circles restored in TOP view", len(list(msp.query('CIRCLE[layer=="VIEW_TOP"]'))) == 5)
            check("flange section hatch", len(list(msp.query('HATCH[layer=="HATCH"]'))) == 1)
            s = open(fsvg, encoding="utf-8").read()
            check("flange svg sheet title", "法兰盘 FLANGE" in s and "CG-FLG-050" in s and "1:50" in s)
            check("flange svg grouped callout", "4×Φ500" in s and "Φ1000" in s)
            check("flange svg has no noisy decimals in callout", "Φ500.000" not in s and "Φ1000.000" not in s)

    # ------------------------------------------- 3. Sculta bridge consistency
    print("[3] Sculta bridge consistency (section DXF vs sculta eval --json)")
    sculta = os.environ.get("SCULTA_BIN") or "sculta"
    try:
        j = subprocess.run(
            [sculta, "eval", "--json", SCULTA_EXAMPLE],
            capture_output=True, text=True, encoding="utf-8", timeout=60,
        )
        if j.returncode == 0:
            data = json.loads(j.stdout)
            sec = data["sections"][0]
            exp_loops = sec["loops"]
            exp_area_mm2 = sec["area"] * 1e6  # sculta geometry is in metres
            if res:
                loops = list(msp.query('LWPOLYLINE[layer=="SECTION_Z0"]'))
                pts_list = [[(x, y) for x, y, *_ in e.get_points("xy")] for e in loops]
                area = sum(poly_area(p) for p in pts_list)
                check("section loop count matches sculta", len(loops) == exp_loops, f"{len(loops)} vs {exp_loops}")
                check(
                    "section signed area matches sculta",
                    abs(abs(area) - exp_area_mm2) < exp_area_mm2 * 1e-3,
                    f"{area:.1f} vs {exp_area_mm2:.1f} mm^2",
                )
            # section z=0 is below the flange (thickness 0.4 m centered at z=0 -> spans -0.2..0.2)
            sec2 = os.path.join(tmp, "flange_sec.dxf")
            p = run(["sculta", SCULTA_EXAMPLE, "--sections", "0", "--dxf", sec2])
            check("chigui sculta --sections 0 exit 0", p.returncode == 0, p.stderr.strip())
            if p.returncode == 0 and os.path.exists(sec2):
                r2 = audit_dxf(sec2)
                if r2:
                    check("section-only dxf audit 0 errors", r2[0] == 0 and r2[1] == 0, f"{r2[0]}/{r2[1]}")
        else:
            print("  SKIP  sculta CLI unavailable:", j.stderr.strip()[:120])
    except FileNotFoundError:
        print("  SKIP  sculta CLI not found in PATH (set SCULTA_BIN)")
    except Exception as e:
        check("sculta bridge consistency", False, repr(e))

    # ------------------------------------------------ 4. rollback + exit codes
    print("[4] rollback & exit codes")
    bad = os.path.join(tmp, "bad.chigui")
    open(bad, "w", encoding="utf-8").write(
        'layer OUT\nP = rect (0,0) 40 20 layer=OUT\ndim_h (0,0) (40,0) expect=50\nassert area P 800\n'
    )
    out_dxf = os.path.join(tmp, "should_not_exist.dxf")
    out_svg = os.path.join(tmp, "should_not_exist.svg")
    p = run(["eval", bad, "--out", out_dxf, "--svg", out_svg])
    check("assert/dim failure exit code 3", p.returncode == 3, f"rc={p.returncode} err={p.stderr.strip()[:160]}")
    check("rollback writes nothing", not os.path.exists(out_dxf) and not os.path.exists(out_svg))
    check("dim_mismatch reported", "dim_mismatch" in p.stderr or "assert" in p.stderr, p.stderr.strip()[:160])

    syn = os.path.join(tmp, "syn.chigui")
    open(syn, "w", encoding="utf-8").write("rect (0,0)\n")
    p = run(["eval", syn])
    check("syntax error exit code 1", p.returncode == 1, f"rc={p.returncode}")

    p = run(["eval", os.path.join(tmp, "missing_file.chigui")])
    check("missing input file exit code 1", p.returncode == 1, f"rc={p.returncode}")

    p = run(["eval"])
    check("usage error exit code 2", p.returncode == 2, f"rc={p.returncode}")
    p = run(["definitely-not-a-command"])
    check("unknown command exit code 2", p.returncode == 2, f"rc={p.returncode}")

    # lint / check
    p = run(["check", os.path.join(ROOT, "examples", "plate.chigui"), "--json"])
    check("check --json valid", p.returncode == 0 and '"valid":true' in p.stdout, p.stderr.strip()[:120])

    # ------------------------------------------------------------ 5. determinism
    print("[5] determinism")
    plate = os.path.join(ROOT, "examples", "plate.chigui")
    h = []
    for k in range(2):
        d = os.path.join(tmp, f"det{k}.dxf")
        s = os.path.join(tmp, f"det{k}.svg")
        p = run(["eval", plate, "--out", d, "--svg", s])
        assert p.returncode == 0, p.stderr
        h.append((sha(d), sha(s)))
    check("dxf/svg byte-identical across runs", h[0] == h[1])

    # ------------------------------------------------------------ 6. performance
    print("[6] performance (10,000 entities)")
    lines = ["units mm", "layer A", "layer B"]
    for i in range(4000):
        lines.append(f"line ({i},{i}) ({i+10},{i+5}) layer=A")
    for i in range(3000):
        lines.append(f"circle ({i},{i}) 4 layer=B")
    for i in range(2000):
        lines.append(f"arc ({i},{i}) 6 0 180 layer=B")
    for i in range(1000):
        lines.append(f"poly ({i},0) ({i+5},0) ({i+5},5) ({i},5) closed=true layer=A")
    perf = os.path.join(tmp, "perf.chigui")
    open(perf, "w", encoding="utf-8").write("\n".join(lines) + "\n")
    times = []
    for k in range(3):
        t0 = time.perf_counter()
        p = run(["eval", perf, "--out", os.path.join(tmp, f"perf{k}.dxf"), "--svg", os.path.join(tmp, f"perf{k}.svg"), "--quiet"])
        times.append((time.perf_counter() - t0) * 1000)
        assert p.returncode == 0, p.stderr
    best = min(times)
    check("10k entities eval+dxf+svg < 200 ms", best < 200.0, f"min={best:.1f} ms of {[round(t,1) for t in times]}")

    # --------------------------------------------------------------------- 7. MCP
    print("[7] MCP server (stdio)")
    mcp_script = os.path.join(tmp, "mcp_src.chigui")
    open(mcp_script, "w", encoding="utf-8").write(
        'layer OUT color=#000000\nP = rect (0,0) 40 20 layer=OUT\nD = dim_h (0,0) (40,0) offset=-8 expect=40\nassert area P 800\necho "done"\n'
    )
    export_dxf = os.path.join(tmp, "mcp_export.dxf").replace("\\", "/")
    msgs = [
        {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": {"name": "acc", "version": "1"}}},
        {"jsonrpc": "2.0", "method": "notifications/initialized"},
        {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
        {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "chigui_eval", "arguments": {"script": 'layer OUT\nP = rect (0,0) 40 20 layer=OUT\nD = dim_h (0,0) (40,0) offset=-8 expect=40\nassert area P 800\necho "done"'}}},
        {"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "chigui_export", "arguments": {"file": mcp_script, "format": "dxf", "out": export_dxf}}},
        {"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "chigui_tx", "arguments": {"file": mcp_script, "ops": ["circle (20,10) 3 layer=OUT", "erase D"]}}},
        {"jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": {"name": "chigui_sculta", "arguments": {"input": SCULTA_EXAMPLE, "views": "top", "format": "json"}}},
        {"jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": {"name": "chigui_eval", "arguments": {"script": "assert eq 1 2"}}},
    ]
    inp = "\n".join(json.dumps(m) for m in msgs) + "\n"
    p = subprocess.run([EXE, "mcp"], input=inp, capture_output=True, text=True, encoding="utf-8", timeout=60)
    resp = {}
    for line in p.stdout.splitlines():
        try:
            r = json.loads(line)
            resp[r.get("id")] = r
        except Exception:
            pass
    check("mcp initialize", resp.get(1, {}).get("result", {}).get("serverInfo", {}).get("name") == "chigui")
    tools = [t["name"] for t in resp.get(2, {}).get("result", {}).get("tools", [])]
    check("mcp tools/list 5 tools", tools == ["chigui_eval", "chigui_inspect", "chigui_export", "chigui_tx", "chigui_sculta"], str(tools))
    r3 = resp.get(3, {}).get("result", {})
    check("mcp chigui_eval ok", r3.get("isError") is False and '"count":2' in r3.get("content", [{}])[0].get("text", ""), str(r3)[:200])
    r4 = resp.get(4, {}).get("result", {})
    check("mcp chigui_export writes dxf", r4.get("isError") is False and os.path.exists(export_dxf), str(r4)[:160])
    r5 = resp.get(5, {}).get("result", {})
    tx_ok = r5.get("isError") is False and "circle (20,10) 3" in r5.get("content", [{}])[0].get("text", "")
    check("mcp chigui_tx returns updated script", tx_ok, str(r5)[:160])
    r6 = resp.get(6, {}).get("result", {})
    check("mcp chigui_sculta json", r6.get("isError") is False and "VIEW_TOP" in r6.get("content", [{}])[0].get("text", ""), str(r6)[:160])
    r7 = resp.get(7, {}).get("result", {})
    check("mcp failed script reports isError", r7.get("isError") is True, str(r7)[:160])

    # MCP --root workspace confinement
    root_dir = os.path.join(tmp, "mcp_root")
    os.makedirs(root_dir, exist_ok=True)
    root_msgs = [
        {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "chigui_eval", "arguments": {"script": "line (0,0) (10,0)", "format": "svg", "out": "ok.svg"}}},
        {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "chigui_eval", "arguments": {"script": "line (0,0) (10,0)", "format": "svg", "out": "../escape.svg"}}},
        {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "chigui_inspect", "arguments": {"file": mcp_script.replace("\\", "/")}}},
    ]
    p = subprocess.run(
        [EXE, "mcp", "--root", root_dir],
        input="\n".join(json.dumps(m) for m in root_msgs) + "\n",
        capture_output=True, text=True, encoding="utf-8", timeout=60,
    )
    rresp = {}
    for line in p.stdout.splitlines():
        try:
            r = json.loads(line)
            rresp[r.get("id")] = r
        except Exception:
            pass
    check("mcp --root allows relative output inside root",
          rresp.get(1, {}).get("result", {}).get("isError") is False and os.path.exists(os.path.join(root_dir, "ok.svg")))
    check("mcp --root blocks ../ escape write",
          rresp.get(2, {}).get("result", {}).get("isError") is True and "outside" in str(rresp.get(2)) and not os.path.exists(os.path.join(tmp, "escape.svg")))
    check("mcp --root blocks read outside root",
          rresp.get(3, {}).get("result", {}).get("isError") is True and "outside" in str(rresp.get(3)))
    p = subprocess.run([EXE, "mcp", "--root", os.path.join(tmp, "no_such_root")], input="", capture_output=True, text=True, encoding="utf-8", timeout=30)
    check("mcp invalid --root exits 2", p.returncode == 2, p.stderr.strip()[:120])

    # ------------------------------------------------------------------ 8. limits
    print("[8] limits")
    lim = os.path.join(tmp, "lim.chigui")
    open(lim, "w", encoding="utf-8").write('text "' + "字" * 300 + '" at=(0,0)\n')
    p = run(["eval", lim])
    check("text > 256 chars -> limit", p.returncode == 1 and "[limit]" in p.stderr, p.stderr.strip()[:120])

    # ------------------------------------------------- 9. no machine-specific paths
    print("[9] source tree hygiene (no machine-specific absolute paths)")
    import re
    # Built from pieces so this file never matches itself; the lookbehind keeps
    # URL schemes ("http://") and escape sequences ("\n") from looking like drives.
    abs_re = re.compile(
        r"(?<![A-Za-z0-9])(?:[A-Za-z]:" + r"[\\/]|file:" + "///|/" + "Users/|/" + "home/)"
    )
    skip_dirs = {"target", ".git", ".tmp", "__pycache__"}
    text_ext = {".md", ".rs", ".toml", ".chigui", ".py", ".txt", ".json", ".yml", ".yaml"}
    hits = []
    for dirpath, dirnames, filenames in os.walk(ROOT):
        dirnames[:] = [d for d in dirnames if d not in skip_dirs]
        for fn in sorted(filenames):
            ext = os.path.splitext(fn)[1].lower()
            if ext not in text_ext:
                continue
            fp = os.path.join(dirpath, fn)
            try:
                body = open(fp, encoding="utf-8").read()
            except Exception:
                continue
            for ln, line in enumerate(body.splitlines(), 1):
                if abs_re.search(line):
                    hits.append(f"{os.path.relpath(fp, ROOT)}:{ln}: {line.strip()[:90]}")
    check("no local absolute paths in project files", not hits, "; ".join(hits[:4]))

    # ------------------------------------------------------- 10. CLI release polish
    print("[10] CLI release polish (version / help / auto sheet scale)")
    pv = run(["version"])
    ver = pv.stdout.strip()
    check("version is chigui 1.0.0", pv.returncode == 0 and ver == "chigui 1.0.0", ver)
    ps = run(["spec"])
    try:
        sp = json.loads(ps.stdout)
    except Exception:
        sp = {}
    check("spec version matches binary", ps.returncode == 0 and sp.get("version") == ver.split()[-1], str(sp.get("version")))
    ph = run(["help"])
    check("help documents mcp --root", ph.returncode == 0 and "--root DIR" in ph.stdout)
    sculta = os.environ.get("SCULTA_BIN") or "sculta"
    bearing_model = os.path.join(ROOT, "examples", "bearing_6208.sculta")
    auto_svg = os.path.join(tmp, "bearing_auto.svg")
    auto_dxf = os.path.join(tmp, "bearing_auto.dxf")
    try:
        pa = subprocess.run(
            [EXE, "sculta", bearing_model, "--sheet", "A4", "--views", "front,right,top",
             "--bbox-dims", "--dxf", auto_dxf, "--svg", auto_svg],
            capture_output=True, text=True, encoding="utf-8", timeout=90,
        )
        if pa.returncode == 0 and os.path.exists(auto_svg):
            body = open(auto_svg, encoding="utf-8").read()
            check("sculta --sheet auto-scales to fit (no warning)", "warning:" not in pa.stderr and ">1:2<" in body, (pa.stderr or body[:60]).strip()[:160])
            if os.path.exists(auto_dxf):
                res = audit_dxf(auto_dxf)
                if res:
                    check("auto-scaled bearing dxf audit 0/0", res[0] == 0 and res[1] == 0, f"{res[0]}/{res[1]}")
        else:
            check("sculta --sheet auto-scale command succeeds", False, (pa.stderr or pa.stdout).strip()[:200])
    except FileNotFoundError:
        print("  SKIP  sculta CLI unavailable for auto sheet scale check")
    except Exception as e:
        check("sculta --sheet auto-scale command succeeds", False, repr(e))

    # ----------------------------------------------------------------- summary
    print("\n================ SUMMARY ================")
    print(f"passed: {len(PASSES)}   failed: {len(FAILS)}")
    for f in FAILS:
        print("  FAILED:", f)
    return 1 if FAILS else 0


if __name__ == "__main__":
    sys.exit(main())