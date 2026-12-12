# exifwatermark — Agent notes

## 项目概述

Linux/macOS/Windows：**CLI + Tauri GUI** 并存。共用底层库在图片底部嵌入全宽毛玻璃 EXIF 水印条（不改变画布尺寸），三区布局展示机身型号、品牌 Logo/文字、曝光参数与日期；可选写回 EXIF。

| 项 | 现状 |
|----|------|
| 布局 | Cargo workspace：`crates/exifwatermark`（lib）+ `crates/exifwatermark-cli` + `apps/gui`（Tauri 2 + Svelte） |
| 语言 | Rust 2021 |
| EXIF | `little_exif`（纯 Rust，**无** exiftool） |
| 图片 | `image` + `ab_glyph` |
| RAW | `rawler`（**无** ImageMagick） |
| 字体 | `fontdb`（路径或族名） |
| CLI | `clap` v4 derive + 运行时 i18n 覆盖 help |
| GUI | Tauri 2 + SvelteKit；command 调 lib |
| i18n | `EnUs`/`EnGb` / `ZhHans`/`ZhHant`（`zh_TW`·`zh_HK`）/ `FrFr`/`FrCa` / `RuRu`（CLI help） |

---

## 环境依赖

### 系统

- 字体包（Linux CJK：`noto-fonts-cjk` 等）
- **不需要** exiftool、ImageMagick
- GUI：Node.js + `cargo tauri`（已装 tauri-cli 即可）

### Rust crates

见各 crate 的 `Cargo.toml`。核心无 clap；CLI 才依赖 clap。

---

## 目录结构

```
Cargo.toml                 # workspace
crates/
├── exifwatermark/         # 共享库（无 clap）
│   └── src/
│       ├── lib.rs
│       ├── watermark.rs   # WatermarkSettings / WatermarkOpts / add_watermark_with_opts
│       ├── exif.rs
│       ├── font.rs
│       ├── batch.rs
│       ├── error.rs
│       └── tests.rs
└── exifwatermark-cli/     # CLI 薄壳 → bin 名 exifwatermark
    └── src/
        ├── main.rs
        ├── cli.rs
        └── i18n.rs
apps/gui/                  # Tauri + Svelte
├── src/                   # SvelteKit 前端
└── src-tauri/             # Rust 壳；depends on exifwatermark lib
```

可选资源：`logo/`（品牌 Logo 等）。

---

## CLI 要点

```
cargo build -p exifwatermark-cli --release
./target/release/exifwatermark [OPTIONS] [INPUT] [COMMAND]
```

- 默认命令：无子命令时等同 `add`
- `-L, --lang / --locale`：界面语言（帮助与状态信息）
- `--list-fonts`：列字体族
- `add`：毛玻璃水印；`-H 0` 自动面板高度；`--logo`；`--font` / `--font-brand`；`--opacity` / `--blur-radius`；`-o`
- `remove`：按 `-H` 裁底；`show`：文本/JSON EXIF

Locale 解析（`crates/exifwatermark-cli/src/i18n.rs`）：
1. argv `--lang` / `-L` / `--locale`
2. `EXIFWATERMARK_LANG`
3. `LC_ALL` / `LC_MESSAGES` / `LANG`

地区映射：
- `en`/`en-US` → `EnUs`；`en-GB`/`en-AU`/… → `EnGb`
- `zh`/`zh_CN`/`zh-Hans` → `ZhHans`；`zh_TW`/`zh_HK`/`zh_MO`/`zh-Hant` → `ZhHant`
- `fr`/`fr-FR`/`fr-BE` → `FrFr`；`fr-CA` → `FrCa`
- `ru`/`ru-RU` → `RuRu`

---

## GUI 要点

```bash
cd apps/gui
npm install
npm run tauri dev          # 或：cargo tauri dev（在 apps/gui）
npm run tauri build        # 桌面安装包；与 CLI Release 分开发布
```

Tauri commands（`apps/gui/src-tauri/src/lib.rs`）：
- `list_fonts`
- `read_exif`
- `prepare_preview` / `preview_watermark`：解码一次并缓存降采样图（最长边 960），预览不写盘、不写 EXIF
- `add_watermark` ← `WatermarkSettings` + `OutputOptions`（含 format）
- `add_watermark_batch` / `add_watermark_paths` / `list_batch_images`：批量；进度事件 `batch-progress`

GUI 控件对齐 CLI：`opacity`/`blur`/`border-*`/`font-size*` 滑块+数值框；字体下拉（可筛选）+ `.ttf/.otf` 文件选择；Logo / 输入 / 输出走系统文件对话框。`add_watermark` 用 `spawn_blocking`，前端显示 Saving… 遮罩。滑块防抖约 130ms 触发预览。批量：文件夹或多选，可选递归与输出目录。

不要让 GUI `Command::new("exifwatermark")` 调 CLI。

### 磁盘 / `target`

Workspace 共用根目录 `target/`，debug 产物容易到数 GB。需要腾空间时：`cargo clean`（或只删 `target/debug`）。GUI 的 `node_modules` 由 `apps/gui/.gitignore` 忽略。

---

## 水印实现要点（lib `watermark.rs`）

1. `compute_effective_sizes`：自动字号 ≈ `width/48`（clamp 20–80）；面板高度约 `2.35×` 行高
2. `draw_sony_panel`：采样底边 → 降采样模糊 → 暗色罩 → 短羽化 + 顶高光；输出不透明 RGB
3. `render_sony_watermark` 三区：左型号 · 中 Logo/品牌字 · 右参数+日期
4. CJK 拉丁校准：`scale_for_visual_height` / `latin_cap_bounds`

---

## 实现/修改约定

- 改 CLI 文案：同步 `crates/exifwatermark-cli/src/i18n.rs` 各语言键
- 新增 clap 字段：在 `localize_args` 的 id 匹配表中登记
- 核心逻辑只改 `crates/exifwatermark`；CLI/GUI 只做适配
- 水印入口：`WatermarkSettings` → `WatermarkOpts::from_settings` → `add_watermark_with_opts`；预览：`load_preview_source` → `render_preview_jpeg`
- 不要重新引入 exiftool/magick 依赖（除非用户明确要求）
- README / 本文件与代码行为保持一致

---

## 验证

```bash
cargo test -p exifwatermark
cargo build -p exifwatermark-cli --release
./target/release/exifwatermark --lang zh add --help
cd apps/gui && npm run tauri dev
```

## 发布（v0.4+）

1. 版本号同步：workspace / crates / `apps/gui/package.json` / `tauri.conf.json`（当前 **0.4.0**）
2. Push 到 `main` → CI 编 CLI（6 目标）+ GUI（Linux deb/rpm/AppImage、Windows msi、macOS dmg）
3. GitHub → **Publish release**（带 tag，如 `v0.4.0`）→ `publish-release` 把上述产物挂到 Release

macOS 用 `macos-latest`（Apple Silicon）；Intel CLI 在同机交叉编译。dmg 未签名时用户可能需右键「打开」。Windows ARM GUI 不在矩阵里。

---

## 许可证

GNU GPL v3.0
