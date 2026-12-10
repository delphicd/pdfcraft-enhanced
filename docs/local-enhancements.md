# PdfCraft 本地增强说明

本仓库是上游 [storytold/pdfcraft](https://github.com/storytold/pdfcraft) 的**增强快照**，不是上游官方仓库。

| 项 | 值 |
| --- | --- |
| 上游基线 | `v0.23.2`（提交 `1955e5635`） |
| 本快照内容 | 上游 `v0.23.2` + 本地增强，交付态 |
| 累计改动 | 55 个文件，+7219 / −256（10 个新增文件，0 个删除） |
| 许可 | 与上游一致：MIT OR Apache-2.0（`LICENSE-MIT`、`LICENSE-APACHE`、`NOTICE`、`ATTRIBUTION.*` 原样保留） |
| 可执行体版本串 | 仍是上游的 `0.23.2`（未 bump 版本，区分靠 SHA-256） |

上游的 CI 配置（`.github/`、SonarCloud、CodeRabbit）已从本快照移除：本仓库不跑上游流水线，也不代表上游。

## 1. 增强功能

1. **启动不带控制台窗口**（Windows）
   `apps/pdfcraft/src/main.rs` 用 `#![cfg_attr(windows, windows_subsystem = "windows")]`，debug 构建也不弹控制台。
2. **检查更新开关，默认关闭**
   沿用上游偏好 `update_check_at_start`，本构建的全新配置默认**不联网**检查更新；已有配置里带该键的沿用它自己的旧值，不覆写。
   入口：首选项 ▸ 常规；无界面用 `ui.set update_check_at_start=true|false` 写、`ui.state` 读。
3. **一键设为默认 PDF 应用**
   打开系统 `ms-settings:defaultapps?fileType=.pdf`；shell 激活在命名工作线程执行，主循环每帧回收，UI 线程不同步调用。
   实现在 `crates/ui-egui/src/platform/default_app.rs`。
4. **全屏显示区域框选**
   手动拖框、文字层自动识别、扫描页像素投影三种取框方式，区域以视图空间页面分数存储、随视图旋转并持久化。
   实现在 `crates/ui-egui/src/canvas/crop.rs`。
5. **界面字体与像素字号**
   枚举本机已装字体（只读字体头与 `name` 表，选中那族才按需读字节；运行时读取，不内嵌、不随包分发），
   支持 Han 风格（黑体/宋体/楷体）、字号偏移、网格对齐，以及 11 档像素字号（11–18、20、22、24）。
   `PDFCRAFT_SYSTEM_FONTS=0` 可整表隐藏。
6. **阅读配色（护眼）**
   在 `crates/render/src/reading.rs` 增加护眼（`#1a1a1a` / `#c7edcc`）与羊皮纸（`#3b2f1c` / `#f4e8cf`）预设，
   并支持自定义底色/文字色：9 条推荐底色、取色器、`#rrggbb` 输入、自动文字色、对比度提示、最多 12 个常用颜色（跨重启保存）。
7. **页面后方背景**
   画布背景可以是跟随主题、纯色或一张图片（可平铺）；长边超 2048 先盒平均折半，解码失败回落“跟随”并明确提示，不假装成功。
   实现在 `crates/ui-egui/src/reading_background.rs`。
8. **页面底色图片**
   护眼底色除纯色外可以是一张图。解码在 `crates/engine/src/reading_image.rs`，像素合成在 `crates/render/src/reading.rs`（不依赖 egui）。
   抠色规则：反预乘后与页面清屏色比三通道最大差，`<= 6` 整块换纸、`> 26` 保留文档内容、中间线性过渡以保住抗锯齿边缘；
   平铺按“一个图片像素 = 一个 PDF point”，拉伸则一张铺满整页。打印预览与透明位图不合成，文档字节不动。

## 2. 贯穿全局的不变量

- **只影响显示**：阅读配色、页面后方背景、页面底色图片都不写 PDF；保存、打印、导出、OCR 拿到的是文档自己的页面。
- **上游语义优先**：与上游行为冲突时采用上游口径。例：上游 0.23.2 把全屏普通右键定为“翻上一页”，
  本增强的页面菜单改到 **Shift + 右键**。
- **不撑爆菜单栏**：新增入口都不进顶部菜单栏（上游有“400pt 窗口里 View 菜单仍可滚”的测试），改走全屏右键菜单、命令面板、偏好卡片与控件通道。
- **设置是不可信输入**：读回时逐条校验，畸形项忽略或回落默认值，不 panic。

## 3. 无界面入口

每一项增强都能不开 GUI 完成（控件通道自上游 0.23.2 起是回环上的 TCP：`--control <端口>` + 64 位十六进制 `--control-token`）。

| 类型 | 名称 |
| --- | --- |
| 命令 id | `view.present_crop_pick` / `_auto` / `_clear`、`view.eye_comfort`、`view.custom_reading_color`、`view.canvas_background_follow` / `_dim` / `_image`、`app.default_pdf_reader` |
| `ui set` 键 | `reading-color`、`reading-color-text`、`reading-swatches`、`canvas-background`、`canvas-background-tile`、`reading-bg-image`、`reading-bg-tile`、`interface-font`、`han-style`、`han-scale`、`han-grid-fit`、`ui-scale`、`update_check_at_start` |
| `ui.state` 字段 | `reading_colors`、`reading_color`、`reading_swatches`、`reading_bg_image`、`reading_bg_tile`、`reading_bg_image_colour`、`canvas_background`、`ui_fonts`、`update_check_at_start` |
| 自动化工具 | `view_reading_colors`（mode 含 `eye-comfort` / `parchment` / `custom`，参数 `text`、`background`、`image`、`image_tile`） |

## 4. 版本谱系

| 交付版 | 内容 |
| --- | --- |
| v9 | 启动不带控制台窗口；一键抵达系统“默认 PDF 应用”设置页 |
| v10 | 把本地功能整体移植到上游 v0.22.0（全屏框选、界面字体、像素字号） |
| v11 | CI 复现并修干净：rustfmt/clippy 1.100、`url` 2.5.9（RUSTSEC-2026-0592） |
| v12 | 护眼配色预设 + 页面后方颜色/图片 + 全屏右键菜单与手势 |
| v13 | 自定义护眼颜色弹窗：推荐底色、预览、常用颜色栏（跨重启） |
| v14 | 全部增强重落到上游 v0.23.2；检查更新开关（默认关）；全屏右键手势归位；全屏菜单命令行随行翻译 |
| v15 | 页面底色可以是图片；护眼那一组进每一处页面右键菜单（窗口模式也能用）；修掉全屏框选后按键翻页失效 |

## 5. 构建

需要 Rust ≥ 1.95（edition 2024）。依赖里的 craft-libs 与 egui 分叉来自 storytold 的 git 仓库，构建时要能访问 GitHub。

```bash
export CARGO_NET_GIT_FETCH_WITH_CLI=true
export CRAFT_FONTS_DIR='<craft-fonts 检出>'   # 可选：嵌入日文等界面字体
export CRAFT_I18N_DIR='<craft-i18n 检出>'     # 可选：嵌入中文词条，提交见 craft-i18n.rev
export CRAFT_I18N_REQUIRED=1                  # 可选：缺词条目录时直接报错，而不是静默只有英文
cargo build --release -p pdfcraft -p pdfcraft-cli
```

环境变量与构建细节见上游文档 [docs/development.md](development.md)。

## 6. 预编译程序与校验

Windows 发布版在 [Releases](../../releases)。本版（v15）：

| 文件 | 大小 | SHA-256 |
| --- | --- | --- |
| `pdfcraft.exe` | 248,440,320 B | `ff09b33cdc4452e4f898229df013126f07740c1cafd88cc9adb94f68a0451bfb` |
| `pdfcraft-cli.exe` | 116,126,208 B | `e67a289ab30e9e7c025ef5a692cf9f3ba6d5d7f4395d230e0126d4e37a546559` |

`pdfcraft.exe` 的 PE 子系统是 `WINDOWS_GUI`（启动不带控制台窗口），`pdfcraft-cli.exe` 是 `WINDOWS_CUI`。

校验：

```bash
sha256sum -c SHA256SUMS
```

## 7. 测试口径

本快照在交付前跑过：`cargo fmt --check --all`（0 差异）、`cargo clippy --workspace --all-targets -- -D warnings`（exit 0）、
`cargo xtask parity` / `layers` / `assets` / `wasm` / `i18n-report`（全绿）、以及各 crate 的 `cargo test`
（ui-egui 集成测试 1655 passed / 0 failed；engine、automation、render、cli、app 合计 2545 passed / 0 failed）。

三条与本增强无关的本机口径：

1. 上游一条“未装 LibreOffice 时提示缺失”的用例，在装了 LibreOffice 的机器上必红（相关文件不在本增强的 diff 里）。
2. 若干上游 UI 用例按英文标签查节点却不自己锁语言，系统语言为中文时会假红；门禁用 `LC_ALL=en_US.UTF-8` 锁定环境。
3. 上游把进程内文档脚本 worker 数写死为 16，默认线程数下并行测试会撞上限；门禁把该步钉成 `--test-threads=4`。

本增强**没有**删除、弱化或 skip 任何上游测试；改动的 3 个上游测试文件是：把“默认开检查更新”的断言换成“默认关”，并追加新用例。

## 8. 已知边界

1. 框选模式下，拖框起点压在可选中文字上时，手势会被文字选择吞掉。
2. 弹窗内的对比度提示与色块选中态只就地更新，没有 live region 播报。
3. 常用颜色栏、页面后方背景、页面底色图片都是应用级设置，不分文档；底色图片记的是路径，换机器或盘没挂时设置保留、本次启动没有纸，并提示是哪个文件读不到。
4. 像素字号可以 `ui.set ui-scale` 写，但没有 `ui.state` 读回键。
5. 页面底色图片是“抠色替换”而不是混合叠加：嵌入照片里与页面底色接近的平涂区域也会被换掉，软边只减轻、不消除；
   锁定的 egui 分叉没有混合模式，所以图片不会透过文字显示。
6. 部分上游命令绑定行的文字不走翻译（命令表存英文原词），本增强自己的全屏菜单已改为读 `i18n::menu_label`。

## 9. 升级到新的上游版本

本仓库是快照，没有上游历史。升级方式：取新的上游 `vX.Y.Z` 源码树，把上面第 1 节的增强按文件落点重放，
再跑第 7 节的检查。逐轮的技术细节与实测记录不在本仓库内。
