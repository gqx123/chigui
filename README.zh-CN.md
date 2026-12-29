# 尺规 Chigui 1.0.0

[English](README.md) | **简体中文**

**确定性的通用二维精确尺寸图引擎（CLI 正式发布版）**：脚本输入 → 严格校验 → 失败回滚（不写任何文件）→ 输出 **DXF R2010（AC1024 / UTF-8 / 单位 mm / 原生 DIMENSION + HATCH）** 与 **SVG 1.1**（可带 A0–A4 图框 + 标题栏）。

设计思路取自 Sculta-Pipe（脚本即图纸、严格校验、失败回滚），但它是**通用二维尺寸图工具**，不限于房屋/机械任何单一行业；并通过 `chigui sculta` / `project` 语句与 **Sculta 3D** 配套出图：读取 `.sculta` 三维脚本（或 `.glb/.stl/.obj`），正投影三视图（消隐）、按截面切剖视图（自动剖面线）、自动生成外包络尺寸与圆孔 Φ 标注。

- 语言：Rust（edition 2021），许可证 Apache-2.0，默认单位毫米（mm）
- 代码位置：本仓库根目录（全部源码、示例、测试、产物都在仓库目录内；仓库内一律使用相对路径或环境变量）
- 发布包：`dist/chigui.zip`（展开目录 `dist/chigui/`；含单文件 `chigui.exe`、README、QUICKSTART、CHANGELOG、示例、`verify.py` 开箱自检、`SHA256SUMS.txt`；当前为 Windows 64 位版本，版本号以 `chigui version` 为准）
- 发布体积：release 单文件 `chigui.exe` 约 **0.76 MB**（795,648 字节）
- 开箱上手：见 [QUICKSTART.md](QUICKSTART.md)；变更记录：见 [CHANGELOG.md](CHANGELOG.md)；GitHub 主页展示见 [README.md](README.md)

---

## 1. 快速开始（Windows / PowerShell）

### 直接使用发布包（无需 Rust）

把 `dist/chigui.zip` 解压到任意目录，进入 `chigui` 后即可运行：

```powershell
.\chigui.exe version
.\chigui.exe help
python verify.py                                           # 开箱自检（11 项，含可选 Sculta 桥接）
.\chigui.exe eval examples\plate.chigui --out plate.dxf --svg plate.svg --json plate.json
.\chigui.exe sculta examples\bearing_6208.sculta --sheet A4 --views front,right,top --bbox-dims --out bearing3d.dxf --svg bearing3d.svg
```

### 从源码构建

工具链要求：Rust stable（`cargo` / `rustc`）与 `sculta` CLI 在 PATH 中；若不在 PATH，把各自所在目录加入 PATH，或用环境变量 `SCULTA_BIN` / 脚本参数 `bin=` 指定 sculta。项目里 `.cargo/config.toml` 已固定 `rust-lld` 链接器（中文路径下 GNU ld 无法写出可执行文件）。

```powershell
# 在仓库根目录执行；Rust 工具链默认安装在 %USERPROFILE%\.cargo\bin
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
# 若 sculta 不在 PATH，可临时追加它所在的 bin 目录，或设置：
$env:SCULTA_BIN = "<sculta 可执行文件路径>"

# 构建（release 约 10–15 秒）
cargo build --release

# 示例 1：纯脚本画一张安装底板（A4 1:1，含圆孔引出线标注）
.\target\release\chigui.exe eval examples\plate.chigui --out out\plate.dxf --svg out\plate.svg --json out\plate.json

# 示例 2：Sculta 3D 模型 → 三视图 + 剖视 + 自动标注（A4 1:50）
.\target\release\chigui.exe eval examples\flange.chigui --out out\flange.dxf --svg out\flange.svg

# 示例 3：10 孔定位块 Sculta 模型 → 三视图 + Z=10 剖视 + 孔距/孔径标注（A3 1:1）
.\target\release\chigui.exe eval examples\10hole_block.chigui --out out\10孔定位块.dxf --svg out\10孔定位块.svg --json out\10孔定位块.json

# 示例 4：深沟球轴承 6208 纯 2D 工程图（端面视图 + A-A 剖视，A4 1:1）
.\target\release\chigui.exe eval examples\bearing_6208.chigui --out out\bearing_6208.dxf --svg out\bearing_6208.svg --json out\bearing_6208.json

# 示例 5：轴承 6208 Sculta 3D 模型 → 二维图（--sheet A4 省略 --sheet-scale 时自动选 1:2）
.\target\release\chigui.exe sculta examples\bearing_6208.sculta --sheet A4 --views front,right,top --bbox-dims --title "name=深沟球轴承 6208,number=CG-6208-001,material=GCr15,author=chigui,date=2026-12-29" --out out\bearing_3d_views.dxf --svg out\bearing_3d_views.svg

# 等价命令行（不写脚本；flange.sculta 位于仓库同级的 sculta 仓库示例目录）
.\target\release\chigui.exe sculta ..\sculta\examples\quickstart\flange.sculta `
    --views front,top,right --sections 0 --bbox-dims --circle-dims `
    --sheet A4 --sheet-scale 50 --title "name=法兰盘 FLANGE,number=CG-FLG-050,material=brushed steel,author=chigui,date=2026-12-28" `
    --out out\flange_cli.dxf --svg out\flange_cli.svg

# 校验脚本（不写图）
.\target\release\chigui.exe check examples\plate.chigui --json

# 打印语言规范 JSON（给大模型/工具用）
.\target\release\chigui.exe spec
```

`out\` 目录已附带成品：`plate.dxf/.svg/.png`、`flange.dxf/.svg/.png`、`10孔定位块.dxf/.svg/.json/.png`、`bearing_6208.dxf/.svg/.json/.png`（纯 2D 轴承图）、`bearing_6208.glb`、`bearing_6208_3d.png`（Sculta 三维模型与四视图预览）、`bearing_3d_views.dxf/.svg/.png`（Sculta 三维模型自动投影三视图 + 1:2 图框）（PNG 为 SVG 的无头 Edge 截图，方便直接查看）。

---

## 2. CLI 子命令

| 命令 | 作用 |
| --- | --- |
| `chigui eval <script> [--out F\|--dxf F\|--svg F\|--json F] [--no-native-dims] [--quiet]` | 运行 Chigui-Pipe 脚本；成功后按扩展名/选项写 DXF、SVG、JSON |
| `chigui check <script> [--json] [--out F.json]` | 只校验 + 静态检查（lint），不写图 |
| `chigui spec` | 输出语言规范 JSON（语句、图元、断言、limits、诊断码、退出码） |
| `chigui sculta <input> [--views ...] [--sections ...] [--bbox-dims] [--circle-dims] [--solid] [--hatch ANSI31\|none] [--prefix VIEW] [--spacing N] [--no-labels] [--bin PATH] [--sheet A4 [--sheet-scale N]] [--title "k=v,..."] [--out/--dxf/--svg/--json F]` | 3D → 2D 配套出图（`project` 为同义命令）；`--sheet` 给定而省略 `--sheet-scale` 时自动在 `1:1,1:2,1:5,1:10,1:20,1:50,1:100` 中选能放进图框的最小比例，并同步尺寸样式与标签比例 |
| `chigui mcp [--root DIR]...` | stdio JSON-RPC MCP 服务，工具：`chigui_eval` / `chigui_inspect` / `chigui_export` / `chigui_tx` / `chigui_sculta`；可重复 `--root` 限制 MCP 文件读写只能落在指定工作区内 |
| `chigui version` | 版本号（`1.0.0`） |
| `chigui help` | 完整帮助（参数、自动比例规则、退出码、输出格式） |

**退出码**：`0` 成功 · `1` 语法/求值/IO 错误 · `2` 用法或参数错误 · `3` 严格不变量/断言失败（`assert`、`dim_mismatch`、`degenerate_geometry`、`non_finite`、`undefined_layer` 等）。任何失败都**整张图回滚，不写输出文件**。

---

## 3. Chigui-Pipe 语言（语句式）

一条语句一行，`#` 开头为注释（`=` 之后的 `#rrggbb` 是颜色字面量），可用 `;` 分隔。数字支持科学计数法（`1e-4`）。

### 3.1 声明

```
units mm                              # mm | cm | m | in | ft
layer OUTLINE color=#000000 lw=0.5 lt=CONTINUOUS visible=true locked=false
dimstyle STANDARD text_h=3.5 arrow=2.5 ext_offset=1.0 ext_overshoot=1.5 text_gap=8 decimals=2 prefix= suffix=
textstyle CJK font="Microsoft YaHei" width=0.75 oblique=0
sheet A4 scale=1 name="安装底板" number="CG-PLATE-001" material="45 钢" author="chigui" date="2026-12-28"
sheet A3 landscape=true margin=10
block CM base=(0,0) { line (-5,0) (5,0); line (0,-5) (0,5) }
let W = 120
PLATE = poly (0,0) (W,0) (W,70) (0,70) closed=true layer=OUTLINE   # 命名图元，重名覆盖
```

- 内置线型：`CONTINUOUS`、`DASHED`、`HIDDEN`、`CENTER`、`PHANTOM`。
- 颜色：`#rgb` / `#rrggbb` 或 `black/white/red/green/blue/cyan/magenta/yellow/gray`。
- 图纸：`A0`–`A4`，横/竖版（默认横版），`scale=N` 表示 1:N；`sheet` 会让 SVG 输出带图框与标题栏的整页版式（自动把模型坐标按 N 缩放并居中到绘图区，放不下时给出 `sheet_fit_warning`）。

### 3.2 图元

公共属性：`layer=NAME  lt=LINETYPE  color=#rrggbb  lw=mm  style=NAME`（尺寸的 `style=` 指 dimstyle，文字的 `style=` 指 textstyle；中文文本不指定 style 时自动使用 `CJK` 样式）。

| 图元 | 语法 |
| --- | --- |
| 点 / 线 | `point (x,y)`、`line (x1,y1) (x2,y2)` |
| 多段线 | `poly (x,y) (x,y) ... [closed=true]` |
| 矩形 | `rect (x,y) w h` |
| 圆 / 弧 | `circle (cx,cy) r`、`arc (cx,cy) r start end`（角度制，逆时针） |
| 填充 | `solid (x,y) (x,y) (x,y) ...` |
| 图案填充 | `hatch "ANSI31" [[(x,y),...]] [holes=[[...]]] [scale=1] [angle=0] [solid=false]`（关联外环 + 内孔，自动裁剪） |
| 文字 | `text "..." [at=(x,y)] [height=3.5] [rot=0] [align=left\|center\|middle\|right] [style=CJK]` |
| 线性/对齐/旋转标注 | `dim_h (x1,y1) (x2,y2) [offset=] [text=] [expect=]`；`dim_v`；`dim_al (x1,y1) (x2,y2) [offset=]`；`dim_rot (x1,y1) (x2,y2) angle=deg [offset=]` |
| 直径/半径标注 | `dim_dia (cx,cy) r [angle=45] [text=] [expect=] [elbow=(x,y)]`、`dim_rad (cx,cy) r ...` |
| 引线 | `leader "文字" (x0,y0) (x1,y1) ... [height=3.5]` |
| 块插入 | `insert BLOCK at=(x,y) [rot=0] [scale=1]` |

**尺寸标注遵循机械制图标准（GB/T 4458.4 风格）**：

- **线性尺寸文字在尺寸线上**：水平尺寸的数字居中写在尺寸线**上方**（无论尺寸线在图形上方还是下方），文字底边距尺寸线 `text_gap`；垂直尺寸的数字在尺寸线**左侧**、旋转 90° 且字头朝左（不随两点输入顺序翻转）；对齐/旋转标注沿尺寸线可读方向（−90°～90°）并在尺寸线上方。文字中心 = 尺寸线中点 + 上法向 × (`text_gap + 0.5 × 字高`)，SVG 居中、DXF `HAlign::Middle`。
- **直径标注（Φ）**：尺寸线**通过圆心**，但**不允许水平或垂直**：`angle` 自动方向若落在距水平/垂直 ±10° 内会被旋到相邻 45° 斜线；Sculta 自动标注统一用 30° 斜线引到视图外侧空白区。两个箭头**位于圆外侧、由外向内指向圆心**（箭尖抵在直径两端的圆周上，箭底在圆外），尺寸线在两端越过箭底留出一小段（对侧尾线长 `max(0.5 × r, 1.5 × 箭头)`）；另一侧沿径向继续引出到空白区的拐点 `elbow`，折成**水平肩线（横线）**，文字水平居中写在肩线**上方**（底边距肩线 `text_gap`）。
- **半径标注（R）**：单个箭头指在弧上，径向引出到 `elbow` 后折水平肩线，文字在肩线上方；自动方向同样避开水平/垂直。
- `elbow=(x,y)` 可指定拐点（放在视图外空白区）；省略时自动在圆外沿 `angle` 方向生成拐点（离圆周 `max(1.15 × r, 2 × 字高)`）；若显式 elbow 落在圆内或离圆周太近（会压到外侧箭头），会沿校正后的方向推到圆外并保留原距离；若原 elbow 正落在水平/垂直方向，则保持距离旋转到相邻 45° 斜线。示例：
  `D_4H = dim_dia (15,15) 4 angle=135 expect=8 text="4×Φ8" elbow=(-20,8)`
  `D_B  = dim_dia (60,35) 15 angle=45 expect=30 text="Φ30 H7" elbow=(132,52)`
- 径向引出线标注在 DXF 原生 `DIMENSION` 中写 `type = 3/4 + 32 + 128`（128 表示文字在用户指定位置）。
- 变换（`move/rotate/scale/mirror`）会同步变换圆心、半径与 `elbow`；包围盒计算包含整圆与 elbow。

**`expect=` 是尺寸断言**：标注的实测值必须等于期望值（±1e-6），否则校验失败（`dim_mismatch`，退出码 3）——这是“精准尺寸图”的核心保障：图纸上的数字不是手写字符串，而是从几何实测出来的。

### 3.3 变换与编辑

```
move 10 0 [item=NAME]
rotate 90 [about=(x,y)] [item=NAME]
scale 2 [about=(x,y)] [item=NAME]
mirror x|y [item=NAME]          # 不带 item= 时作用于全部（或当前块内全部）
erase NAME | erase all
checkpoint base                 # 存档点
rollback base                   # 回到存档点
undo                            # 撤销上一条语句（脚本里出现 undo 时才记录历史，最多 50 步）
```

### 3.4 断言与查询

```
assert eq EXPR EXPR [tol=1e-6]
assert area NAME EXPR [tol=]
assert length NAME EXPR [tol=]      # 也接受标注名：assert length D_W 120
assert bbox NAME (minx,miny) (maxx,maxy) [tol=]
assert count N
assert layer NAME
assert valid
echo "plate: all assertions passed"
```

查询函数（可用于 `let`/`assert`/表达式）：`len(NAME)`、`area(NAME)`、`bbox_w(NAME)`、`bbox_h(NAME)`、`dist((x1,y1),(x2,y2))`、`count()`、`abs(x)`、`sqrt(x)`、`min(a,b)`、`max(a,b)`。

### 3.5 与 Sculta 3D 配套：`project` 语句

```
layer VIEW_FRONT color=#000000 lw=0.5
dimstyle STANDARD text_h=175 arrow=125 ext_offset=50 ext_overshoot=75 text_gap=40 decimals=1
sheet A4 scale=50 name="法兰盘 FLANGE" number="CG-FLG-050"
project "../../sculta/examples/quickstart/flange.sculta" views="front,top,right" sections="0" `
        bbox_dims=true circle_dims=true hatch=ANSI31 label_scale=50
```

- 输入支持 `.sculta`（调用 `sculta eval --scene --out scene.glb`）、`.glb`、`.stl`、`.obj`；路径相对脚本所在目录解析。`bin=` 可指定 sculta 可执行文件；否则查 `SCULTA_BIN` 环境变量，再查 `PATH` 中的 `sculta`。
- 坐标约定与 Sculta 蓝图一致：**前视 = X-Z，俯视 = X-Y，右视 = Y-Z**；俯视深度取 `-z`（高处的特征更靠近观察者）、仰视取 `+z`；GLB（米、Y-up）转 Z-up 毫米，模型尺寸即毫米图纸尺寸。
- 投影：三角网格正投影 + 隐藏线消隐（HLR，只输出可见轮廓），重合投影线段先去重、再合并链并简化共线点，圆形轮廓还原为真 `circle`（带圆弧角度判断，矩形四顶点不会被误判成圆）。
- 剖视：调用 `sculta convert <in> -o sec.dxf --section <z> --to-unit mm`，读取截面闭环，按顶点集合去重重复闭环后在 `SECTION_Z<z>` 层输出多段线，自动加盖关联 `HATCH`（`ANSI31`，比例随视图尺寸自动取值）。
- **推荐出图流程（先一条命令，再按需补标注）**：
  1. 先用 `chigui sculta <模型> --views top,front,right --sections <Z> --bbox-dims --circle-dims --sheet A3 --sheet-scale 1 --title "..." --out a.dxf --svg a.svg --json a.json` 直接出图（`.sculta` 模型约 **0.2 秒**），检查 JSON 的 `warnings` 为 0、`ezdxf` 审计 0 errors。
  2. 需要孔距、中心标记、技术要求等附加内容时再写 `.chigui` 脚本（模板见 `examples/10hole_block.chigui`）；**不要手工挪自动圆标注**，桥接层会自动选择不碰撞的孔位与引出方向。
- 自动标注：
  - `bbox_dims=true`：每视图加外包络长/宽（`DIM` 层），水平尺寸放下方、垂直尺寸放左侧。
  - `circle_dims=true`：**相同直径的圆先分组**，只生成一个标注（如 4 个 Φ500 孔 → 文字 `4×Φ500`，单个 Φ 孔 → `Φ...`，直径数值自动去掉投影噪声小数）。
    - **所有圆组（包括中心大孔 Φ1000）都按机械制图标准：尺寸线过圆心 + 圆外双箭头由外向内指圆周 + 尾线，并从视图外侧空白边距以 30° 斜线引到 `elbow`**（不出现水平/垂直的圆尺寸线），水平肩线上的文字朝外延伸并紧贴肩线上方；不再把文字放在圆内。同组代表圆优先取靠外侧**最下排**的孔（避开孔阵列和侧边孔距尺寸）；若其 `elbow` 会与同侧已有标注（如中心大孔）过近，则改选不碰撞的另一排孔，再沿 30° 斜线错开。布局包围盒会计入 `elbow`、肩线、文字和对侧尾线。
- 布局：**两遍布局**。先把每个视图/剖视几何归一化到 `(0,0)-(w,h)`，在局部坐标生成视图名、外包络尺寸、圆孔引出线并求出**含标注的总包围盒**，再整体平移到游标位置；相邻视图间距默认 = 视图较大边的 5%（每侧已自带标注空白区，`spacing=N` 可覆盖），剖视排第二行（行距默认 = 视图较大边的 8%）。因此引出线和文字不会越出图框或压到相邻视图。
- 标签字高：默认 = 视图尺寸的 3.5%；图纸模式下用 `label_scale=N` 指定按 N 倍纸面字高输出（如 1:50 图 `label_scale=50` → 标签字高 160 模型单位 = 3.2 mm 纸面、尺寸字高 175 = 3.5 mm 纸面）。CLI 的 `--sheet` 会自动完成尺寸样式缩放（`text_h=3.5k`、`arrow=2.5k` 等）。

---

## 4. 输出格式

### DXF（`chigui-dxf`，无第三方依赖）

- R2010 `AC1024`，UTF-8，`$INSUNITS = 4`（毫米；`units` 为其他单位时写对应码并做换算），`$LUNITS = 2`（十进制）。
- 图元：`LINE`、`LWPOLYLINE`（闭合/带凸度弧段）、`CIRCLE`、`ARC`、`POINT`、`SOLID`、`TEXT`、`INSERT`（自定义块）、`HATCH`（`ANSI31` 45° 填充 + `SOLID`，支持内孔、边界路径）、**原生 `DIMENSION`**（线性/对齐/旋转 type 0、直径 type 3、半径 type 4，带匿名 `*Dn` 图形块；引出线标注额外带 128 标志位，块内文字水平居中）。
- `ezdxf` 审计：0 errors / 0 fixes（`plate.dxf`、`flange.dxf` 及截面 DXF 均通过）。
- 说明：DXF 为**模型空间 1:1 真实尺寸**；图框/标题栏目前只画在 SVG 的图纸版式里（DXF paperspace 布局未实现，见“已知限制”）。

### SVG（`chigui-svg`，无第三方依赖）

- `mode = tight`（默认）：紧包围盒，1 用户单位 = 1 mm；`mode = sheet`：整页 A0–A4 横/竖版 + 外框 + 内图框 + 标题栏（名称/图号/材料/比例/图幅单位/设计/日期/软件）。
- 线宽按毫米换算像素并设最小可见线宽（避免 1:50 图纸细线消失）；线型（点划线/虚线）按线宽比例输出；颜色取图层色（实体可覆盖）；文字锚点与对齐与 DXF 一致（尺寸文字居中）。

---

## 5. MCP 服务（给 AI 编程助手/Agent 调用）

`chigui mcp` 在 stdin/stdout 上收发**行分隔 JSON-RPC 2.0**（LSP 风格），支持 `initialize`、`notifications/initialized`、`ping`、`tools/list`、`tools/call`：

| 工具 | 参数 | 返回 |
| --- | --- | --- |
| `chigui_eval` | `script` 或 `file`；可选 `format=json\|svg\|dxf`、`out` | 运行脚本并返回 JSON 摘要（bbox、items、layers、warnings）或导出的文本 |
| `chigui_inspect` | 同 `chigui_eval` | 同上（只读检查） |
| `chigui_export` | `file`、`format=svg\|dxf`、`out`（必填） | 写文件并返回 `wrote ...` |
| `chigui_tx` | `file`、`ops: ["erase D1", "line (0,0) (10,10)"]` | 在原脚本后追加操作、校验回滚，返回新摘要 + 新脚本全文（不直接改原文件，由调用方确认后保存） |
| `chigui_sculta` | `input`、`views`、`sections`、`bbox_dims`、`circle_dims`、`format`、`out` | 3D→2D 投影并返回 JSON/导出 |

失败时返回 `result.isError = true` 且文本为诊断信息（不会中断服务）。

**`--root` 工作区限制**：`chigui mcp --root DIR [--root DIR2 ...]`。指定后，所有工具收到的 `file` / `input` / `out` 路径：相对路径按第一个 root 解析；先对路径做规范化（存在则 canonicalize，不存在则规范化最近已存在父目录再拼接，`../` 会被消解），最终路径必须落在至少一个 root 内，否则返回 `isError = true`（`path '...' is outside the allowed --root workspace`），不会读写任何文件。不带 `--root` 时保持旧行为（相对当前工作目录、不限制目录）。`--root` 必须是已存在的目录，非法路径报错并以退出码 2 结束。

---

## 6. 限值与诊断

- 硬限值（添加图元时强制）：脚本 ≤ 2 MiB；图元 ≤ 200,000；多段线/填充环 ≤ 20,000 点；名称 ≤ 128 字符；单条文字 ≤ 256 字符；填充环数 ≤ 256。超限报 `[limit]`。
- 诊断码：`lex`、`parse`、`type_error`、`arg`、`limit`、`unknown_statement`、`unknown_identifier`、`unknown_function`、`unknown_item`、`unknown_option`、`bad_color`、`division_by_zero`、`unsupported`、`undo`、`rollback`、`assert`、`undefined_layer`、`undefined_linetype`、`undefined_block`、`degenerate_geometry`、`non_finite`、`dim_mismatch`、`invalid_text`、`bridge`、`io`。
- 静态检查（`check` / eval 的 warnings）：未使用图层（`unused_layer`）、过小文字（`< 1.5 mm`）、重名/重复图元等。

---

## 7. 目录结构

```
chigui/
├─ Cargo.toml / Cargo.lock            # workspace（release: opt-level=z + lto + strip + panic=abort）
├─ .cargo/config.toml                 # rustflags = ["-C", "linker=rust-lld"]（中文路径必须）
├─ crates/
│  ├─ chigui-core/     # 内核：单位、几何/包围盒、样式、图元、标注几何计算（含引出线）、查询、填充裁剪、文档/会话（checkpoint/rollback/undo）、校验、lint、limits
│  ├─ chigui-dxf/      # DXF R2010 写出（原生 DIMENSION/HATCH/INSERT/块）
│  ├─ chigui-svg/      # SVG 写出（紧包围盒 / A0–A4 图纸+标题栏）
│  ├─ chigui-bridge/   # 3D→2D：GLB/STL/OBJ 读取、正投影 + HLR、圆/弧还原、Sculta CLI 调用与截面 DXF 解析、两遍布局/自动标注（分组+引出线）
│  ├─ chigui-lang/     # Chigui-Pipe 词法/语法/求值器、project 语句、断言、回滚
│  └─ chigui-cli/      # chigui.exe：eval/check/spec/sculta/project/mcp/version
├─ examples/
│  ├─ plate.chigui     # 示例 1：纯 2D 脚本（安装底板 A4 1:1，块/填充/剖视/9 个带 expect 的标注，其中 2 个圆孔用 elbow 引出线到空白区/10 条断言）
│  ├─ flange.chigui    # 示例 2：Sculta 3D 配套出图（三视图 + Z=0 剖视 + 自动尺寸：外包络 + Φ1000 与 4×Φ500 均为圆外引出线 + A4 1:50 图纸）
│  ├─ 10hole_block.chigui # 示例 3：10 孔定位块 Sculta 3D 配套出图（俯/主/右三视图 + Z=10 剖视 + 12 个标注 + 20 个中心标记 + 技术要求 + A3 1:1）
│  ├─ bearing_6208.chigui # 示例 4：深沟球轴承 6208 纯 2D 工程图（端面视图 + A-A 剖视，45 个图元，A4 1:1）
│  └─ bearing_6208.sculta # 示例 5：同尺寸 Sculta 三维模型（内/外圈回转体 R6.5 滚道沟 + 8×Φ12 钢球实例阵列）
├─ scripts/
│  ├─ package.py       # 一键构建发布包：dist/chigui/ 与 dist/chigui.zip（含路径卫生扫描、包内 verify.py 自检）
│  └─ verify_release.py # 发布包开箱自检（打包时复制为 verify.py）
├─ tests/acceptance.py # 黑盒验收脚本（67 项检查，见下）
├─ dist/
│  ├─ chigui/       # 展开的发布目录（chigui.exe、文档、示例、verify.py、SHA256SUMS.txt）
│  └─ chigui.zip    # 可直接分发的正式发布包（Windows 64 位）
├─ README.md / QUICKSTART.md / CHANGELOG.md / AGENTS.md / LICENSE
├─ out/                # 已生成成品：plate/flange/10孔定位块/bearing_6208/bearing_3d_views 的 dxf、svg、png（及 json）、Sculta 轴承三维模型与预览
└─ target/             # 构建产物（release/chigui.exe）
```

---

## 8. 验证结果（2026-12-29，Windows 本机实测）

| 项目 | 结果 |
| --- | --- |
| `cargo test --workspace` | **28 项通过**（bridge 9 + core 5 + lang 14），0 warning |
| `cargo build --release --workspace` | 0 warning，`chigui.exe` **795,648 字节**（约 0.76 MB） |
| `python tests/acceptance.py` | **67 项全部 PASS**（含 MCP `--root` 4 项、版本/spec/help 3 项、`sculta --sheet` 自动比例与 DXF 审计 2 项，以及圆孔分组引出线、线性/径向 DXF 检查与仓库绝对路径扫描） |
| 发布包自检 | `dist/chigui.zip` 解压目录内 `python verify.py` **11 项全部 PASS**（含确定性、失败回滚与 Sculta 桥接） |
| DXF 审计（ezdxf 1.4.5） | plate / flange / 纯截面 DXF / 自动比例轴承 DXF 均 `0 errors / 0 fixes` |
| 与 Sculta 一致性 | flange Z=0 截面：环数 6 vs 6；带符号面积 6,439,277.4 mm² = `sculta eval --json` 的 6.4392774238709904 m² × 10⁶；10 孔定位块由 `.sculta` 投影得到俯视外轮廓 100×70、凸台 90×45、10 个 Ø12.6 孔口，Z=10 剖视 90×45 + 10 个 Ø10.6 孔，标注 0 警告 |
| 10 孔定位块版面 | 一条 `chigui sculta` 命令 0.23 秒出 42 个图元（三视图+剖视+外包络+圆孔自动标注，0 警告）；完整脚本 70 个图元、12 个 DIMENSION、20 个中心标记 INSERT、11 个剖视闭环、1 个 HATCH、0 条 lint 警告；A3 1:1 内容 398.56×189.32 mm 落在 400×277 mm 绘图区内；`ezdxf` 审计 0 errors / 0 fixes |
| flange 版面 | A4 1:50 显示范围 13579.25 × 6320 mm（≈ 271.6 × 126.4 mm 纸面）落在 277 × 158 mm 绘图区内，无越界告警；Φ1000 与 4×Φ500 两个引出线均落在 TOP 与 RIGHT 之间的空白区，肩线/文字不重叠 |
| 轴承 6208 | 纯 2D 脚本：A4 1:1，45 图元，0 warning，ezdxf 审计 0/0；Sculta 三维模型：strict 评估通过，`chigui sculta --sheet A4 --views front,right,top --bbox-dims` 自动选 **1:2**、无越界告警、DXF 审计 0/0 |
| 确定性 | 同一脚本两次运行 DXF/SVG 字节级一致（SHA-256 相同） |
| 性能 | 10,000 图元（线 4000 + 圆 3000 + 弧 2000 + 多段线 1000）脚本解析+校验+DXF+SVG：**≈123 ms**（3 次取最小，实测 123.2 ms） |
| 失败回滚 | 断言/尺寸不符：退出码 3，未创建任何 dxf/svg；语法错 1；用法错 2 |
| MCP | initialize / tools/list（5 工具）/ eval / export / tx / sculta / 失败 isError / `--root` 允许与拒绝越界读写 / 非法 root 退出码 2 均通过 |
| 限值 | 超 256 字文本 → `[limit]`，退出码 1 |
| 目录卫生 | 仓库与发布包所有文本文件均无本机绝对路径（验收第 9 项 + 打包脚本扫描） |

性能说明：`undo` 需要整图快照；为保持 1 万图元以上脚本的线性耗时，只有脚本里出现 `undo` 语句时才记录历史（有 `undo` 的脚本每条语句会做一次写时复制，超大脚本演示 `undo` 时请预期变慢；历史上限 50 步）。

---

## 9. 已知限制（与方案的差异，均未阻塞验收）

- DXF 只写模型空间，**未写 paperspace 图框/标题栏/视口**；图纸版式（图框+标题栏）在 SVG 输出中完整实现。
- 标注类型：线性/对齐/旋转/直径/半径已支持；**角度标注**未实现。
- 线型仅内置 5 种，不支持 `[实长,空长]` 自定义线型。
- 语言层未实现：`def` 宏、管道语法、`import`、独立 AST 模块、`auto_dim chain`。（MCP 工作区限制已通过 `chigui mcp --root DIR` 提供。）
- HLR 只输出可见轮廓，**隐藏线不作为虚线输出**（直接剔除）。
- lint 规则目前为：未使用图层、过小文字、重复图元；未实现文字重叠检测、未闭合填充检测、外围总尺寸缺失提示。
- 桥接的 `.sculta` 输入依赖本机 `sculta` CLI；`.sculta` 切片同样走 `sculta convert`。STL/OBJ 按毫米读取（GLB 按 glTF 米制 ×1000 转换）。
- 文本宽度估算（居中/对齐、肩线长度与版面留白）按 `字符数 × 字高 × 0.62` 估算，未做真实字体度量；若实际字体更宽可能略有偏差，可在脚本里调整 `text=` / `elbow=` 或用 `erase` + `leader` 自行布置。
- 线性尺寸过短时尚未自动切换成“箭头在尺寸线外侧 / 文字移到外侧”的紧凑画法（当前箭头固定在尺寸线两端内侧、数字始终居中在线上方）；角度标注尚未实现。

---

## 10. 复现验收

在仓库根目录执行：

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"   # Rust 工具链（按本机安装位置调整）
$env:SCULTA_BIN = "<sculta 可执行文件路径>"             # 可选：sculta 不在 PATH 时
cargo test --workspace
cargo build --release
python tests\acceptance.py
python scripts\package.py --skip-build   # 重新生成 dist 发布包并运行包内 verify.py
```

发布打包流程会检查 `cargo` 版本与 `chigui.exe version` 一致、扫描包内文本文件禁止本机绝对路径，并在展开目录中运行 `verify.py`（11 项自检）全部通过后才算完成。

`tests\acceptance.py` 可用环境变量 `CHIGUI_BIN` 指定可执行文件、`SCULTA_BIN` 指定 sculta 路径；它按脚本自身位置相对推导仓库根目录与 `../sculta/examples/quickstart/flange.sculta`，不依赖本机绝对路径（第 9 项会扫描仓库文本文件，禁止出现盘符路径等本机绝对路径）。未安装 `ezdxf` 时自动跳过 DXF 审计项。