# 更新记录

## 1.0.0（2026-12-29）— CLI 正式发布版

首个正式发布版本：单文件命令行工具 `chigui.exe`（约 0.76 MB），无需运行时依赖。

### 核心能力

- **通用二维精确尺寸图引擎**：Chigui-Pipe 脚本输入 → 严格校验 → 失败回滚（不写任何文件）→ DXF R2010（AC1024 / UTF-8 / mm / 原生 DIMENSION + HATCH）与 SVG 1.1（紧包围盒或 A0–A4 图框 + 标题栏）。
- **机械制图标准标注**：线性尺寸文字在尺寸线上方/左侧；直径尺寸过圆心且避开水平/垂直，圆外双箭头由外向内指向圆周并带尾线，径向引出到视图外空白区折水平肩线、文字在肩线上方；半径尺寸单箭头引出；圆孔自动分组（`4×Φ500`）。
- **Sculta 3D 配套出图**：`chigui sculta` / `project` 读取 `.sculta`、`.glb`、`.stl`、`.obj`，正投影三视图（消隐、圆/弧还原、重合线段去重）、按 Z 截面切剖视、自动剖面线、自动外包络尺寸与圆孔 Φ 标注，两遍布局保证标注不越界。
- **CLI 命令**：`eval`、`check`（别名 `lint`）、`spec`、`sculta`（别名 `project`）、`mcp`、`version`、`help`。
- **MCP 服务**（stdio 行分隔 JSON-RPC 2.0）：`chigui_eval`、`chigui_inspect`、`chigui_export`、`chigui_tx`、`chigui_sculta`。

### 相对 0.1.0 的改进

- 新增 `chigui mcp --root DIR`（可重复）：所有 MCP 工具的文件读取/写入路径限制在指定工作区内，越界路径（含 `../` 逃逸）返回 `isError: true`；非法 `--root` 以退出码 2 报错。
- 新增 `chigui sculta --sheet A4` 自动图纸比例：省略 `--sheet-scale` 时在 `1:1, 1:2, 1:5, 1:10, 1:20, 1:50, 1:100` 中自动选取能放入图框的最小比例（例如轴承 6208 三视图自动选 `1:2`），并同步尺寸/标签比例。
- 新增轴承示例：`examples/bearing_6208.chigui`（纯 2D 端面视图 + A-A 剖视）与 `examples/bearing_6208.sculta`（Sculta 三维模型，内圈/外圈回转体 + 8 粒钢球实例阵列）。
- CLI 帮助信息重写，补充参数、自动比例规则、退出码与输出格式说明。
- 版本号统一提升到 `1.0.0`（`Cargo.toml` 与 `chigui spec` 一致）；清理全部编译告警（含测试编译告警）。
- 验收扩展到 **67 项**（新增 MCP `--root` 4 项、版本/spec/help 3 项、自动图纸比例与对应 DXF 审计 2 项）；按文件逐项对比 0.1.0 的 58 项全部保留。
- 新增发布打包与开箱自检：`scripts/package.py` 生成 `dist/chigui/` 与 `dist/chigui.zip`；包内 `verify.py` 纯标准库自检；新增 `QUICKSTART.md`。

### 保留的已知限制

- DXF 仅模型空间 1:1（图框/标题栏在 SVG 图框版式中实现）；角度标注未实现；自定义线型仅 5 种内置；HLR 只输出可见轮廓（不出虚线）；文字宽度为估算而非真实字体度量；`.sculta` 输入依赖本机 `sculta` CLI。