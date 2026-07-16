# exifwatermark

为图片添加 EXIF 信息水印的命令行工具。在图片底部绘制边框，内含相机型号、镜头、光圈、焦段、快门、ISO、拍摄时间等信息，同时支持写入图片文件的 EXIF 数据区域。

**纯 Rust 实现**，无需安装 `exiftool`、`ImageMagick` 等外部依赖，开箱即用。

## 安装

### 系统依赖

**无需任何系统依赖！** 所有功能（EXIF 读写、RAW 解码、字体检测）均由纯 Rust crate 实现。

唯一需要的是系统中安装字体（Windows/macOS 自带，Linux 需安装字体包如 `noto-fonts-cjk`）。

```bash
# Linux 用户如需中文水印字体
sudo pacman -S noto-fonts-cjk    # Arch
sudo apt install fonts-noto-cjk  # Debian/Ubuntu
sudo dnf install google-noto-cjk-fonts  # Fedora
```

### 编译

```bash
cargo build --release
```

### 跨平台发布

通过 [GitHub Releases](https://github.com/wangs0129/exifwatermark/releases) 下载预编译二进制：

| 平台 | 架构 |
|------|------|
| Linux | x86_64, aarch64 |
| macOS | x86_64, aarch64 (Apple Silicon) |
| Windows | x86_64, aarch64 |

## 用法

```
exifwatermark <INPUT> [COMMAND]

Commands:
  add     添加水印
  remove  移除水印
  show    查看 EXIF 信息
```

### 添加水印

```bash
# 基本用法（自动检测字体，自适应字号和边框高度）
exifwatermark photo.jpg add

# 指定输出文件
exifwatermark photo.jpg add -o watermarked.jpg

# 原地覆盖原文件
exifwatermark photo.jpg add --overwrite

# 自定义参数
exifwatermark photo.jpg add \
  --font-size 24 \
  --border-height 60 \
  --color '#000000' \
  --text-color '#ffffff' \
  --opacity 0.8

# 批量处理目录
exifwatermark ./photos/ add

# 递归处理子目录
exifwatermark ./photos/ add -r
```

### 查看 EXIF 信息

```bash
# 格式化展示
exifwatermark photo.jpg show

# JSON 格式输出
exifwatermark photo.jpg show --json

# 查看指定字段
exifwatermark photo.jpg show --field make,model,iso
```

### 移除水印

```bash
# 裁剪边框并移除 EXIF
exifwatermark watermarked.jpg remove

# 原地覆盖
exifwatermark watermarked.jpg remove --overwrite
```

## 选项说明

### `add` 子命令

| 选项 | 默认值 | 说明 |
|------|--------|------|
| `-H, --border-height` | 40 | 边框高度（像素） |
| `--font` | 自动检测 | 字体文件路径 |
| `--font-size` | 16 | 字号（像素），≤16 时自动按图片宽度缩放 |
| `--color` | #000000 | 边框背景色（十六进制） |
| `--text-color` | #ffffff | 文字颜色（十六进制） |
| `--opacity` | 0.7 | 边框透明度（0.0-1.0） |
| `--format` | 原图格式 | 输出格式（jpg/png/webp） |
| `-o, --output` | `_watermarked.ext` | 输出文件路径 |
| `--overwrite` | false | 覆盖原文件 |
| `--exif` | true | 写入 EXIF 数据 |
| `-r, --recursive` | false | 递归处理子目录 |

### 自适应特性

当 `--font-size ≤ 16`（默认）时，程序会根据图片宽度自动计算字号：

```
font_size = clamp(image_width / 50, 20, 150)
```

边框高度也会根据字体大小自动调整（2.0x 字体高度），确保文字完整显示且垂直居中。

## 水印文字格式

```
Canon EOS R5 | RF24-70mm f/2.8 | f/5.6 | 50mm | 1/250 | ISO 400 | 2025:06:15 14:30:22
```

## 支持的文件格式

- **输入**: JPEG, PNG, WebP, GIF, BMP, TIFF, NEF, CR2, CR3, RAF, ORF, SR2, DNG, ARW, RAW
- **输出**: JPEG, PNG, WebP, GIF, BMP, TIFF

RAW 格式（NEF/CR2/ARW 等）通过 `rawler` crate 纯 Rust 解码，无需 ImageMagick。

## 架构

```
src/
├── main.rs          # 入口 + 子命令分发
├── cli.rs           # CLI 参数定义（clap derive）
├── watermark.rs     # 水印绘制核心（ab_glyph 文字渲染 + rawler RAW 解码）
├── exif.rs          # EXIF 读写（little_exif 纯 Rust 实现）
├── font.rs          # 系统字体扫描（fontdb 跨平台）
├── batch.rs         # 批量处理逻辑
├── error.rs         # 错误类型
└── tests.rs         # 单元测试
```

## 依赖

| Crate | 用途 | 许可 |
|-------|------|------|
| `little_exif` | 纯 Rust EXIF 读写 | MIT/Apache-2.0 |
| `rawler` | 纯 Rust RAW 解码 | LGPL-2.1 |
| `fontdb` | 跨平台字体扫描 | MIT |
| `ab_glyph` | 字体渲染 | MIT |
| `image` | 图片编解码 | MIT/Apache-2.0 |
| `clap` | CLI 解析 | MIT |

## 许可证

GNU GPL v3.0
