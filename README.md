# exifwatermark

为照片添加 **EXIF 信息水印**：在图片底部嵌入全宽毛玻璃面板，三区布局展示机身型号、品牌 Logo/文字、曝光参数与拍摄时间。可选写回 EXIF。

**纯 Rust** 核心库 + **CLI** / **Tauri+Svelte GUI** 薄壳并存，跨平台，无需 `exiftool` / ImageMagick。

## 功能概览

- **嵌入式毛玻璃条**：不改变画布尺寸，底部全宽面板（模糊 + 暗色罩 + 顶边高光）
- **三区布局**：左型号 · 中品牌 Logo/文字 · 右参数 + 日期
- **品牌 Logo**：`--logo` 或按 Make 自动查找 `Nikon.png` 等
- **自定义字体**：路径或字体族名（`--font` / `--font-brand`）
- **RAW**：NEF/CR2/ARW 等经 `rawler` 解码
- **国际化**：地区文案册 `en-US` / `en-GB` / 简体 / 繁体（`zh_TW`·`zh_HK`）/ `fr-FR` / `fr-CA` / `ru-RU`
- **GUI 实时预览**：最长边 960 的缓存图上画毛玻璃，不走完整导出
- **批量**：目录 + `-r` + `-d/--output-dir`；GUI 可选文件夹或多选文件

## 安装

### 系统依赖

无需 exiftool / ImageMagick。需系统字体（Linux 建议安装 CJK 字体）：

```bash
sudo pacman -S noto-fonts-cjk          # Arch
sudo apt install fonts-noto-cjk        # Debian/Ubuntu
sudo dnf install google-noto-cjk-fonts # Fedora
```

### 编译 CLI

```bash
cargo build -p exifwatermark-cli --release
./target/release/exifwatermark --help
```

### GUI（Tauri + Svelte）

与 CLI **分开发布**；共用 `crates/exifwatermark` 库。

```bash
cd apps/gui
npm install
npm run tauri dev      # 开发
npm run tauri build    # 桌面安装包
```

### 预编译包

[GitHub Releases](https://github.com/wangs0129/exifwatermark/releases)（当前 **v0.4.0**）：

- **CLI**：Linux / macOS / Windows（x86_64、aarch64）压缩包
- **GUI**：Linux（`.deb` / `.rpm` / AppImage）、Windows（`.msi`）、macOS（`.dmg`）

## 用法

```
exifwatermark [OPTIONS] [INPUT] [COMMAND]
```

| 命令 | 说明 |
|------|------|
| `add`（默认） | 添加毛玻璃 EXIF 水印 |
| `remove` | 裁掉底部面板，可选清 EXIF |
| `show` | 查看 EXIF |

### 添加水印

```bash
# 基本用法（默认命令可省略 add）
exifwatermark photo.jpg
exifwatermark photo.jpg add

# 完整选项：字体、品牌字体、Logo、毛玻璃、输出
exifwatermark photo.jpg add -o out.png \
  --opacity 0.5 --blur-radius 2 \
  --font "Cascadia Code" --font-brand "Fira Code" \
  --logo logo/Nikon.png

# 批量 / 递归 / 覆盖；-d 指定输出目录
exifwatermark ./photos add -r --overwrite
exifwatermark ./photos add -r -d ./out --format jpg

# 列出字体族
exifwatermark --list-fonts
```

### 查看 / 移除

```bash
exifwatermark photo.jpg show
exifwatermark photo.jpg show --json
exifwatermark photo.jpg show -f make,model,iso

exifwatermark watermarked.jpg remove -H 68
exifwatermark watermarked.jpg remove --overwrite
```

### 界面语言

每种语言 1–3 个**地区文案册**（不是笼统一个 `zh` / `en`）：

| 文案册 | 匹配的 locale / 变体 |
|--------|----------------------|
| English (US) | `en`, `en-US`, … |
| English (UK/AU) | `en-GB`, `en-UK`, `en-AU`, `en-NZ`, … |
| 简体中文 | `zh`, `zh-CN`, `zh-Hans`, `zh_SG`, … |
| **繁體中文** | `zh-TW`, `zh_HK`, `zh_MO`, `zh-Hant`, … |
| Français (FR) | `fr`, `fr-FR`, `fr-BE`, `fr-CH`, … |
| Français (CA) | `fr-CA` |
| Русский | `ru`, `ru-RU`, … |

```bash
# 简体 / 繁体（台湾、香港）
exifwatermark --lang zh --help
exifwatermark --lang zh_TW add --help
exifwatermark --lang zh_HK add --help

# 英 / 法 / 俄地区变体
exifwatermark --lang en_GB add --help
exifwatermark --lang fr_CA photo.jpg add --help
exifwatermark -L ru_RU photo.jpg show

# 或环境变量
export LANG=zh_TW.UTF-8
export EXIFWATERMARK_LANG=zh_HK
```

## `add` 选项

| 选项 | 默认 | 说明 |
|------|------|------|
| `-H, --border-height` | `0`（自动） | 面板高度（px）；`0` 按字号紧凑计算 |
| `--border-side` | 自动 | 三区内边距 |
| `--font` | 自动 | 正文：文件路径或字体族 |
| `--font-brand` | 衬线优先 | 中区品牌文字字体 |
| `--font-size` | `12` | ≤16 时按图宽自动缩放 |
| `--font-size-brand` | 随面板 | 品牌文字字号（有 Logo 时忽略） |
| `--logo` | 按 Make 查找 | 品牌 Logo（PNG/WebP） |
| `--logo-tint` | off | Logo 重着色为 `--text-color` |
| `--text-color` | `#ffffff` | 文字颜色 |
| `--opacity` | `0.7` | 毛玻璃罩色强度 |
| `--blur-radius` | `3` | 模糊倍率；`0` 关闭 |
| `--format` | 同输入 | `jpg` / `png` / `webp` |
| `-o, --output` | `*_watermarked.*` | 单文件输出路径 |
| `--overwrite` | false | 覆盖原文件 |
| `--exif` | true | 写回 EXIF |
| `-r, --recursive` | false | 递归目录 |
| `-L, --lang` | 系统 locale | 界面语言（`zh_TW`/`zh_HK` → 繁体） |

详细说明见：

```bash
./target/release/exifwatermark add --help
./target/release/exifwatermark --lang zh add --help
```

## 三区布局

```
┌──────────────────────────────────────────────────────────┐
│  (photo)                                                 │
│                                                          │
│ ░░░░░ frosted glass panel ░░░░░░░░░░░░░░░░░░░░░░░░░░░░░ │
│  Z6_2              [Nikon]         50mm f/2.8 1/250 …    │
│                                      2026.03.16 18:40:32 │
└──────────────────────────────────────────────────────────┘
```

## 支持格式

- **输入**：JPEG, PNG, WebP, GIF, BMP, TIFF, NEF, CR2, CR3, RAF, ORF, SR2, DNG, ARW, RAW  
- **输出**：JPEG, PNG, WebP, GIF, BMP, TIFF  

## 架构

```
crates/exifwatermark/      # 共享库（无 clap）
crates/exifwatermark-cli/  # CLI 薄壳 → bin: exifwatermark
apps/gui/                  # Tauri 2 + Svelte 薄壳
```

CLI 与 GUI 都通过 `WatermarkSettings` → `add_watermark_with_opts` 调库，互不调用。

## 依赖（核心）

| Crate | 用途 |
|-------|------|
| `little_exif` | EXIF 读写 |
| `rawler` | RAW 解码 |
| `fontdb` / `ab_glyph` | 字体与渲染 |
| `image` | 编解码 / 模糊 |
| `clap` | 仅 CLI |
| `tauri` | 仅 GUI |

## 许可证

GNU GPL v3.0
