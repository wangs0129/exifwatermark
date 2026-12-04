# exifwatermark — Agent notes

## 项目概述

Linux/macOS/Windows 下的 CLI：在图片**底部嵌入**全宽毛玻璃 EXIF 水印条（不改变画布尺寸），三区布局展示机身型号、品牌 Logo/文字、曝光参数与日期；可选写回 EXIF。

| 项 | 现状 |
|----|------|
| 语言 | Rust 2021 |
| EXIF | `little_exif`（纯 Rust，**无** exiftool） |
| 图片 | `image` + `ab_glyph` |
| RAW | `rawler`（**无** ImageMagick） |
| 字体 | `fontdb`（路径或族名） |
| CLI | `clap` v4 derive + 运行时 i18n 覆盖 help |
| i18n | `EnUs`/`EnGb` / `ZhHans`/`ZhHant`（`zh_TW`·`zh_HK`）/ `FrFr`/`FrCa` / `RuRu` |

---

## 环境依赖

### 系统

- 字体包（Linux CJK：`noto-fonts-cjk` 等）
- **不需要** exiftool、ImageMagick

### Rust crates（见 `Cargo.toml`）

`clap`, `image`, `ab_glyph`, `little_exif`, `rawler`, `fontdb`, `serde`/`serde_json`, `anyhow`, `walkdir`, `chrono`, …

---

## 目录结构

```
src/
├── main.rs        # 入口；detect_lang → localize_command → 子命令
├── cli.rs         # Cli / AddArgs / RemoveArgs / ShowArgs
├── i18n.rs        # 文案表 + locale 解析 + clap help 本地化
├── watermark.rs   # 毛玻璃面板、三区文字/Logo、RAW demosaic
├── exif.rs        # ExifData 读写与格式化
├── font.rs        # resolve_font / resolve_brand_font / list_font_families
├── batch.rs       # 找图与批量 add
├── error.rs
└── tests.rs
```

可选资源：仓库根目录 `Nikon.png`（测试用品牌 Logo，32×32）。

---

## CLI 要点

```
exifwatermark [OPTIONS] [INPUT] [COMMAND]
```

- 默认命令：无子命令时等同 `add`
- `-L, --lang / --locale`：界面语言（帮助与状态信息）
- `--list-fonts`：列字体族
- `add`：毛玻璃水印；`-H 0` 自动面板高度；`--logo`；`--font` / `--font-brand`；`--opacity` / `--blur-radius`；`-o`
- `remove`：按 `-H` 裁底；`show`：文本/JSON EXIF

详细参数与完整示例已写入各语言 `long_help` / `after_help`，验证：

```bash
cargo build --release
./target/release/exifwatermark --help
./target/release/exifwatermark --lang zh add --help      # 简体
./target/release/exifwatermark --lang zh_TW add --help   # 繁体（台湾）
./target/release/exifwatermark --lang zh_HK add --help   # 繁体（香港）
./target/release/exifwatermark --lang en_GB add --help
./target/release/exifwatermark --lang fr_CA --help
./target/release/exifwatermark --lang ru_RU add --help
```

Locale 解析（`src/i18n.rs`）：
1. argv `--lang` / `-L` / `--locale`
2. `EXIFWATERMARK_LANG`
3. `LC_ALL` / `LC_MESSAGES` / `LANG`

地区映射：
- `en`/`en-US` → `EnUs`；`en-GB`/`en-AU`/… → `EnGb`
- `zh`/`zh_CN`/`zh-Hans` → `ZhHans`；`zh_TW`/`zh_HK`/`zh_MO`/`zh-Hant` → `ZhHant`
- `fr`/`fr-FR`/`fr-BE` → `FrFr`；`fr-CA` → `FrCa`
- `ru`/`ru-RU` → `RuRu`

---

## 水印实现要点（`watermark.rs`）

1. `compute_effective_sizes`：自动字号 ≈ `width/48`（clamp 20–80）；面板高度约 `2.35×` 行高（小于早期 2.8× 外扩条）
2. `draw_sony_panel`：采样底边 → 降采样模糊 → 暗色罩 → 短羽化 + 顶高光；输出不透明 RGB
3. `render_sony_watermark` 三区：
   - 左：型号（字号约面板 36%，拉丁字形高度校准）
   - 中：`--logo` / 自动 `<Brand>.png`，否则品牌文字
   - 右：参数一行 + 日期一行
4. CJK 字体拉丁偏小：`scale_for_visual_height` / `latin_cap_bounds` 按 `H` 实测校准

---

## 实现/修改约定

- 改 CLI 文案：同步 `src/i18n.rs` 的 `en`/`en_gb`/`zh_hans`/`zh_hant`/`fr`/`fr_ca`/`ru` 键（`add.*`、`arg.*`、`msg.*`…）
- 新增 clap 字段：在 `localize_args` 的 id 匹配表中登记
- 不要重新引入 exiftool/magick 依赖（除非用户明确要求）
- README / 本文件与代码行为保持一致
- 水印核心走 `WatermarkOpts` + `add_watermark_with_opts`（无 clap）；CLI 只做参数适配。GUI 计划与 CLI 并存时复用同一入口，下一步再拆 `lib`/`bin`

## GUI（计划中）

- 与 CLI **并存**，共享 `watermark` / `exif` / `font` / `batch`
- 尚未选型框架；动手前先 `src/lib.rs` 抽出库，`main` 变薄 bin
- UI 设置应对齐 `WatermarkOpts`（opacity / blur / font / logo / …）

---

## 验证

```bash
cargo build --release
cargo test
./target/release/exifwatermark --lang en add --help
./target/release/exifwatermark test.jpg add -o /tmp/out.png \
  --opacity 0.5 --blur-radius 2 \
  --font "Cascadia Code" --font-brand "Fira Code" \
  --logo Nikon.png
./target/release/exifwatermark test.jpg show
```

---

## 许可证

GNU GPL v3.0
