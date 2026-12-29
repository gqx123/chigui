# AGENTS.md — 尺规 Chigui 1.0.0 工作约定

面向在本仓库继续开发的 AI/人类协作者。当前为 CLI 正式发布版（`1.0.0`），发布包在 `dist/chigui.zip`（展开目录 `dist/chigui/`），用户上手文档见 `QUICKSTART.md`，变更记录见 `CHANGELOG.md`。

## 硬约束

- **所有源码、示例、测试、产物只写在本仓库目录内**，不要写到仓库外的其他目录（Rust 工具链缓存 `%USERPROFILE%\.cargo` 与外部 sculta CLI 属本机既有安装，不在此限）。
- **仓库内不得出现本机绝对路径**（如 Windows 盘符路径、类 Unix 系统的用户家目录路径）：文档、脚本、示例、测试、配置一律使用相对路径或环境变量（`SCULTA_BIN`、`CHIGUI_BIN`、`$env:USERPROFILE`、`$env:TEMP`）。`tests/acceptance.py` 第 9 项会扫描并拦截。
- 目录可能含中文，链接必须用 `rust-lld`：`.cargo/config.toml` 已写死 `rustflags = ["-C", "linker=rust-lld"]`，不要覆盖 `RUSTFLAGS` 回默认 linker（GNU ld 会报 `cannot open output file`）。
- 每次新开 PowerShell 先准备 PATH（在仓库根目录执行）：
  `$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"`；若 sculta 不在 PATH，设置 `$env:SCULTA_BIN` 或在 `project`/CLI 用 `bin=` / `--bin`。

## 常用命令

```powershell
cargo build --release                        # target\release\chigui.exe（约 0.76 MB）
cargo test --workspace                       # 28 项单测，0 warning
python tests\acceptance.py                   # 67 项黑盒验收（DXF 审计/回滚/确定性/性能/MCP --root/圆孔引出线/自动图纸比例/路径卫生）
python scripts\package.py                    # 构建 dist/chigui/ 与 dist/chigui.zip，并跑包内 verify.py
.\target\release\chigui.exe eval examples\plate.chigui --out out\plate.dxf --svg out\plate.svg
.\target\release\chigui.exe eval examples\flange.chigui --out out\flange.dxf --svg out\flange.svg
.\target\release\chigui.exe eval examples\10hole_block.chigui --out out\10孔定位块.dxf --svg out\10孔定位块.svg --json out\10孔定位块.json
.\target\release\chigui.exe eval examples\bearing_6208.chigui --out out\bearing_6208.dxf --svg out\bearing_6208.svg --json out\bearing_6208.json
.\target\release\chigui.exe check <script> --json
.\target\release\chigui.exe spec             # 语言规范 JSON
.\target\release\chigui.exe sculta examples\bearing_6208.sculta --sheet A4 --views front,right,top --bbox-dims --out out\bearing_3d_views.dxf --svg out\bearing_3d_views.svg
.\target\release\chigui.exe mcp --root .     # MCP + 工作区限制
```

## 架构地图

| crate | 职责 | 关键文件 |
| --- | --- | --- |
| `chigui-core` | 纯内核：单位/几何/样式/图元、标注几何（`dim.rs`）、查询、填充裁剪、文档 `Drawing`/`Session`（checkpoint/rollback/undo/limits）、校验 `validate.rs`、lint | `doc.rs`（`add_item` 检查层存在 + limits）、`limits.rs`、`dim.rs`（机械制图：线性尺寸文字在尺寸线上方/左侧字头朝左；`radial_dir`；`dim_dia` 机械制图为过圆心的斜向尺寸线+圆外双箭头由外向内指圆周+对侧尾线+径向引出到 elbow+水平肩线+文字在肩线上方（`dim_rad` 单箭头）；圆尺寸自动/显式方向若落在距水平/垂直 ±10° 内会被 `safe_radial_angle` 旋到相邻 45°；`est_text_w` 估算字宽） |
| `chigui-dxf` | DXF R2010 `AC1024` UTF-8 写出；原生 `DIMENSION`/`HATCH`/`INSERT`/块；`render_dxf(d, &DxfOptions)` | `src/lib.rs`（仅模型空间，1:1；径向引出线带 flag 128、块内文字 `HAlign::Middle`） |
| `chigui-svg` | SVG 写出；紧包围盒或 A0–A4 图纸版式（图框+标题栏+`sheet_fit_warning`） | `src/lib.rs`（尺寸文字 `text-anchor="middle"`） |
| `chigui-bridge` | 3D→2D：`mesh.rs`（GLB/STL/OBJ）、`sculta.rs`（调 `sculta` CLI：GLB 场景、截面 DXF 带 `--to-unit mm`）、`project.rs`（正投影 HLR/圆拟合 `is_round_path`/`fit_circle`/重合线段去重/合并链）、`lib.rs`（`ScultaOptions`、`annotate_view` 圆孔分组/引出线、剖视闭环去重、两遍布局、自动标注、自动剖面线、`label_scale`/`spacing`） | `lib.rs`、`project.rs` |
| `chigui-lang` | Chigui-Pipe：lexer → 求值器 `Exec` → `validate_drawing` → lint；`project` 语句；断言/回滚 | `src/lib.rs`（`run_script_with`） |
| `chigui-cli` | `chigui.exe`：eval/check/spec/sculta/project/mcp/version/help；退出码映射 `diag_exit_code`；`SPEC_JSON`（版本须与 `Cargo.toml` workspace.package 同步）；MCP 工具 schema；`mcp --root` 路径限制（`canonical_for_check` / `confined_path`）；`sculta --sheet` 自动 ISO 比例（`build_sculta_drawing` 按 1:1/1:2/1:5/1:10/1:20/1:50/1:100 试排直到 `sheet_fit_warning` 为空） | `src/main.rs` |

## 设计不变量（改动时保持）

1. **一条脚本 = 一张图**：先完整执行并 `validate_drawing`，之后才写输出文件；任何错误直接返回，不落盘（回滚语义）。
2. **退出码**：0 成功；1 语法/求值/IO；2 用法/参数；3 严格不变量/断言（`assert`、`dim_mismatch`、`degenerate_geometry`、`non_finite`、`undefined_layer/linetype/block`、`invalid_text`）。新增诊断码时同步 `diag_exit_code` 与 `SPEC_JSON.diagnostics`。
3. **确定性**：输出不得含时间戳/随机数/哈希顺序；`BTreeMap` 遍历顺序即输出顺序；改完跑 `tests\acceptance.py` 的确定性项。
4. **limits**：数值以 `chigui-core/src/limits.rs` 为准，且与 `SPEC_JSON.limits` 一致。
5. **undo 快照成本**：`Session::begin_step` 仅在 `track_history` 为真时记录；`run_script_with` 只在脚本 token 含 `undo` 时开启，否则整图快照导致 O(n²)（1 万图元会从 ~0.1 s 变 10 s+）。
6. **Sculta 桥接只经 CLI 与标准格式交互**（GLB / 截面 DXF / JSON），不链接 Sculta 源码（GPL 隔离）。坐标约定：前视 X-Z、俯视 X-Y、右视 Y-Z；顶视深度 `(x, y, -z)`、仰视 `(x, -y, +z)`（HLR 中 depth 越小越靠近观察者）；GLB 米 ×1000 → mm。投影后重合线段先按量化端点去重（薄板上下边、合并实体共面边会重合），剖视闭环按量化顶点集合去重。
7. **中文路径**：不要引入依赖外部链接器/系统库的 crate；目前仅依赖 `serde_json`（bridge + CLI）。
8. **机械制图标准标注**：
   - 线性尺寸数字在尺寸线上：水平尺寸文字在尺寸线上方居中（`offset` 正负都不改变在线上方）；垂直尺寸在尺寸线左侧、`text_rot=90` 字头朝左（不随两点顺序翻转）；对齐/旋转采用 `readable_angle` 并把文字放在可读方向的上方。文字中心 = 尺寸线中点 + 上法向 × (`text_gap + 0.5 × 字高`)。
   - 所有 `dim_dia` / `dim_rad`（含大圆）一律圆外引出线 callout，**不允许圆内文字**：同直径圆先分组（`n×Φd`，直径显示前清理投影小数噪声）。**直径**尺寸线过圆心且禁止水平/垂直：两箭头在圆**外**、由外向内指向圆心（箭尖在直径两端圆周、箭底在圆外），线在两端越过箭底留尾线 `diameter_tail(r, ah) = max(0.5r, 1.5ah)`，另一侧沿径向引到 `elbow` 再折水平肩线；**半径**为单箭头指弧 + 径向引到 elbow + 水平肩线。**所有圆尺寸方向避开水平/垂直**：`safe_radial_angle` 把距 0/90/180/270° ±10° 内的方向旋到相邻 45°；`radial_dir` 返回校正后的方向，`radial_graphics` 与 DXF 原生标注必须共用它。`elbow` 未给出时自动放在圆外沿 `angle` 方向（距离 `r + max(auto_callout_lead(r, th), 1.6×箭头)`，其中 `auto_callout_lead = max(1.15r, 2×字高)`）；显式 elbow 在圆内或离圆周小于 `1.6×箭头` 会被推到圆外，水平/垂直方向保持距离旋转到 45°。**Sculta 桥接**：所有圆组从视图左/右侧空白边距按 **30° 向下斜线**引出（`elbow = rep + dist*(±cos30, -sin30)`，`dist = max(dx0/cos30, r + auto_callout_lead(r, th))`）；同组候选圆按靠外侧优先、同列取最下排优先，若该候选 `elbow` 与同侧已有标注纵向间距 `< 1.9×字高` 则换下一个候选，全部冲突才沿同一斜线继续下移 `2×字高/sin30`。`dim.rs::push_shoulder` 与 `bridge/lib.rs` 的留白估算必须一致：`pad = max(0.45×字高, text_gap)`、肩线长 `字宽 + 2×pad`、文字中心 `(elbow.x ± (0.5×字宽+pad), elbow.y + 0.5×字高 + text_gap)`；桥接按 `text_gap ≈ 0.8/3.5×字高`、`箭头 ≈ 2.5/3.5×字高` 估算，并把 `elbow`、肩线、文字和 `tail_end` 都计入 union bbox。新增字段要同步 `entity.rs` 的 translate/rotate/scale/mirror 与 `own_bbox`、`doc.rs::entity_bbox_xy`、DXF/SVG 渲染。
9. **两遍布局**：视图/剖视先在局部坐标生成几何+全部标注并求并集 bbox，再整体平移；调整间距（`view_gap` 默认 5% 较大边、剖视行距 8%、外包络尺寸留白 `offset=1.6×gap`、字高 `max(ext×0.032, 3.5)` 或 `3.5×label_scale`）后要用 A4 1:50 flange 复核无 `sheet_fit_warning`。

## 验证流程（提交前）

```powershell
cargo test --workspace
cargo build --release
python tests\acceptance.py
python scripts\package.py --skip-build
```

发版/打包约定：`scripts/package.py` 只写 `dist/`；打包时会校验 `cargo` 版本与 `chigui.exe version` 一致、扫描包内文本禁止本机绝对路径、在展开目录运行 `verify.py`，并生成确定性 zip 与 `SHA256SUMS.txt`。版本号变更时同步 `Cargo.toml`、`crates/chigui-cli/src/main.rs` 的 `SPEC_JSON.version`、`README.md`、`CHANGELOG.md` 与验收脚本中的版本断言。

若改动涉及图形外观：用无头 Edge 把 SVG 转成 PNG 人工核对（`--headless=new --disable-gpu --hide-scrollbars --user-data-dir="$env:TEMP\edge_shot" --window-size=1140,820 --screenshot=out.png <SVG 的 file URL>`，SVG 路径按 URI 编码并优先用新的临时 user-data-dir 避免旧进程占用）。图标检查时同时看 DXF 的匿名标注块，确认文字居中、箭头/引线/肩线位置正确。

## 已知未做（按方案 backlog）

DXF paperspace 图框/标题栏；角度标注；自定义线型 `[实长,空长]`；`def` 宏/管道/import/AST 独立模块；`auto_dim chain`；隐藏线虚线输出；更丰富的 lint（文字重叠、未闭合填充、外围总尺寸缺失提示）；`.sculta` 在无 `sculta` CLI 时的兜底解析；GUI/Web 界面、PDF/PNG 直接导出、DWG。（MCP `--root` 已实现，不再属于未做项。）