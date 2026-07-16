# exifwatermark

为图片添加 EXIF 信息水印的命令行工具。在图片底部绘制边框，内含相机型号、镜头、光圈、焦段、快门、ISO、拍摄时间等信息，同时支持写入图片文件的 EXIF 数据区域。

## 安装

### 系统依赖

```bash
# Arch Linux
sudo pacman -S exiftool imagemagick noto-fonts-cjk

# Debian/Ubuntu
sudo apt install libimage-exiftool-perl imagemagick fonts-noto-cjk

# Fedora
sudo dnf install perl-Image-ExifTool ImageMagick google-noto-sans-cjk-fonts
```

### 编译

```bash
cargo build --release
```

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

边框高度也会根据字体大小自动调整，确保文字完整显示且垂直居中。

## 水印文字格式

```
Canon EOS R5 | RF24-70mm f/2.8 | f/5.6 | 50mm | 1/250 | ISO 400 | 2025:06:15 14:30:22
```

## 支持的文件格式

- **输入**: JPEG, PNG, WebP, GIF, BMP, TIFF, NEF, CR2, CR3, RAF, ORF, SR2, DNG, ARW, RAW
- **输出**: JPEG, PNG, WebP, GIF, BMP, TIFF

NEF/RAW 等格式会通过 ImageMagick 自动转换为中间格式处理。

## 架构

```
src/
├── main.rs          # 入口 + 子命令分发
├── cli.rs           # CLI 参数定义（clap derive）
├── watermark.rs     # 水印绘制核心（ab_glyph 文字渲染）
├── exif.rs          # exiftool 调用封装（读/写/移除 EXIF）
├── font.rs          # 系统字体扫描 + 中文字体选择
├── batch.rs         # 批量处理逻辑
├── error.rs         # 错误类型
└── tests.rs         # 单元测试
```

## 许可证

MIT
