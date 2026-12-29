# 尺规 Chigui 快速上手（发布包）

解压 `chigui.zip` 后进入 `chigui` 目录。单文件可执行程序 `chigui.exe`，无需安装、无第三方 DLL 依赖。

## 1. 开箱自检

```powershell
.\chigui.exe version          # chigui 1.0.0
.\chigui.exe help
python verify.py              # 开箱自检（11 项，含 1 项可选 Sculta 桥接；没装 Python 可跳过）
```

`verify.py` 会在系统临时目录里验证：纯 2D 出图、DXF/SVG 内容、严格校验与失败回滚、确定性，以及（本机有 Sculta CLI 时）`.sculta` 三维模型转二维图。

## 2. 直接出图（纯 2D 脚本）

```powershell
# 安装底板：A4 1:1，含圆孔引出线、机械制图标注、9 个带 expect 的实测尺寸断言
.\chigui.exe eval examples\plate.chigui --out plate.dxf --svg plate.svg --json plate.json

# 深沟球轴承 6208：端面视图 + A-A 剖视，A4 1:1
.\chigui.exe eval examples\bearing_6208.chigui --out bearing.dxf --svg bearing.svg --json bearing.json

# 只校验不写图
.\chigui.exe check examples\plate.chigui --json
```

任何断言/尺寸校验失败都会整张图回滚，不会留下半成品文件。

## 3. Sculta 3D 模型 → 二维尺寸图

需要本机有 `sculta` 命令（在 PATH 中，或设置环境变量 `SCULTA_BIN` 指向可执行文件）。

```powershell
# 轴承 6208 三维模型 → 主/右/俯三视图 + 外包络尺寸；--sheet A4 自动选择合适比例（本模型为 1:2）
.\chigui.exe sculta examples\bearing_6208.sculta --sheet A4 --views front,right,top --bbox-dims --title "name=深沟球轴承 6208,number=CG-6208-001,material=GCr15,author=chigui,date=2026-12-29" --out bearing3d.dxf --svg bearing3d.svg

# 指定比例、标题栏、圆孔自动标注
.\chigui.exe sculta examples\bearing_6208.sculta --sheet A4 --sheet-scale 2 --circle-dims --title "name=深沟球轴承 6208,number=CG-6208-001,material=GCr15,author=chigui,date=2026-12-29" --out bearing3d.dxf --svg bearing3d.svg
```

说明：

- 支持 `.sculta`、`.glb`、`.stl`、`.obj` 输入。
- `--views` 可组合 `front,back,left,right,top,bottom`；`--sections 0,10` 按 Z 值切剖视并自动填充剖面线。
- `--sheet` 给定时若省略 `--sheet-scale`，会自动在 `1:1, 1:2, 1:5, 1:10, 1:20, 1:50, 1:100` 中选能放进图框绘图区的最小比例。
- 示例 `examples\flange.chigui` 与 `examples\10hole_block.chigui` 的 `project` 语句指向完整源码仓库里的外部模型（`../sculta/...`、`../models/...`），在单独解压的发布包里无法直接运行；它们的最终图纸已附在完整仓库的 `out/` 目录。发布包内直接运行 `plate.chigui`、`bearing_6208.chigui`、`bearing_6208.sculta` 即可。

## 4. 作为 MCP 服务给 AI 助手使用

```powershell
# 限制 MCP 只能读写指定工作目录（可重复 --root 添加多个目录）
.\chigui.exe mcp --root .\drawings
```

工具：`chigui_eval`、`chigui_inspect`、`chigui_export`、`chigui_tx`、`chigui_sculta`。行分隔 JSON-RPC 2.0，stdin/stdout 通信。不加 `--root` 时保持兼容的“按当前目录解析相对路径、不限制目录”行为；加 `--root` 后，越界路径（含 `../` 逃逸）返回 `isError: true`。

## 5. 输出格式与规模

- **DXF R2010（AC1024）**：UTF-8，`$INSUNITS=4` 毫米，模型空间 1:1 真实尺寸；原生 `DIMENSION`、`HATCH`、`INSERT` 块、图层/线型。
- **SVG 1.1**：紧包围盒，或 A0–A4 图框 + 标题栏整页版式；尺寸文字居中在尺寸线上，圆尺寸带圆外双箭头指向圆周、30° 斜向引出到空白区肩线。
- **JSON**：图元/图层/包围盒/警告摘要，便于自动化核对。
- 退出码：`0` 成功、`1` 语法/求值/IO、`2` 用法或参数、`3` 严格校验/断言失败。
- 详细语言、制图规则与架构见 `README.md`；变更记录见 `CHANGELOG.md`。