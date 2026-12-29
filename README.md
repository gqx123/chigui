# 尺规 Chigui

**Deterministic 2D precise-dimension drawing engine — script in, verified engineering drawings out.**

<p align="center">
  <a href="https://github.com/gqx123/chigui/actions/workflows/ci.yml"><img src="https://github.com/gqx123/chigui/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-3b82f6?style=flat-square" alt="Apache-2.0"></a>
  <img src="https://img.shields.io/badge/Rust-2021-orange?style=flat-square&logo=rust&logoColor=white" alt="Rust 2021">
  <img src="https://img.shields.io/badge/tests-28%20unit%20%C2%B7%2067%20acceptance-10b981?style=flat-square" alt="Tests">
  <img src="https://img.shields.io/badge/binary-0.76%20MB-6366f1?style=flat-square" alt="0.76 MB">
  <img src="https://img.shields.io/badge/MCP-ready-0ea5e9?style=flat-square" alt="MCP ready">
  <img src="https://img.shields.io/badge/version-1.0.0-0f172a?style=flat-square" alt="1.0.0">
</p>

<p align="center"><strong>English</strong> | <a href="README.zh-CN.md">简体中文</a></p>

<p align="center">
  <img src="docs/hero.svg" alt="Chigui — deterministic 2D precise-dimension drawing engine" width="100%">
</p>

---

## Why Chigui?

Most CAD tools make you draw geometry and then **type numbers on top of it**. Chigui flips the workflow: geometry, dimensions and assertions are one executable script. If a single dimension disagrees with the geometry, the build fails and **nothing is written**.

- **🎯 Dimensions are verified, not typed** — `expect=120` on a dimension is a hard assertion. The measured geometry must equal the expected value (`±1e-6`) or the script exits with code `3` and rolls back the whole drawing.
- **📐 Mechanical drafting rules built in** — dimension text sits on the dimension line; diameter dimensions pass through the centre, avoid horizontal/vertical, use two *outside* arrowheads pointing inward at the circumference, run out on a 30° leader to a shoulder in free space, and place text above the shoulder.
- **🧊 3D → 2D when you need it** — point `chigui sculta` at a `.sculta`, `.glb`, `.stl` or `.obj` model: hidden-line-removed orthographic views, section cuts with hatching, grouped `4×Φ8` callouts, sheet layout, automatic ISO sheet scale.
- **🤖 Built for automation** — a frozen CLI surface, a machine-readable `spec` JSON, deterministic byte-identical output, and a built-in **MCP server** for Claude Code, Cursor, Codex and other agents.
- **🪶 Tiny and self-contained** — pure Rust, one dependency (`serde_json`), a single **0.76 MB** executable, zero runtime installs.

```text
input:  tiny script  ──▶  strict validation  ──▶  DXF R2010 + SVG 1.1  (+ JSON summary)
                                  │
                                  └─ any failed assertion / invariant ──▶ exit 3, nothing written
```

---

## Showcase

Real output from the examples and `chigui sculta`:

<table>
  <tr>
    <td width="50%">
      <img src="docs/showcase-bearing-sheet.svg" alt="Bearing 6208: Sculta 3D model projected to front, right and top views on an A4 1:2 sheet with a title block">
      <br><sub><b>Sculta 3D → 2D.</b> One command projects <code>bearing_6208.sculta</code> into front / right / top views with bounding dimensions, picks <code>1:2</code> automatically, and lays out an A4 title block.</sub>
    </td>
    <td width="50%">
      <img src="docs/showcase-bearing-2d.svg" alt="Deep-groove ball bearing 6208 engineering drawing with a front view and A-A section">
      <br><sub><b>Pure 2D script.</b> Deep-groove ball bearing 6208: front view + A-A section, 45 entities, A4 1:1, 0 lint warnings, 0 DXF audit errors.</sub>
    </td>
  </tr>
</table>

<p align="center">
  <img src="docs/showcase-10hole.svg" alt="10-hole locating block technical drawing" width="92%">
  <br><sub><b>10-hole locating block.</b> Sculta model → top / front / right views + Z=10 section + 12 dimensions + centre marks + technical notes on A3 at 1:1. 0 lint warnings, ezdxf audit 0 errors / 0 fixes.</sub>
</p>

More output: [`docs/showcase-plate.svg`](docs/showcase-plate.svg) (standalone plate script), and the full Chinese technical reference in [`README.zh-CN.md`](README.zh-CN.md).

---

## Quick Start

**Requirements:** Rust stable (`cargo` 1.82+ is comfortable) and Python 3 for verifying. Building from source takes a few seconds and has one dependency.

```bash
git clone https://github.com/gqx123/chigui.git
cd chigui
cargo build --release
```

```bash
# Unix
./target/release/chigui version          # chigui 1.0.0
./target/release/chigui eval examples/plate.chigui \
  --out plate.dxf --svg plate.svg --json plate.json
```

```powershell
# Windows PowerShell
.\target\release\chigui.exe version
.\target\release\chigui.exe eval examples\plate.chigui --out plate.dxf --svg plate.svg --json plate.json
```

Open `plate.dxf` in LibreCAD / QCAD / AutoCAD, or `plate.svg` in a browser. Verify the release end-to-end:

```bash
CHIGUI_BIN=./target/release/chigui python3 scripts/verify_release.py
```

> Prebuilt archives are built by the included GitHub Actions workflow (`v*` tags) for Windows, Linux and macOS — see [Releases](https://github.com/gqx123/chigui/releases). On Windows you can also run `python scripts/package.py` to produce `dist/chigui.zip` locally.

---

## A Drawing Is a Script

```text
units mm
sheet A4 scale=1 name="Mounting plate" number="CG-PLATE-001"

layer OUT color=#000000 lw=0.5
layer DIM color=#1e5aa8 lw=0.18

PLATE = rect (0,0) 120 70 layer=OUT
BORE  = circle (60,35) 15 layer=OUT

D_W = dim_h  (0,0) (120,0) offset=-14 expect=120 layer=DIM
D_B = dim_dia (60,35) 15 angle=45 expect=30 text="Φ30 H7" elbow=(132,52) layer=DIM

assert area PLATE 8400
```

```text
$ chigui eval plate.chigui --out plate.dxf --svg plate.svg
ok: 29 item(s), 6 layer(s), extent 180 x 152.55 mm
wrote dxf: plate.dxf
wrote svg: plate.svg
```

Change `expect=120` to `expect=121` and Chigui refuses to write a broken drawing:

```text
error: [dim_mismatch] validation failed: dimension measures 120 but expect=121 (delta -1)
# exit code 3, plate.dxf and plate.svg are not created
```

### Language at a glance

| Area | What you can write |
| --- | --- |
| Geometry | `point`, `line`, `poly`, `rect`, `circle`, `arc`, `solid`, `hatch` (with holes) |
| Dimensions | `dim_h`, `dim_v`, `dim_al`, `dim_rot`, `dim_dia`, `dim_rad`, `leader` — all with `expect=` assertions |
| Layout | `sheet A0..A4 [scale=N]`, `block ... { ... }`, `insert`, `text` with CJK styles |
| Editing | `move`, `rotate`, `scale`, `mirror`, `erase`, `checkpoint`, `rollback`, `undo` |
| Contracts | `assert eq / area / length / bbox / count / layer / valid` |
| 3D bridge | `project "model.sculta\|.glb\|.stl\|.obj" [views=...] [sections=...] [bbox_dims=true] [circle_dims=true]` |

---

## Sculta 3D → 2D

Chigui pairs with [Sculta](https://github.com/wrong-nebula/sculta) through its CLI and standard formats — no source linking:

```bash
chigui sculta model.sculta \
  --sheet A4 --views front,right,top --bbox-dims \
  --title "name=Deep-groove bearing 6208,number=CG-6208-001,material=GCr15,author=chigui,date=2026-12-29" \
  --dxf out.dxf --svg out.svg
```

- Input: `.sculta`, `.glb`, `.stl`, `.obj`.
- Views: `front`, `back`, `left`, `right`, `top`, `bottom`; sections: `--sections 0,10` (Z planes).
- **Auto sheet scale**: with `--sheet` and no `--sheet-scale`, picks the smallest ISO scale (`1:1, 1:2, 1:5, 1:10, 1:20, 1:50, 1:100`) that fits the title-block drawing area.
- **Auto dimensions**: bounding box per view, grouped circle callouts (`8×Φ12`, `4×Φ500`), collision-aware leader placement, area-filling hatch on section loops.
- Coordinate convention: front = X-Z, top = X-Y, right = Y-Z; model millimetres map 1:1 to drawing millimetres.
- Requires a `sculta` executable in `PATH` (or `SCULTA_BIN` / `--bin`). Pure 2D scripts do not need Sculta.

---

## CLI

```text
chigui eval <script.chigui> [--out FILE] [--dxf FILE] [--svg FILE] [--json FILE] [--no-native-dims] [--quiet]
chigui check <script.chigui> [--json]         # validate + lint only (alias: lint)
chigui spec                                   # machine-readable language spec JSON
chigui sculta <input> [--views ...] [--sections ...] [--bbox-dims] [--circle-dims]
                      [--sheet A4] [--sheet-scale N] [--title "k=v,..."] [--out/--dxf/--svg/--json FILE]
chigui project <input> ...                    # alias of sculta
chigui mcp [--root DIR]...                    # stdio MCP server (repeatable workspace roots)
chigui version | help
```

**Exit codes:** `0` ok · `1` syntax/eval/IO · `2` usage/argument · `3` strict invariant/assert failure (nothing written).

---

## MCP Server for AI Agents

`chigui mcp` speaks newline-delimited JSON-RPC 2.0 over stdio. Add it to any MCP client and let an agent draw, inspect, edit and export real DXF/SVG files:

| Tool | Purpose |
| --- | --- |
| `chigui_eval` | Run script text or a file; return JSON observations or export SVG/DXF |
| `chigui_inspect` | Read-only summary: bbox, items, layers, warnings |
| `chigui_export` | Export an existing script to SVG or DXF R2010 |
| `chigui_tx` | Apply script operations transactionally; returns diff/new script without modifying the source |
| `chigui_sculta` | Project `.sculta` / `.glb` / `.stl` / `.obj` into 2D views/sections |

```bash
chigui mcp --root ./drawings   # confine every MCP read/write to a workspace
```

With `--root`, relative paths resolve against the first root, `../` escapes are resolved and rejected, and any path outside all roots returns `isError: true` without touching disk.

---

## What Comes Out

### DXF R2010 (`chigui-dxf`, zero dependencies)

- `AC1024`, UTF-8, `$INSUNITS = 4` (mm), `$LUNITS = 2`.
- Native `LINE`, `LWPOLYLINE`, `CIRCLE`, `ARC`, `POINT`, `SOLID`, `TEXT`, `INSERT`, `HATCH` (`ANSI31` / `SOLID`, with inner loops), and **native `DIMENSION`** entities (linear/aligned/rotated/diameter/radius) with anonymous `*Dn` blocks.
- Real `ezdxf` audit: **0 errors / 0 fixes** across plate, flange, section and auto-scaled bearing DXFs.

### SVG 1.1 (`chigui-svg`, zero dependencies)

- Tight bounding-box mode (1 user unit = 1 mm) or **A0–A4 sheet mode** with frame, title block, and automatic overflow warning.
- Text anchors match DXF (`text-anchor="middle"` for centred dimension text); line weights convert to millimetres so 1:50 sheets remain legible.

---

## Architecture

```mermaid
flowchart LR
    S[".chigui script"] --> L["chigui-lang<br/>lexer · evaluator · assertions"]
    M["3D model<br/>.sculta/.glb/.stl/.obj"] --> B["chigui-bridge<br/>projection · HLR · sections · auto-dimensions"]
    B --> L
    L --> C["chigui-core<br/>geometry · dims · hatch · validate · rollback"]
    C --> D["chigui-dxf<br/>DXF R2010 writer"]
    C --> V["chigui-svg<br/>SVG + sheet writer"]
    L --> CLI["chigui-cli<br/>CLI · MCP · spec"]
    CLI --> D
    CLI --> V
```

| Crate | Role |
| --- | --- |
| `chigui-core` | Geometry, entities, mechanical dimension geometry, hatch clipping, transactions, limits, validation, lint |
| `chigui-lang` | Chigui-Pipe language: lexer, evaluator, `project` statement, assertions, rollback |
| `chigui-bridge` | 3D → 2D: GLB/STL/OBJ readers, orthographic projection + HLR, circle fitting, section DXF ingestion, auto layout/dimensions |
| `chigui-dxf` | DXF R2010 writer (native dimensions, hatches, blocks, layers, linetypes) |
| `chigui-svg` | SVG 1.1 writer (tight or A0–A4 sheet) |
| `chigui-cli` | `chigui` binary, MCP server, `spec`, workspace confinement, release tooling |

---

## Quality

Measured on Windows with Rust 1.101, ezdxf 1.4.5, Python 3 (2026-12-29):

| Check | Result |
| --- | --- |
| `cargo test --workspace` | **28 passed**, 0 warnings (bridge 9 · core 5 · lang 14) |
| `python tests/acceptance.py` | **67 passed** — DXF audit, rollback, determinism, 10k-entity performance, MCP + `--root`, auto sheet scale, path hygiene |
| Release binary | 795,648 bytes (0.76 MB), single executable |
| 10,000 entities (parse + validate + DXF + SVG) | **≈123 ms** |
| Determinism | byte-identical DXF/SVG across repeated runs |
| DXF audit (ezdxf) | 0 errors / 0 fixes on all shipped examples |
| Sculta bridge consistency | section loop count and area match `sculta eval --json` |

---

## Roadmap / Known Limits

- DXF is model space 1:1; paper-space frames/title blocks live in SVG sheet mode.
- Not yet: angular dimensions, custom line types beyond five built-ins, dashed hidden lines in HLR, true font metrics for text-width estimation, GUI/Web app, PDF/PNG direct export.
- Linux/macOS builds are supported by the pure-Rust source and CI; the self-contained Windows zip is built by `scripts/package.py`.

Contributions that close any of these are very welcome — see [CONTRIBUTING.md](CONTRIBUTING.md).

---

## Contributing · Security · License

- **Contributions:** [CONTRIBUTING.md](CONTRIBUTING.md) — run `cargo test --workspace`, `cargo build --release`, and `python tests/acceptance.py` before opening a PR.
- **Security:** please report vulnerabilities privately as described in [SECURITY.md](SECURITY.md).
- **License:** [Apache-2.0](LICENSE). Chigui is an independent project; Sculta is a separate GPL-3.0-or-later project and is invoked only as an external CLI / standard-format interchange.

<p align="center"><sub>If Chigui saves you from a drawing mistake, a ⭐ helps other engineers find it.</sub></p>
