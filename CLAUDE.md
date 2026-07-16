# exifwatermark — CLAUDE.md

## 项目概述

一个 Linux 下的命令行工具，为图片添加 EXIF 信息水印：在图片底部绘制一个可配置的边框，内含相机型号、镜头、光圈、焦段、快门、ISO、拍摄时间等信息。同时支持将相同信息写入图片文件的 EXIF 数据区域。

**语言**: Rust  
**EXIF 操作**: 调用 `exiftool` 命令行工具（系统依赖）  
**图片处理**: `image` crate + `ab_glyph` 字体渲染  
**CLI 框架**: `clap` v4  

---

## 环境依赖

### 系统依赖（用户需预先安装）
- `exiftool` (Phil Harvey's exiftool) — EXIF 读写
- `imagemagick` — NEF/RAW 格式转换（`magick` 命令）
- 中文字体（如 `noto-fonts-cjk`）— 水印文字渲染

### Rust Crate 依赖
| Crate | 用途 |
|-------|------|
| `clap` (v4, derive feature) | CLI 参数解析 |
| `image` (0.25, 启用 jpeg/png/webp/features) | 图片加载/保存 |
| `ab_glyph` (0.2) | 字体加载与文字渲染 |
| `ab_glyph_rasterizer` | 光栅化后端 |
| `serde` + `serde_json` | exiftool JSON 输出解析 |
| `anyhow` | 错误处理 |
| `glob` 或 `walkdir` | 批量处理目录 |
| `chrono` | 日期格式化 |

---

## 架构设计

```
src/
├── main.rs          # 入口 + clap 子命令分发
├── cli.rs           # CLI 定义（Args, Subcommands）
├── watermark.rs     # 水印绘制核心逻辑
├── exif.rs          # exiftool 调用封装（读/写 EXIF）
├── font.rs          # 系统字体扫描 + 中文字体选择
├── batch.rs         # 批量处理逻辑
└── error.rs         # 自定义错误类型
```

---

## 实现步骤

### Step 1: 项目初始化
- `cargo init --bin exifwatermark`
- 配置 `Cargo.toml`，添加上述依赖
- 设置 `.gitignore`（不含 `.venv/`，这是 Rust 项目，Python venv 仅用于临时验证）

### Step 2: CLI 框架 (`cli.rs`)
使用 clap derive 定义子命令：

```
exifwatermark <command> [options] <file|directory>

Commands:
  add       添加水印（默认命令）
  remove    移除水印边框和 EXIF 水印信息
  show      查看图片的 EXIF 信息
```

`add` 子命令选项：
- `--border-height, -H <px>` — 边框高度（默认 40）
- `--font <path>` — 字体文件路径（自动检测系统字体）
- `--font-size <px>` — 字号（默认 12）
- `--color <hex>` — 边框背景色（默认 #000000）
- `--text-color <hex>` — 文字颜色（默认 #ffffff）
- `--opacity <0-1>` — 边框透明度（默认 0.7）
- `--format <ext>` — 输出格式（jpg/png/webp，默认与原图一致）
- `--overwrite` — 原地覆盖原文件（默认生成新文件 `*_watermarked.ext`）
- `--exif` — 同时写入 EXIF 数据区域（默认开启）

### Step 3: EXIF 模块 (`exif.rs`)
封装 `std::process::Command` 调用 exiftool：

```rust
// 读取 EXIF → JSON 输出 → serde 反序列化
fn read_exif(path: &Path) -> Result<ExifData>

// 写入 EXIF → 构造 exiftool 命令
fn write_exif(path: &Path, fields: &[ExifField]) -> Result<()>

// 移除特定 EXIF 标签
fn remove_exif_tags(path: &Path, tags: &[&str]) -> Result<()>
```

需要提取的 EXIF 字段：
- Make（制造商）
- Model（型号）
- LensModel（镜头型号）
- ApertureValue / FNumber（光圈）
- FocalLength（焦距）
- ShutterSpeedValue / ExposureTime（快门）
- ISO / ISOSpeedRatings（感光度）
- DateTimeOriginal（拍摄时间）

### Step 4: 字体模块 (`font.rs`)
扫描系统字体目录查找中文字体：

```rust
fn find_chinese_fonts() -> Vec<PathBuf>
fn select_best_font(candidates: &[PathBuf]) -> PathBuf
```

扫描路径：
- `/usr/share/fonts/`
- `~/.local/share/fonts/`
- `~/.fonts/`

优先级：Noto Sans CJK > Source Han Sans > WQY > SimSun

### Step 5: 水印绘制模块 (`watermark.rs`)
核心流程：

```rust
fn add_watermark(input: &Path, output: &Path, opts: &WatermarkOpts) -> Result<()> {
    // 1. 加载原图（JPEG/PNG/WebP 直接用 image crate；NEF/RAW 先用 magick 转 PNG）
    let img = load_image(input)?;

    // 2. 读取 EXIF 数据
    let exif = read_exif_fields(input)?;

    // 3. 构建边框：在图片底部追加 border_height 像素的黑色条
    let mut watermarked = extend_bottom(&img, opts.border_height)?;

    // 4. 用 ab_glyph 渲染文字到边框区域
    let font = load_font(&opts.font_path)?;
    render_watermark_text(&mut watermarked, &font, &exif, &opts)?;

    // 5. 保存输出图片
    save_image(&watermarked, output)?;

    // 6. 如果 --exif，调用 exiftool 写入 EXIF 数据
    if opts.write_exif {
        write_exif(output, &exif)?;
    }

    Ok(())
}
```

文字布局：单行或自动换行，居中显示，格式如：
```
Canon EOS R5 | RF24-70mm f/2.8 | f/5.6 | 50mm | 1/250s | ISO 400 | 2025:06:15 14:30:22
```

### Step 6: 批量处理 (`batch.rs`)
```rust
fn batch_process(dir: &Path, opts: &BatchOpts) -> Result<Vec<ProcessingResult>> {
    // 遍历目录，对每个支持的图片文件调用 add_watermark
    // 跳过已加水印的文件（可选）
    // 汇总成功/失败统计
}
```

### Step 7: 移除水印 (`remove`)
- 裁剪掉底部边框区域，恢复原图尺寸
- 调用 exiftool 移除之前写入的 EXIF 水印字段

### Step 8: 查看信息 (`show`)
- 调用 exiftool 读取并格式化展示图片 EXIF 信息

### Step 9: 错误处理与测试
- 完善的 `Result<T, AppError>` 错误链
- 单元测试：字体检测、EXIF 字段解析
- 集成测试：实际图片加水印 → 验证输出文件存在且可打开

---

## NEF/RAW 格式处理策略

由于 `image` crate 不支持 NEF，采用以下方案：

1. **检测格式**：通过文件扩展名或 magic bytes 判断
2. **NEF/RAW 转换**：调用 `magick input.nef output.png` 转换为中间格式
3. **处理完成后**：如需保存为原格式，再用 `magick` 转回

这样复用系统已有的 ImageMagick，无需引入复杂的 RAW 解码 crate。

---

## 验证方式

1. `cargo build` 编译通过
2. `cargo test` 单元测试通过
3. 实际测试：
   ```bash
   # 加水印
   ./target/debug/exifwatermark add test.jpg
   # 查看水印效果
   feh test_watermarked.jpg
   
   # 查看 EXIF
   ./target/debug/exifwatermark show test.jpg
   exiftool test.jpg
   
   # 批量处理
   ./target/debug/exifwatermark add --overwrite ./photos/
   
   # NEF 支持
   ./target/debug/exifwatermark add test.nef
   ```
