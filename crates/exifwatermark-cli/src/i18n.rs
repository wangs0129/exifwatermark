//! Lightweight CLI / message localization with regional variants.
//!
//! | Catalog   | Tags |
//! |-----------|------|
//! | EnUs      | `en`, `en-US` |
//! | EnGb      | `en-GB`, `en-UK`, `en-AU` |
//! | ZhHans    | `zh`, `zh-CN`, `zh-Hans`, `zh-SG` |
//! | ZhHant    | `zh-TW`, `zh-HK`, `zh-MO`, `zh-Hant` |
//! | FrFr      | `fr`, `fr-FR`, `fr-BE`, `fr-CH` |
//! | FrCa      | `fr-CA` |
//! | RuRu      | `ru`, `ru-RU` |

use clap::Command;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    EnUs,
    EnGb,
    ZhHans,
    ZhHant,
    FrFr,
    FrCa,
    RuRu,
}

impl Lang {
    /// BCP-47-ish tag for the active catalog (GUI / config; covered by unit tests).
    #[allow(dead_code)]
    pub fn code(self) -> &'static str {
        match self {
            Lang::EnUs => "en-US",
            Lang::EnGb => "en-GB",
            Lang::ZhHans => "zh-Hans",
            Lang::ZhHant => "zh-Hant",
            Lang::FrFr => "fr-FR",
            Lang::FrCa => "fr-CA",
            Lang::RuRu => "ru-RU",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_variants_map_correctly() {
        assert_eq!(parse_lang_tag("zh"), Some(Lang::ZhHans));
        assert_eq!(parse_lang_tag("zh_CN"), Some(Lang::ZhHans));
        assert_eq!(parse_lang_tag("zh-Hans"), Some(Lang::ZhHans));
        assert_eq!(parse_lang_tag("zh_SG.UTF-8"), Some(Lang::ZhHans));
        assert_eq!(parse_lang_tag("zh_TW"), Some(Lang::ZhHant));
        assert_eq!(parse_lang_tag("zh_HK"), Some(Lang::ZhHant));
        assert_eq!(parse_lang_tag("zh_MO"), Some(Lang::ZhHant));
        assert_eq!(parse_lang_tag("zh-Hant"), Some(Lang::ZhHant));
        assert_eq!(parse_lang_tag("en"), Some(Lang::EnUs));
        assert_eq!(parse_lang_tag("en-US"), Some(Lang::EnUs));
        assert_eq!(parse_lang_tag("en_GB"), Some(Lang::EnGb));
        assert_eq!(parse_lang_tag("en-AU"), Some(Lang::EnGb));
        assert_eq!(parse_lang_tag("fr"), Some(Lang::FrFr));
        assert_eq!(parse_lang_tag("fr-FR"), Some(Lang::FrFr));
        assert_eq!(parse_lang_tag("fr_BE"), Some(Lang::FrFr));
        assert_eq!(parse_lang_tag("fr_CA"), Some(Lang::FrCa));
        assert_eq!(parse_lang_tag("ru"), Some(Lang::RuRu));
        assert_eq!(parse_lang_tag("ru_RU"), Some(Lang::RuRu));
        assert_eq!(parse_lang_tag("C"), None);
        assert_eq!(Lang::ZhHant.code(), "zh-Hant");
        assert_eq!(Lang::FrCa.code(), "fr-CA");
        assert_eq!(Lang::EnGb.code(), "en-GB");
    }
}

static LANG: OnceLock<Lang> = OnceLock::new();

pub fn set_lang(lang: Lang) {
    let _ = LANG.set(lang);
}

pub fn lang() -> Lang {
    *LANG.get().unwrap_or(&Lang::EnUs)
}

/// Normalize language / region tags onto a regional catalog.
pub fn parse_lang_tag(raw: &str) -> Option<Lang> {
    let s = raw.trim().to_lowercase().replace('_', "-");
    if s.is_empty() || s == "c" || s.starts_with("c.") {
        return None;
    }
    // Strip encoding: "zh-tw.utf-8" → "zh-tw"
    let s = s.split('.').next().unwrap_or(&s);
    let parts: Vec<&str> = s.split('-').filter(|p| !p.is_empty()).collect();
    let primary = parts.first().copied().unwrap_or("");
    let region = parts.get(1).copied().unwrap_or("");

    match primary {
        "zh" | "chinese" => Some(classify_chinese(&parts)),
        "cn" => Some(Lang::ZhHans),
        "tw" | "hk" | "mo" if parts.len() == 1 => Some(Lang::ZhHant),
        "fr" | "french" => Some(match region {
            "ca" => Lang::FrCa,
            _ => Lang::FrFr, // fr, fr-FR, fr-BE, fr-CH, …
        }),
        "ru" | "russian" => Some(Lang::RuRu),
        "en" | "english" => Some(match region {
            "gb" | "uk" | "au" | "nz" | "ie" => Lang::EnGb,
            _ => Lang::EnUs, // en, en-US, …
        }),
        _ => {
            if s.contains("hant") || s.contains("traditional") {
                Some(Lang::ZhHant)
            } else if s.contains("hans") || s.contains("simplified") {
                Some(Lang::ZhHans)
            } else {
                None
            }
        }
    }
}

/// Decide Simplified vs Traditional from a split tag like ["zh","tw"] / ["zh","hans"].
fn classify_chinese(parts: &[&str]) -> Lang {
    // Explicit script subtags win
    for p in parts.iter().skip(1) {
        if *p == "hant" || p.starts_with("hant") {
            return Lang::ZhHant;
        }
        if *p == "hans" || p.starts_with("hans") {
            return Lang::ZhHans;
        }
    }
    // Region subtags
    for p in parts.iter().skip(1) {
        match *p {
            // Traditional regions
            "tw" | "hk" | "mo" | "hant" => return Lang::ZhHant,
            // Simplified regions
            "cn" | "sg" | "my" | "hans" => return Lang::ZhHans,
            _ => {}
        }
    }
    // Bare `zh` → Simplified (most common CLI default)
    Lang::ZhHans
}

/// Peek argv for `-L` / `--lang` before full clap parse.
pub fn lang_from_argv(args: &[String]) -> Option<Lang> {
    let mut i = 1;
    while i < args.len() {
        let a = &args[i];
        if a == "--" {
            break;
        }
        if a == "-L" || a == "--lang" || a == "--locale" {
            if let Some(v) = args.get(i + 1) {
                return parse_lang_tag(v);
            }
        }
        if let Some(v) = a.strip_prefix("--lang=") {
            return parse_lang_tag(v);
        }
        if let Some(v) = a.strip_prefix("--locale=") {
            return parse_lang_tag(v);
        }
        i += 1;
    }
    None
}

pub fn detect_lang() -> Lang {
    if let Some(l) = lang_from_argv(&std::env::args().collect::<Vec<_>>()) {
        return l;
    }
    for key in ["EXIFWATERMARK_LANG", "LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(v) = std::env::var(key) {
            if let Some(l) = parse_lang_tag(&v) {
                return l;
            }
        }
    }
    Lang::EnUs
}

/// Translate a UI / help key for the active language.
pub fn t(key: &str) -> &'static str {
    t_lang(lang(), key)
}

pub fn t_lang(lang: Lang, key: &str) -> &'static str {
    match lang {
        Lang::EnUs => en(key),
        Lang::EnGb => en_gb(key).unwrap_or_else(|| en(key)),
        Lang::ZhHans => zh_hans(key).unwrap_or_else(|| en(key)),
        Lang::ZhHant => zh_hant(key)
            .or_else(|| zh_hans(key))
            .unwrap_or_else(|| en(key)),
        Lang::FrFr => fr(key).unwrap_or_else(|| en(key)),
        Lang::FrCa => fr_ca(key).or_else(|| fr(key)).unwrap_or_else(|| en(key)),
        Lang::RuRu => ru(key).unwrap_or_else(|| en(key)),
    }
}

fn en(key: &str) -> &'static str {
    match key {
        // App
        "app.about" => "Add an EXIF info watermark bar to photos (frosted glass, three-zone layout)",
        "app.long_about" => "\
exifwatermark draws a slim frosted-glass panel at the bottom of an image and fills it with \
camera metadata in a three-zone layout: model (left), brand logo/text (center), \
exposure + date (right). Pure Rust — no exiftool or ImageMagick required.\n\n\
Language: auto from LANG / --lang — regional catalogs en-US/en-GB, zh-Hans/zh-Hant (zh_TW, zh_HK), fr-FR/fr-CA, ru-RU.",
        "app.after_help" => "\
Examples:
  # Minimal
  exifwatermark photo.jpg add

  # Full options (fonts, logo, frost, output)
  exifwatermark photo.jpg add -o out.png \\
    --opacity 0.5 --blur-radius 2 \\
    --font \"Cascadia Code\" --font-brand \"Fira Code\" \\
    --logo Nikon.png

  # Batch
  exifwatermark ./photos add -r --overwrite

  # EXIF / fonts / languages
  exifwatermark photo.jpg show --json
  exifwatermark --list-fonts
  exifwatermark --lang zh_TW add --help
  exifwatermark --lang en_GB add --help
  exifwatermark --lang fr_CA add --help

Key options (see also: add --help):
  -o, --output FILE     Write result here (single file). Else *_watermarked.*
  --font PATH|FAMILY    Left/right text face (e.g. \"Cascadia Code\")
  --font-brand …        Centre brand-text face when no logo (e.g. \"Fira Code\")
  --logo FILE           Centre logo PNG/WebP; else auto <Make>.png
  --opacity 0.0–1.0     Dark wash on frost (default 0.7; try 0.5 for lighter)
  --blur-radius N       Blur multiplier (default 3; 0=off; try 2 with opacity 0.5)

Environment:
  EXIFWATERMARK_LANG   Override UI language (en_US|en_GB|zh_CN|zh_TW|zh_HK|fr_FR|fr_CA|ru_RU|…)
  LANG / LC_MESSAGES   Used when --lang is omitted
",
        "arg.input" => "Input image file or directory",
        "arg.input.long" => "Path to a single image or a directory of images. Optional only with --list-fonts.",
        "arg.list_fonts" => "List installed font families and exit",
        "arg.list_fonts.long" => "Print every font family discovered via fontdb, then exit. Useful before choosing --font / --font-brand.",
        "arg.lang" => "UI language / region (en_US, en_GB, zh_CN, zh_TW, zh_HK, fr_FR, fr_CA, ru_RU, …)",
        "arg.lang.long" => "\
Force help & status language. Regional catalogs:\n\
  en, en-US                 → English (US)\n\
  en-GB, en-UK, en-AU       → English (UK/AU)\n\
  zh, zh-CN, zh-Hans, zh_SG → Simplified Chinese\n\
  zh-TW, zh_HK, zh_MO, zh-Hant → Traditional Chinese\n\
  fr, fr-FR, fr-BE, fr-CH   → French (France/EU)\n\
  fr-CA                     → French (Canada)\n\
  ru, ru-RU                 → Russian\n\
If omitted: EXIFWATERMARK_LANG, then LC_ALL / LC_MESSAGES / LANG.",

        // Commands
        "cmd.add" => "Add frosted-glass EXIF watermark",
        "cmd.add.long" => "\
Embed a full-width frosted panel and render three-zone EXIF text/logo without changing canvas size.\n\
Tune appearance with --font / --font-brand / --logo, frost with --opacity / --blur-radius, and write with -o.",
        "cmd.remove" => "Remove bottom panel (crop) and optional EXIF tags",
        "cmd.remove.long" => "Crop the bottom border_height pixels and optionally strip watermark-related EXIF tags.",
        "cmd.show" => "Show EXIF fields for an image",
        "cmd.show.long" => "Print camera Make/Model/lens/exposure/ISO/date, as text or JSON.",

        // add
        "add.border_height" => "Panel height in px (0 = auto from font/image size)",
        "add.border_height.long" => "Height of the bottom frosted panel in pixels. 0 (default) picks a compact height from the auto font size so two text lines fit. Explicit values are respected but raised if they would clip glyphs.",
        "add.border_top" => "Top margin inside the panel logic (usually leave unset)",
        "add.border_top.long" => "Optional top border used only by legacy expand modes. Embedded frosted panel ignores this (leave unset).",
        "add.border_side" => "Horizontal padding of the three zones (0 = auto)",
        "add.border_side.long" => "Left/right inset for model / logo / params. 0 auto-scales from panel height (~12%).",
        "add.font" => "--font: body typeface (file path or family; auto CJK/sans if omitted)",
        "add.font.long" => "\
LEFT zone (camera model) + RIGHT zone (exposure + date).\n\
Accepts:\n\
  • a font file: .ttf / .otf / .ttc path\n\
  • a family name from --list-fonts (e.g. \"Cascadia Code\", \"Noto Sans CJK SC\")\n\
Omitted → automatic CJK-capable / sans-serif system font.\n\
Does not affect centre brand text (see --font-brand) or a drawn --logo.\n\
Example: --font \"Cascadia Code\"",
        "add.font_brand" => "--font-brand: centre brand-text typeface (path or family; default serif)",
        "add.font_brand.long" => "\
CENTRE zone when no logo image is drawn (brand text such as SONY / Nikon).\n\
Same forms as --font: file path or family name (e.g. \"Fira Code\").\n\
When --logo (or auto <Brand>.png) succeeds, brand text is not drawn — this flag is unused.\n\
Omitted → prefer a serif face for a classic brand look.\n\
Example: --font-brand \"Fira Code\"",
        "add.font_size" => "Body font size hint (≤16 ⇒ auto-scale with image width)",
        "add.font_size.long" => "If ≤16 (default 12), size is auto: roughly image_width/48 clamped to 20–80, then fitted to the panel. If >16, that pixel size is used as the base hint.",
        "add.font_size_brand" => "Center brand text size (default ~panel-relative)",
        "add.font_size_brand.long" => "Optional explicit size for center brand text. Ignored when a logo image is drawn.",
        "add.logo" => "--logo: centre brand image (PNG/WebP); else auto <Brand>.png",
        "add.logo.long" => "\
CENTRE zone logo. Prefer PNG/WebP with alpha.\n\
Example: --logo Nikon.png\n\
If omitted, searches the current directory and next to the binary for names derived\n\
from EXIF Make (Nikon.png, SONY.png, Canon.png, …). If none found, falls back to\n\
brand text rendered with --font-brand.\n\
--logo-tint recolors RGB to --text-color while keeping alpha (white mark on dark frost).",
        "add.logo_tint" => "Recolor logo to --text-color (keep alpha)",
        "add.logo_tint.long" => "When set, logo RGB is replaced by --text-color while preserving alpha — useful for white marks on dark frost. Default keeps original logo colors.",
        "add.color" => "Reserved solid border color (hex), default #000000",
        "add.color.long" => "Legacy solid-fill color. The frosted panel mainly uses blur + wash; this is kept for compatibility.",
        "add.text_color" => "Watermark text color (hex), default #ffffff",
        "add.text_color.long" => "Color for model / brand text / params / date (and logo when --logo-tint).",
        "add.opacity" => "--opacity: dark wash strength 0.0–1.0 (default 0.7)",
        "add.opacity.long" => "\
How strongly the cool dark wash covers the blurred strip (0.0–1.0, default 0.7).\n\
The panel itself is opaque RGB (not a see-through overlay); opacity only tunes wash vs blur.\n\
  • 0.3–0.5 → lighter glass, more blur colour shows (e.g. --opacity 0.5)\n\
  • 0.7     → default balanced Sony-style dark frost\n\
  • 0.9–1.0 → near-black bar, maximum text contrast\n\
Works together with --blur-radius (blur first, then wash).",
        "add.blur_radius" => "--blur-radius: frost blur multiplier (default 3; 0 = no blur)",
        "add.blur_radius.long" => "\
Multiplies the auto blur sigma derived from panel height (default 3 = neutral).\n\
Pipeline: sample bottom strip → downscale → Gaussian blur → upscale → dark wash (--opacity).\n\
  • 0 → no blur (flat / solid-looking bar)\n\
  • 2 → slightly sharper frost (pairs well with --opacity 0.5)\n\
  • 3 → default soft glass\n\
  • 5+ → heavier frost (slower)\n\
Example: --blur-radius 2",
        "add.format" => "Output format: jpg|png|webp (default: same as input)",
        "add.format.long" => "Force encoder format. When omitted, the extension of -o / the input file is used.",
        "add.overwrite" => "Overwrite the input file instead of writing *_watermarked.*",
        "add.overwrite.long" => "In-place write. Without this flag, output defaults to <stem>_watermarked.<ext> (or -o).",
        "add.exif" => "Copy/write EXIF onto the output (default: on)",
        "add.exif.long" => "After saving pixels, write Make/Model/lens/exposure tags onto the output via little_exif.",
        "add.recursive" => "Recurse into subdirectories when INPUT is a directory",
        "add.recursive.long" => "Walk the tree with walkdir and process every supported image. Non-recursive mode only reads the top-level directory.",
        "add.output" => "-o/--output: write watermarked file here (single-file mode)",
        "add.output.long" => "\
Explicit output path for one input file.\n\
  • Extension picks the encoder if --format is omitted (.png / .jpg / .webp, …)\n\
  • Without -o and without --overwrite → <stem>_watermarked.<ext> beside the input\n\
  • Directory / batch mode: ignored unless the path is a directory (then used as --output-dir)\n\
  • Prefer --output-dir / -d for folders\n\
Example: -o out.png",
        "add.output_dir" => "-d/--output-dir: write batch results into this directory",
        "add.output_dir.long" => "\
When INPUT is a folder (or several files), write each result as <stem>_watermarked.<ext>\n\
inside DIR (created if missing). With --overwrite, files are still written in place.\n\
Example: exifwatermark ./photos add -r -d ./out",

        // remove
        "remove.border_height" => "Pixels to crop from the bottom (default 40)",
        "remove.border_height.long" => "Must match the panel height that was added. Auto-sized panels may need a measured value.",
        "remove.exif" => "Also strip watermark-related EXIF tags (default: on)",
        "remove.exif.long" => "After cropping, remove tags previously written by the add command.",
        "remove.overwrite" => "Overwrite input instead of writing *_cropped.*",
        "remove.overwrite.long" => "In-place crop. Otherwise writes <stem>_cropped.<ext>.",
        "remove.recursive" => "Recurse when INPUT is a directory",
        "remove.recursive.long" => "Process every supported image under the directory tree.",

        // show
        "show.json" => "Print EXIF as pretty JSON",
        "show.json.long" => "Machine-readable dump of the parsed ExifData struct.",
        "show.field" => "Comma-separated fields: make,model,lens,aperture,focal_length,shutter,iso,date",
        "show.field.long" => "Only print the listed fields (one per line). Unknown names warn on stderr.",

        // runtime
        "msg.input_required" => "INPUT is required (or use --list-fonts)",
        "msg.no_images" => "No image files found in",
        "msg.watermark_added" => "Watermark added",
        "msg.removing" => "Removing watermark from",
        "msg.saved_cropped" => "Saved cropped image to",
        "msg.exif_removed" => "EXIF watermark tags removed",
        "msg.img_too_small" => "Warning: Image too small to have a border",
        "msg.batch_failed" => "Batch processing failed",
        "msg.find_failed" => "Failed to find image files",
        "msg.list_fonts_failed" => "Failed to list fonts",
        "msg.read_exif_failed" => "Failed to read EXIF data",
        "msg.unknown_field" => "Unknown field",
        "msg.no_exif" => "(No EXIF data found)",
        "msg.exif_header" => "EXIF Data for",
        "msg.output_dir" => "Output directory",

        _ => "???",
    }
}

/// British / AU English — spelling & a few phrasings; falls back to `en`.
fn en_gb(key: &str) -> Option<&'static str> {
    Some(match key {
        "app.about" => {
            "Add an EXIF info watermark bar to photos (frosted glass, three-zone layout)"
        }
        "add.color" => "Reserved solid border colour (hex), default #000000",
        "add.color.long" => {
            "Legacy solid-fill colour. The frosted panel mainly uses blur + wash; kept for compatibility."
        }
        "add.text_color" => "Watermark text colour (hex), default #ffffff",
        "add.text_color.long" => {
            "Colour for model / brand text / params / date (and logo when --logo-tint)."
        }
        "add.logo_tint" => "Recolour logo to --text-color (keep alpha)",
        "add.logo_tint.long" => {
            "When set, logo RGB is replaced by --text-color while preserving alpha — useful for white marks on dark frost. Default keeps original logo colours."
        }
        "add.format" => "Output format: jpg|png|webp (default: same as input)",
        "add.overwrite" => "Overwrite the input file instead of *_watermarked.*",
        "add.opacity.long" => "\
How strongly the cool dark wash covers the blurred strip (0.0–1.0, default 0.7).\n\
The panel itself is opaque RGB (not a see-through overlay); opacity only tunes wash vs blur.\n\
  • 0.3–0.5 → lighter glass, more blur colour shows (e.g. --opacity 0.5)\n\
  • 0.7     → default balanced Sony-style dark frost\n\
  • 0.9–1.0 → near-black bar, maximum text contrast\n\
Works together with --blur-radius (blur first, then wash).",
        "msg.watermark_added" => "Watermark added",
        "arg.lang" => {
            "UI language / region (en_US, en_GB, zh_CN, zh_TW, zh_HK, fr_FR, fr_CA, ru_RU, …)"
        }
        _ => return None,
    })
}

fn zh_hans(key: &str) -> Option<&'static str> {
    Some(match key {
        "app.about" => "为照片添加 EXIF 信息水印条（毛玻璃、三区布局）",
        "app.long_about" => "\
exifwatermark 在图片底部嵌入全宽毛玻璃面板，并以三区布局绘制拍摄信息：左侧机身型号、中间品牌 Logo/文字、右侧曝光参数与日期。纯 Rust 实现，无需 exiftool 或 ImageMagick。\n\n\
界面语言：根据 LANG / --lang 自动选择。中文区分简繁：zh_CN/zh-Hans 为简体，zh_TW/zh_HK/zh_MO 为繁体；另有 en、fr、ru 及地区变体。",
        "app.after_help" => "\
示例:
  # 最简
  exifwatermark photo.jpg add

  # 完整选项（字体、Logo、毛玻璃、输出）
  exifwatermark photo.jpg add -o out.png \\
    --opacity 0.5 --blur-radius 2 \\
    --font \"Cascadia Code\" --font-brand \"Fira Code\" \\
    --logo Nikon.png

  # 批量
  exifwatermark ./photos add -r --overwrite

  exifwatermark photo.jpg show --json
  exifwatermark --list-fonts
  exifwatermark --lang zh_TW add --help
  exifwatermark --lang en_GB add --help
  exifwatermark --lang fr_CA add --help

常用选项（详见 add --help）:
  -o, --output FILE     单文件输出路径；否则写 *_watermarked.*
  --font PATH|FAMILY    左/右区正文字体（如 \"Cascadia Code\"）
  --font-brand …        无 Logo 时中区品牌文字字体（如 \"Fira Code\"）
  --logo FILE           中区 Logo；省略则按 Make 自动找 <Brand>.png
  --opacity 0.0–1.0     毛玻璃暗色罩强度（默认 0.7；0.5 更透）
  --blur-radius N       模糊倍率（默认 3；0=关；可与 opacity 0.5 配 2）

环境变量:
  EXIFWATERMARK_LANG   强制界面语言 (en_US|en_GB|zh_CN|zh_TW|zh_HK|fr_FR|fr_CA|ru_RU|…)
  LANG / LC_MESSAGES   未指定 --lang 时使用
",
        "arg.input" => "输入图片文件或目录",
        "arg.input.long" => "单个图片路径，或包含图片的目录。仅与 --list-fonts 共用时可省略。",
        "arg.list_fonts" => "列出系统字体族后退出",
        "arg.list_fonts.long" => "通过 fontdb 枚举本机字体族并打印，便于选择 --font / --font-brand。",
        "arg.lang" => "界面语言/地区（en_US、en_GB、zh_CN、zh_TW、zh_HK、fr_FR、fr_CA、ru_RU…）",
        "arg.lang.long" => "\
强制帮助与状态信息的语言。地区文案册：\n\
  en, en-US                 → 英语（美式）\n\
  en-GB, en-UK, en-AU       → 英语（英式/澳）\n\
  zh, zh-CN, zh-Hans, zh_SG → 简体中文\n\
  zh-TW, zh_HK, zh_MO, zh-Hant → 繁体中文\n\
  fr, fr-FR, fr-BE, fr-CH   → 法语（法国/欧陆）\n\
  fr-CA                     → 法语（加拿大）\n\
  ru, ru-RU                 → 俄语\n\
省略时依次读取 EXIFWATERMARK_LANG、LC_ALL、LC_MESSAGES、LANG。",
        "cmd.add" => "添加毛玻璃 EXIF 水印",
        "cmd.add.long" => "\
在不改变画布尺寸的前提下，嵌入全宽毛玻璃条并绘制三区 EXIF 文字/Logo。\n\
常用：--font / --font-brand / --logo 控制字体与标志；--opacity / --blur-radius 调节毛玻璃；-o 指定输出。",
        "cmd.remove" => "裁掉底部面板并可选清除 EXIF",
        "cmd.remove.long" => "从底部裁剪 border_height 像素，并可移除 add 写入的相关 EXIF 标签。",
        "cmd.show" => "显示图片 EXIF 字段",
        "cmd.show.long" => "以文本或 JSON 打印厂商/型号/镜头/曝光/ISO/日期等。",
        "add.border_height" => "面板高度（像素；0 = 按字号/图幅自动）",
        "add.border_height.long" => "底部毛玻璃条高度。默认 0：根据自动字号紧凑计算，保证两行文字能放下。显式指定时若过小会抬高以免裁切字形。",
        "add.border_top" => "面板顶部边距（一般无需设置）",
        "add.border_top.long" => "旧版外扩边框用。当前嵌入式毛玻璃可忽略。",
        "add.border_side" => "三区水平内边距（0 = 自动）",
        "add.border_side.long" => "左/中/右区域相对左右边缘的缩进。0 时约为面板高度的 12%。",
        "add.font" => "--font：正文字体（文件路径或字体族；省略则自动选 CJK/无衬线）",
        "add.font.long" => "\
用于【左区】机身型号与【右区】曝光参数/日期。\n\
可接受：\n\
  • 字体文件路径：.ttf / .otf / .ttc\n\
  • --list-fonts 列出的族名（如 \"Cascadia Code\"、\"Noto Sans CJK SC\"）\n\
省略 → 自动挑选支持 CJK 的系统无衬线字体。\n\
不影响中区品牌字（见 --font-brand）或已绘制的 --logo。\n\
示例：--font \"Cascadia Code\"",
        "add.font_brand" => "--font-brand：中区品牌文字字体（路径或族名；默认衬线）",
        "add.font_brand.long" => "\
仅在【中区】以文字显示品牌名（SONY、Nikon…）时生效——即没有成功加载 Logo 时。\n\
写法与 --font 相同：文件路径或族名（如 \"Fira Code\"）。\n\
若 --logo（或自动 <Brand>.png）绘制成功，中区画 Logo，本选项无效。\n\
省略 → 优先选用衬线字体，更接近经典品牌字外观。\n\
示例：--font-brand \"Fira Code\"",
        "add.font_size" => "正文字号提示（≤16 时按图片宽度自动缩放）",
        "add.font_size.long" => "≤16（默认 12）时自动约为 image_width/48 并限制在 20–80，再按面板适配。>16 则作为基础字号提示。",
        "add.font_size_brand" => "中间品牌文字字号（默认随面板）",
        "add.font_size_brand.long" => "中区品牌文字的可选固定字号。绘制 Logo 时忽略。",
        "add.logo" => "--logo：中区品牌图（PNG/WebP）；省略则自动找 <Brand>.png",
        "add.logo.long" => "\
【中区】品牌 Logo。建议 PNG/WebP 并带透明通道。\n\
示例：--logo Nikon.png\n\
省略时，按 EXIF Make 在当前目录与可执行文件旁查找 Nikon.png、SONY.png、Canon.png 等；\n\
都找不到则退回用 --font-brand 渲染品牌文字。\n\
--logo-tint 可将 Logo RGB 重着色为 --text-color（保留 alpha），适合深色毛玻璃上的白标。",
        "add.logo_tint" => "将 Logo 重着色为 --text-color（保留透明度）",
        "add.logo_tint.long" => "开启后用文字色替换 Logo RGB，保留 alpha，适合深色毛玻璃上的白色标。默认保留原色。",
        "add.color" => "保留的纯色边框色（十六进制），默认 #000000",
        "add.color.long" => "旧版实心填充色。毛玻璃主要靠模糊+罩色；此参数仅为兼容保留。",
        "add.text_color" => "水印文字颜色（十六进制），默认 #ffffff",
        "add.text_color.long" => "型号/品牌字/参数/日期颜色（以及 --logo-tint 时的 Logo 色）。",
        "add.opacity" => "--opacity：暗色罩强度 0.0–1.0（默认 0.7）",
        "add.opacity.long" => "\
毛玻璃条上「冷色暗罩」盖住模糊底的强度（0.0–1.0，默认 0.7）。\n\
面板本身是不透明 RGB（不是半透明叠在照片上）；本参数只调节罩色 vs 模糊底的深浅。\n\
  • 0.3–0.5 → 更透、更能看出模糊底色（例如 --opacity 0.5）\n\
  • 0.7     → 默认，接近 Sony 风格深色毛玻璃\n\
  • 0.9–1.0 → 近黑条，文字对比最强\n\
与 --blur-radius 配合：先模糊，再罩色。",
        "add.blur_radius" => "--blur-radius：毛玻璃模糊倍率（默认 3；0 = 不模糊）",
        "add.blur_radius.long" => "\
乘在由面板高度自动推导的模糊 sigma 上（默认 3 = 中性）。\n\
流程：采样底边 → 降采样 → 高斯模糊 → 放大 → 暗色罩（--opacity）。\n\
  • 0 → 不模糊（看起来接近纯色条）\n\
  • 2 → 稍锐的毛玻璃（常与 --opacity 0.5 搭配）\n\
  • 3 → 默认柔和毛玻璃\n\
  • 5+ → 更糊、更慢\n\
示例：--blur-radius 2",
        "add.format" => "输出格式：jpg|png|webp（默认与输入相同）",
        "add.format.long" => "强制编码格式。省略时使用 -o 或输入文件的扩展名。",
        "add.overwrite" => "覆盖原文件（否则写 *_watermarked.*）",
        "add.overwrite.long" => "原地写入。不加此开关时默认为 <名>_watermarked.<ext>（或 -o）。",
        "add.exif" => "向输出写入 EXIF（默认开启）",
        "add.exif.long" => "保存像素后，用 little_exif 写入 Make/Model/镜头/曝光等标签。",
        "add.recursive" => "INPUT 为目录时递归子目录",
        "add.recursive.long" => "用 walkdir 遍历并处理所有支持的图片；非递归只读顶层。",
        "add.output" => "-o/--output：水印结果写入此路径（仅单文件）",
        "add.output.long" => "\
单张输入时的显式输出路径。\n\
  • 未指定 --format 时，由扩展名决定编码器（.png / .jpg / .webp …）\n\
  • 既无 -o 也无 --overwrite → 在输入旁生成 <名>_watermarked.<ext>\n\
  • 目录/批量模式：除非路径是目录（当作 --output-dir），否则忽略\n\
  • 批量请用 --output-dir / -d\n\
示例：-o out.png",
        "add.output_dir" => "-d/--output-dir：批量结果写入此目录",
        "add.output_dir.long" => "\
INPUT 为文件夹时，每张写成 <名>_watermarked.<ext> 到 DIR（不存在则创建）。\n\
加 --overwrite 仍原地覆盖。\n\
示例：exifwatermark ./photos add -r -d ./out",
        "remove.border_height" => "从底部裁掉的像素高度（默认 40）",
        "remove.border_height.long" => "应与添加时的面板高度一致。自动高度可能需要实测后填写。",
        "remove.exif" => "同时移除水印相关 EXIF（默认开启）",
        "remove.exif.long" => "裁剪后删除 add 写入的标签。",
        "remove.overwrite" => "覆盖原文件（否则写 *_cropped.*）",
        "remove.overwrite.long" => "原地裁剪；否则输出 <名>_cropped.<ext>。",
        "remove.recursive" => "INPUT 为目录时递归处理",
        "remove.recursive.long" => "处理目录树下所有支持的图片。",
        "show.json" => "以 JSON 打印 EXIF",
        "show.json.long" => "输出解析后的 ExifData 结构（便于脚本处理）。",
        "show.field" => "逗号分隔字段：make,model,lens,aperture,focal_length,shutter,iso,date",
        "show.field.long" => "只打印列出的字段（每行一个）。未知字段会在 stderr 警告。",
        "msg.input_required" => "必须提供 INPUT（或使用 --list-fonts）",
        "msg.no_images" => "未找到图片文件：",
        "msg.watermark_added" => "已添加水印",
        "msg.removing" => "正在移除水印：",
        "msg.saved_cropped" => "裁剪结果已保存到",
        "msg.exif_removed" => "已移除 EXIF 水印标签",
        "msg.img_too_small" => "警告：图片过小，无法裁掉边框",
        "msg.batch_failed" => "批量处理失败",
        "msg.find_failed" => "查找图片失败",
        "msg.list_fonts_failed" => "列出字体失败",
        "msg.read_exif_failed" => "读取 EXIF 失败",
        "msg.unknown_field" => "未知字段",
        "msg.no_exif" => "（未找到 EXIF 数据）",
        "msg.exif_header" => "EXIF 信息：",
        "msg.output_dir" => "输出目录",
        _ => return None,
    })
}

/// Traditional Chinese (zh_TW / zh_HK / zh_MO / zh-Hant).
fn zh_hant(key: &str) -> Option<&'static str> {
    Some(match key {
        "app.about" => "為照片加入 EXIF 資訊浮水印條（毛玻璃、三區版面）",
        "app.long_about" => "\
exifwatermark 在圖片底部嵌入全寬毛玻璃面板，並以三區版面繪製拍攝資訊：左側機身型號、中間品牌 Logo/文字、右側曝光參數與日期。純 Rust 實作，無需 exiftool 或 ImageMagick。\n\n\
介面語言：依 LANG / --lang 自動選擇。中文區分簡繁：zh_CN/zh-Hans 為簡體，zh_TW/zh_HK/zh_MO 為繁體；另有 en、fr、ru 及地區變體。",
        "app.after_help" => "\
範例:
  # 最簡
  exifwatermark photo.jpg add

  # 完整選項（字型、Logo、毛玻璃、輸出）
  exifwatermark photo.jpg add -o out.png \\
    --opacity 0.5 --blur-radius 2 \\
    --font \"Cascadia Code\" --font-brand \"Fira Code\" \\
    --logo Nikon.png

  # 批次
  exifwatermark ./photos add -r --overwrite

  exifwatermark photo.jpg show --json
  exifwatermark --list-fonts
  exifwatermark --lang zh_HK add --help
  exifwatermark --lang en_GB add --help
  exifwatermark --lang fr_CA add --help

常用選項（詳見 add --help）:
  -o, --output FILE     單檔輸出路徑；否則寫 *_watermarked.*
  --font PATH|FAMILY    左/右區內文字型（如 \"Cascadia Code\"）
  --font-brand …        無 Logo 時中區品牌文字字型（如 \"Fira Code\"）
  --logo FILE           中區 Logo；省略則依 Make 自動找 <Brand>.png
  --opacity 0.0–1.0     毛玻璃暗色罩強度（預設 0.7；0.5 更透）
  --blur-radius N       模糊倍率（預設 3；0=關；可與 opacity 0.5 配 2）

環境變數:
  EXIFWATERMARK_LANG   強制介面語言 (en_US|en_GB|zh_CN|zh_TW|zh_HK|fr_FR|fr_CA|ru_RU|…)
  LANG / LC_MESSAGES   未指定 --lang 時使用
",
        "arg.input" => "輸入圖片檔案或目錄",
        "arg.input.long" => "單一圖片路徑，或包含圖片的目錄。僅與 --list-fonts 共用時可省略。",
        "arg.list_fonts" => "列出系統字型族後結束",
        "arg.list_fonts.long" => "透過 fontdb 列舉本機字型族並印出，便於選擇 --font / --font-brand。",
        "arg.lang" => "介面語言/地區（en_US、en_GB、zh_CN、zh_TW、zh_HK、fr_FR、fr_CA、ru_RU…）",
        "arg.lang.long" => "\
強制說明與狀態訊息的語言。地區文案冊：\n\
  en, en-US                 → 英語（美式）\n\
  en-GB, en-UK, en-AU       → 英語（英式/澳）\n\
  zh, zh-CN, zh-Hans, zh_SG → 簡體中文\n\
  zh-TW, zh_HK, zh_MO, zh-Hant → 繁體中文\n\
  fr, fr-FR, fr-BE, fr-CH   → 法語（法國/歐陸）\n\
  fr-CA                     → 法語（加拿大）\n\
  ru, ru-RU                 → 俄語\n\
省略時依序讀取 EXIFWATERMARK_LANG、LC_ALL、LC_MESSAGES、LANG。",
        "cmd.add" => "加入毛玻璃 EXIF 浮水印",
        "cmd.add.long" => "\
在不改變畫布尺寸的前提下，嵌入全寬毛玻璃條並繪製三區 EXIF 文字/Logo。\n\
常用：--font / --font-brand / --logo 控制字型與標誌；--opacity / --blur-radius 調節毛玻璃；-o 指定輸出。",
        "cmd.remove" => "裁掉底部面板並可選清除 EXIF",
        "cmd.remove.long" => "從底部裁剪 border_height 像素，並可移除 add 寫入的相關 EXIF 標籤。",
        "cmd.show" => "顯示圖片 EXIF 欄位",
        "cmd.show.long" => "以文字或 JSON 列印廠商/型號/鏡頭/曝光/ISO/日期等。",
        "add.border_height" => "面板高度（像素；0 = 依字級/圖幅自動）",
        "add.border_height.long" => "底部毛玻璃條高度。預設 0：依自動字級緊湊計算，確保兩行文字放得下。明確指定時若過小會抬高以免裁切字形。",
        "add.border_top" => "面板頂部邊距（一般無需設定）",
        "add.border_top.long" => "舊版外擴邊框用。目前嵌入式毛玻璃可忽略。",
        "add.border_side" => "三區水平內邊距（0 = 自動）",
        "add.border_side.long" => "左/中/右區域相對左右邊緣的縮排。0 時約為面板高度的 12%。",
        "add.font" => "--font：內文字型（檔案路徑或字型族；省略則自動選 CJK/無襯線）",
        "add.font.long" => "\
用於【左區】機身型號與【右區】曝光參數/日期。\n\
可接受：\n\
  • 字型檔路徑：.ttf / .otf / .ttc\n\
  • --list-fonts 列出的族名（如 \"Cascadia Code\"、\"Noto Sans CJK TC\"）\n\
省略 → 自動挑選支援 CJK 的系統無襯線字型。\n\
不影響中區品牌字（見 --font-brand）或已繪製的 --logo。\n\
範例：--font \"Cascadia Code\"",
        "add.font_brand" => "--font-brand：中區品牌文字字型（路徑或族名；預設襯線）",
        "add.font_brand.long" => "\
僅在【中區】以文字顯示品牌名（SONY、Nikon…）時生效——即沒有成功載入 Logo 時。\n\
寫法與 --font 相同：檔案路徑或族名（如 \"Fira Code\"）。\n\
若 --logo（或自動 <Brand>.png）繪製成功，中區畫 Logo，本選項無效。\n\
省略 → 優先選用襯線字型。\n\
範例：--font-brand \"Fira Code\"",
        "add.font_size" => "內文字級提示（≤16 時依圖片寬度自動縮放）",
        "add.font_size.long" => "≤16（預設 12）時自動約為 image_width/48 並限制在 20–80，再依面板適配。>16 則作為基礎字級提示。",
        "add.font_size_brand" => "中間品牌文字字級（預設隨面板）",
        "add.font_size_brand.long" => "中區品牌文字的可選固定字級。繪製 Logo 時忽略。",
        "add.logo" => "--logo：中區品牌圖（PNG/WebP）；省略則自動找 <Brand>.png",
        "add.logo.long" => "\
【中區】品牌 Logo。建議 PNG/WebP 並帶透明通道。\n\
範例：--logo Nikon.png\n\
省略時，依 EXIF Make 在目前目錄與可執行檔旁尋找 Nikon.png、SONY.png、Canon.png 等；\n\
都找不到則退回用 --font-brand 渲染品牌文字。\n\
--logo-tint 可將 Logo RGB 重著色為 --text-color（保留 alpha）。",
        "add.logo_tint" => "將 Logo 重著色為 --text-color（保留透明度）",
        "add.logo_tint.long" => "開啟後用文字色取代 Logo RGB，保留 alpha，適合深色毛玻璃上的白色標。預設保留原色。",
        "add.color" => "保留的純色邊框色（十六進位），預設 #000000",
        "add.color.long" => "舊版實心填色。毛玻璃主要靠模糊+罩色；此參數僅為相容保留。",
        "add.text_color" => "浮水印文字顏色（十六進位），預設 #ffffff",
        "add.text_color.long" => "型號/品牌字/參數/日期顏色（以及 --logo-tint 時的 Logo 色）。",
        "add.opacity" => "--opacity：暗色罩強度 0.0–1.0（預設 0.7）",
        "add.opacity.long" => "\
毛玻璃條上「冷色暗罩」蓋住模糊底的強度（0.0–1.0，預設 0.7）。\n\
面板本身是不透明 RGB；本參數只調節罩色 vs 模糊底的深淺。\n\
  • 0.3–0.5 → 更透、更能看出模糊底色（例如 --opacity 0.5）\n\
  • 0.7     → 預設，接近 Sony 風格深色毛玻璃\n\
  • 0.9–1.0 → 近黑條，文字對比最強\n\
與 --blur-radius 配合：先模糊，再罩色。",
        "add.blur_radius" => "--blur-radius：毛玻璃模糊倍率（預設 3；0 = 不模糊）",
        "add.blur_radius.long" => "\
乘在由面板高度自動推導的模糊 sigma 上（預設 3 = 中性）。\n\
流程：取樣底邊 → 降採樣 → 高斯模糊 → 放大 → 暗色罩（--opacity）。\n\
  • 0 → 不模糊（看起來接近純色條）\n\
  • 2 → 稍銳的毛玻璃（常與 --opacity 0.5 搭配）\n\
  • 3 → 預設柔和毛玻璃\n\
  • 5+ → 更糊、更慢\n\
範例：--blur-radius 2",
        "add.format" => "輸出格式：jpg|png|webp（預設與輸入相同）",
        "add.format.long" => "強制編碼格式。省略時使用 -o 或輸入檔的副檔名。",
        "add.overwrite" => "覆蓋原檔（否則寫 *_watermarked.*）",
        "add.overwrite.long" => "原地寫入。不加此開關時預設為 <名>_watermarked.<ext>（或 -o）。",
        "add.exif" => "向輸出寫入 EXIF（預設開啟）",
        "add.exif.long" => "儲存像素後，用 little_exif 寫入 Make/Model/鏡頭/曝光等標籤。",
        "add.recursive" => "INPUT 為目錄時遞迴子目錄",
        "add.recursive.long" => "用 walkdir 遍歷並處理所有支援的圖片；非遞迴只讀頂層。",
        "add.output" => "-o/--output：浮水印結果寫入此路徑（僅單檔）",
        "add.output.long" => "\
單張輸入時的明確輸出路徑。\n\
  • 未指定 --format 時，由副檔名決定編碼器（.png / .jpg / .webp …）\n\
  • 既無 -o 也無 --overwrite → 在輸入旁產生 <名>_watermarked.<ext>\n\
  • 目錄/批次模式：除非路徑是目錄（當作 --output-dir），否則忽略\n\
範例：-o out.png",
        "add.output_dir" => "-d/--output-dir：批次結果寫入此目錄",
        "add.output_dir.long" => "\
INPUT 為資料夾時，每張寫成 <名>_watermarked.<ext> 到 DIR。\n\
範例：exifwatermark ./photos add -r -d ./out",
        "remove.border_height" => "從底部裁掉的像素高度（預設 40）",
        "remove.border_height.long" => "應與加入時的面板高度一致。自動高度可能需要實測後填寫。",
        "remove.exif" => "同時移除浮水印相關 EXIF（預設開啟）",
        "remove.exif.long" => "裁剪後刪除 add 寫入的標籤。",
        "remove.overwrite" => "覆蓋原檔（否則寫 *_cropped.*）",
        "remove.overwrite.long" => "原地裁剪；否則輸出 <名>_cropped.<ext>。",
        "remove.recursive" => "INPUT 為目錄時遞迴處理",
        "remove.recursive.long" => "處理目錄樹下所有支援的圖片。",
        "show.json" => "以 JSON 列印 EXIF",
        "show.json.long" => "輸出解析後的 ExifData 結構（便於腳本處理）。",
        "show.field" => "逗號分隔欄位：make,model,lens,aperture,focal_length,shutter,iso,date",
        "show.field.long" => "只列印列出的欄位（每行一個）。未知欄位會在 stderr 警告。",
        "msg.input_required" => "必須提供 INPUT（或使用 --list-fonts）",
        "msg.no_images" => "未找到圖片檔案：",
        "msg.watermark_added" => "已加入浮水印",
        "msg.removing" => "正在移除浮水印：",
        "msg.saved_cropped" => "裁剪結果已儲存到",
        "msg.exif_removed" => "已移除 EXIF 浮水印標籤",
        "msg.img_too_small" => "警告：圖片過小，無法裁掉邊框",
        "msg.batch_failed" => "批次處理失敗",
        "msg.find_failed" => "尋找圖片失敗",
        "msg.list_fonts_failed" => "列出字型失敗",
        "msg.read_exif_failed" => "讀取 EXIF 失敗",
        "msg.unknown_field" => "未知欄位",
        "msg.no_exif" => "（未找到 EXIF 資料）",
        "msg.exif_header" => "EXIF 資訊：",
        "msg.output_dir" => "輸出目錄",
        _ => return None,
    })
}

fn fr(key: &str) -> Option<&'static str> {
    Some(match key {
        "app.about" => "Ajouter une barre de filigrane EXIF (verre dépoli, trois zones)",
        "app.long_about" => "\
exifwatermark dessine un panneau verre dépoli en bas de l'image et affiche les métadonnées \
en trois zones : modèle (gauche), logo/marque (centre), exposition + date (droite). \
Rust pur — sans exiftool ni ImageMagick.\n\n\
Langue : LANG / --lang (en, zh, fr, ru et variantes fr_CA, zh_CN…).",
        "app.after_help" => "\
Exemples:
  # Minimal
  exifwatermark photo.jpg add

  # Options complètes (polices, logo, verre dépoli, sortie)
  exifwatermark photo.jpg add -o out.png \\
    --opacity 0.5 --blur-radius 2 \\
    --font \"Cascadia Code\" --font-brand \"Fira Code\" \\
    --logo Nikon.png

  # Lot
  exifwatermark ./photos add -r --overwrite

  exifwatermark --list-fonts
  exifwatermark --lang fr_CA add --help
  exifwatermark --lang zh_TW add --help

Options clés (voir aussi : add --help) :
  -o, --output FILE     Chemin de sortie (fichier unique) ; sinon *_watermarked.*
  --font PATH|FAMILY    Police gauche/droite (ex. \"Cascadia Code\")
  --font-brand …        Police du texte de marque sans logo (ex. \"Fira Code\")
  --logo FILE           Logo centre ; sinon <Make>.png auto
  --opacity 0.0–1.0     Voile sombre (défaut 0.7 ; 0.5 = plus clair)
  --blur-radius N       Multiplicateur de flou (défaut 3 ; 0=off)

Variables:
  EXIFWATERMARK_LANG   Langue (en_US|en_GB|zh_CN|zh_TW|fr_FR|fr_CA|ru_RU|…)
  LANG / LC_MESSAGES   Sans --lang
",
        "arg.input" => "Fichier ou répertoire image d'entrée",
        "arg.input.long" => "Chemin d'une image ou d'un dossier. Optionnel seulement avec --list-fonts.",
        "arg.list_fonts" => "Lister les familles de polices et quitter",
        "arg.list_fonts.long" => "Affiche les familles trouvées par fontdb (utile pour --font / --font-brand).",
        "arg.lang" => "Langue / région UI (en_US, en_GB, zh_CN, zh_TW, fr_FR, fr_CA, ru_RU, …)",
        "arg.lang.long" => "\
Force la langue de l'aide. Catalogues régionaux :\n\
  en, en-US → anglais (US)\n\
  en-GB, en-AU → anglais (UK/AU)\n\
  zh / zh-CN → chinois simplifié ; zh-TW / zh_HK → traditionnel\n\
  fr, fr-FR, fr-BE → français (France/UE) ; fr-CA → français (Canada)\n\
  ru, ru-RU → russe",
        "cmd.add" => "Ajouter le filigrane EXIF verre dépoli",
        "cmd.add.long" => "\
Intègre un panneau pleine largeur et le texte/logo EXIF sans changer la taille du canevas.\n\
Réglages courants : --font / --font-brand / --logo, --opacity / --blur-radius, -o.",
        "cmd.remove" => "Retirer le panneau bas (recadrage) et EXIF optionnel",
        "cmd.remove.long" => "Recadre border_height pixels en bas et peut supprimer les balises EXIF du filigrane.",
        "cmd.show" => "Afficher les champs EXIF",
        "cmd.show.long" => "Affiche marque/modèle/objectif/exposition/ISO/date (texte ou JSON).",
        "add.border_height" => "Hauteur du panneau en px (0 = auto)",
        "add.border_height.long" => "Hauteur du bandeau. 0 calcule une hauteur compacte selon la police auto.",
        "add.border_top" => "Marge haute (généralement inutile)",
        "add.border_top.long" => "Ancien mode d'extension. Le panneau intégré l'ignore.",
        "add.border_side" => "Marge horizontale des zones (0 = auto)",
        "add.border_side.long" => "Retrait gauche/droite. 0 ≈ 12 % de la hauteur du panneau.",
        "add.font" => "--font : police du corps (chemin ou famille ; auto CJK/sans si omis)",
        "add.font.long" => "\
Zones GAUCHE (modèle) et DROITE (exposition + date).\n\
Accepte :\n\
  • un fichier .ttf / .otf / .ttc\n\
  • un nom de famille de --list-fonts (ex. \"Cascadia Code\", \"Noto Sans CJK SC\")\n\
Omise → police système sans empattements, CJK si possible.\n\
N'affecte pas le centre (--font-brand) ni un --logo dessiné.\n\
Exemple : --font \"Cascadia Code\"",
        "add.font_brand" => "--font-brand : police du texte de marque (centre ; sérif par défaut)",
        "add.font_brand.long" => "\
Zone CENTRE quand aucun logo n'est dessiné (texte SONY / Nikon…).\n\
Mêmes formes que --font : chemin ou nom (ex. \"Fira Code\").\n\
Si --logo (ou <Marque>.png auto) réussit, ce drapeau est inutilisé.\n\
Omise → préfère une police à empattements.\n\
Exemple : --font-brand \"Fira Code\"",
        "add.font_size" => "Taille de police indicative (≤16 ⇒ auto)",
        "add.font_size.long" => "≤16 : taille ≈ largeur/48 (20–80). >16 : taille de base en pixels.",
        "add.font_size_brand" => "Taille du texte de marque",
        "add.font_size_brand.long" => "Taille optionnelle du centre. Ignorée si un logo est dessiné.",
        "add.logo" => "--logo : image de marque (PNG/WebP) ; sinon <Marque>.png auto",
        "add.logo.long" => "\
Logo en zone CENTRE. PNG/WebP avec alpha recommandé.\n\
Exemple : --logo Nikon.png\n\
Omise → cherche dans le CWD et à côté du binaire selon le Make EXIF\n\
(Nikon.png, SONY.png, …). Sinon texte de marque via --font-brand.\n\
--logo-tint recolore le RVB en --text-color (alpha conservé).",
        "add.logo_tint" => "Recolorier le logo avec --text-color",
        "add.logo_tint.long" => "Remplace le RVB du logo par la couleur du texte, alpha conservé.",
        "add.color" => "Couleur de bordure pleine (hex), défaut #000000",
        "add.color.long" => "Ancienne couleur unie ; le verre dépoli utilise surtout le flou.",
        "add.text_color" => "Couleur du texte (hex), défaut #ffffff",
        "add.text_color.long" => "Couleur du modèle / marque / paramètres / date.",
        "add.opacity" => "--opacity : force du voile sombre 0.0–1.0 (défaut 0.7)",
        "add.opacity.long" => "\
Intensité du voile sombre sur la bande floutée (0.0–1.0, défaut 0.7).\n\
Le panneau est opaque (RVB) ; opacity ne règle que voile vs flou.\n\
  • 0.3–0.5 → verre plus clair (ex. --opacity 0.5)\n\
  • 0.7     → frost sombre style Sony (défaut)\n\
  • 0.9–1.0 → barre quasi noire, contraste max\n\
Avec --blur-radius : flou d'abord, puis voile.",
        "add.blur_radius" => "--blur-radius : multiplicateur de flou (défaut 3 ; 0 = aucun)",
        "add.blur_radius.long" => "\
Multiplie le sigma auto dérivé de la hauteur du panneau (3 = neutre).\n\
Pipeline : bande bas → sous-échantillonnage → flou gaussien → agrandissement → voile (--opacity).\n\
  • 0 → pas de flou (barre quasi unie)\n\
  • 2 → frost un peu plus net (souvent avec --opacity 0.5)\n\
  • 3 → verre doux par défaut\n\
  • 5+ → plus flou, plus lent\n\
Exemple : --blur-radius 2",
        "add.format" => "Format de sortie : jpg|png|webp",
        "add.format.long" => "Force le format. Sinon extension de -o / de l'entrée.",
        "add.overwrite" => "Écraser le fichier d'entrée",
        "add.overwrite.long" => "Écriture sur place. Sinon <nom>_watermarked.<ext> ou -o.",
        "add.exif" => "Écrire l'EXIF sur la sortie (défaut : oui)",
        "add.exif.long" => "Après les pixels, écrit Make/Model/etc. via little_exif.",
        "add.recursive" => "Parcourir les sous-dossiers",
        "add.recursive.long" => "Traite toutes les images supportées de l'arbre.",
        "add.output" => "-o/--output : chemin du fichier filigrané (fichier unique)",
        "add.output.long" => "\
Chemin de sortie explicite pour une seule entrée.\n\
  • Sans --format, l'extension choisit le codec (.png / .jpg / .webp…)\n\
  • Sans -o ni --overwrite → <nom>_watermarked.<ext> à côté de l'entrée\n\
  • Mode lot : ignoré sauf si le chemin est un dossier (--output-dir)\n\
Exemple : -o out.png",
        "add.output_dir" => "-d/--output-dir : dossier des résultats par lots",
        "add.output_dir.long" => "\
Écrit <nom>_watermarked.<ext> dans DIR (créé si besoin).\n\
Exemple : exifwatermark ./photos add -r -d ./out",
        "remove.border_height" => "Pixels à retirer en bas (défaut 40)",
        "remove.border_height.long" => "Doit correspondre à la hauteur ajoutée.",
        "remove.exif" => "Supprimer aussi les balises EXIF du filigrane",
        "remove.exif.long" => "Nettoie les balises après recadrage.",
        "remove.overwrite" => "Écraser l'entrée (sinon *_cropped.*)",
        "remove.overwrite.long" => "Recadrage sur place.",
        "remove.recursive" => "Récursion si INPUT est un dossier",
        "remove.recursive.long" => "Traite tout l'arbre.",
        "show.json" => "Afficher l'EXIF en JSON",
        "show.json.long" => "Dump ExifData pour scripts.",
        "show.field" => "Champs séparés par des virgules",
        "show.field.long" => "make,model,lens,aperture,focal_length,shutter,iso,date",
        "msg.input_required" => "INPUT est requis (ou utilisez --list-fonts)",
        "msg.no_images" => "Aucune image trouvée dans",
        "msg.watermark_added" => "Filigrane ajouté",
        "msg.removing" => "Suppression du filigrane de",
        "msg.saved_cropped" => "Image recadrée enregistrée dans",
        "msg.exif_removed" => "Balises EXIF du filigrane supprimées",
        "msg.img_too_small" => "Attention : image trop petite pour une bordure",
        "msg.batch_failed" => "Échec du traitement par lots",
        "msg.find_failed" => "Échec de la recherche d'images",
        "msg.list_fonts_failed" => "Échec de la liste des polices",
        "msg.read_exif_failed" => "Échec de lecture EXIF",
        "msg.unknown_field" => "Champ inconnu",
        "msg.no_exif" => "(Aucune donnée EXIF)",
        "msg.exif_header" => "Données EXIF pour",
        "msg.output_dir" => "Dossier de sortie",
        _ => return None,
    })
}

/// Français (Canada) — orthographe / libellés courants au Québec; repli sur `fr`.
fn fr_ca(key: &str) -> Option<&'static str> {
    Some(match key {
        "app.about" => {
            "Ajouter une barre de filigrane EXIF aux photos (verre dépoli, disposition en trois zones)"
        }
        "add.overwrite" => "Écraser le fichier d'entrée (plutôt que *_watermarked.*)",
        "add.overwrite.long" => {
            "Écriture sur place. Sans ce drapeau, la sortie est <nom>_watermarked.<ext> (ou -o)."
        }
        "add.format" => "Format de sortie : jpg|png|webp (par défaut : celui de l'entrée)",
        "add.recursive" => "Parcourir les sous-dossiers quand INPUT est un répertoire",
        "add.output" => "Chemin de sortie (mode fichier unique)",
        "msg.watermark_added" => "Filigrane ajouté",
        "msg.no_images" => "Aucune image trouvée dans",
        "msg.input_required" => "INPUT est requis (ou utilisez --list-fonts)",
        "arg.lang" => {
            "Langue / région de l'interface (en_US, en_GB, zh_CN, zh_TW, fr_FR, fr_CA, ru_RU, …)"
        }
        "arg.list_fonts" => "Lister les familles de polices puis quitter",
        _ => return None,
    })
}

fn ru(key: &str) -> Option<&'static str> {
    Some(match key {
        "app.about" => "Добавить EXIF-водяной знак (матовое стекло, три зоны)",
        "app.long_about" => "\
exifwatermark встраивает матовую полосу внизу снимка и рисует метаданные в трёх зонах: \
модель (слева), логотип/бренд (центр), экспозиция + дата (справа). Чистый Rust — без exiftool и ImageMagick.\n\n\
Язык: LANG / --lang (en_US, en_GB, zh_CN, zh_TW, fr_FR, fr_CA, ru_RU и др.).",
        "app.after_help" => "\
Примеры:
  # Минимально
  exifwatermark photo.jpg add

  # Полные опции (шрифты, логотип, матовость, вывод)
  exifwatermark photo.jpg add -o out.png \\
    --opacity 0.5 --blur-radius 2 \\
    --font \"Cascadia Code\" --font-brand \"Fira Code\" \\
    --logo Nikon.png

  # Пакетно
  exifwatermark ./photos add -r --overwrite

  exifwatermark --list-fonts
  exifwatermark --lang ru_RU add --help
  exifwatermark --lang zh_TW add --help
  exifwatermark --lang fr_CA add --help

Ключевые опции (см. также: add --help):
  -o, --output FILE     Путь результата (один файл); иначе *_watermarked.*
  --font PATH|FAMILY    Шрифт слева/справа (напр. \"Cascadia Code\")
  --font-brand …        Шрифт текста бренда без логотипа (напр. \"Fira Code\")
  --logo FILE           Логотип в центре; иначе авто <Make>.png
  --opacity 0.0–1.0     Сила тёмного слоя (по умолч. 0.7; 0.5 светлее)
  --blur-radius N       Множитель размытия (по умолч. 3; 0=выкл.)

Переменные:
  EXIFWATERMARK_LANG   Язык (en_US|en_GB|zh_CN|zh_TW|zh_HK|fr_FR|fr_CA|ru_RU|…)
  LANG / LC_MESSAGES   Если --lang не задан
",
        "arg.input" => "Входной файл или каталог с изображениями",
        "arg.input.long" => "Путь к снимку или папке. Необязателен только с --list-fonts.",
        "arg.list_fonts" => "Показать семейства шрифтов и выйти",
        "arg.list_fonts.long" => "Список семейств fontdb — удобно для --font / --font-brand.",
        "arg.lang" => "Язык / регион UI (en_US, en_GB, zh_CN, zh_TW, fr_FR, fr_CA, ru_RU, …)",
        "arg.lang.long" => "\
Принудительный язык справки. Региональные каталоги:\n\
  en, en-US → английский (США)\n\
  en-GB, en-AU → английский (UK/AU)\n\
  zh / zh-CN → упрощённый китайский; zh-TW / zh_HK → традиционный\n\
  fr, fr-FR → французский (Франция/ЕС); fr-CA → французский (Канада)\n\
  ru, ru-RU → русский",
        "cmd.add" => "Добавить матовый EXIF-водяной знак",
        "cmd.add.long" => "\
Встраивает полноширинную панель и текст/логотип без изменения размера холста.\n\
Частые флаги: --font / --font-brand / --logo, --opacity / --blur-radius, -o.",
        "cmd.remove" => "Убрать нижнюю панель (обрезка) и при необходимости EXIF",
        "cmd.remove.long" => "Обрезает border_height пикселей снизу и может удалить теги водяного знака.",
        "cmd.show" => "Показать поля EXIF",
        "cmd.show.long" => "Печатает производителя/модель/объектив/экспозицию/ISO/дату (текст или JSON).",
        "add.border_height" => "Высота панели в px (0 = авто)",
        "add.border_height.long" => "Высота матовой полосы. 0 — компактный авто-расчёт по кеглю.",
        "add.border_top" => "Верхний отступ (обычно не нужен)",
        "add.border_top.long" => "Устаревший режим расширения. Встроенная панель игнорирует.",
        "add.border_side" => "Горизонтальные поля зон (0 = авто)",
        "add.border_side.long" => "Отступ слева/справа. 0 ≈ 12% высоты панели.",
        "add.font" => "--font: шрифт текста (путь или семейство; иначе авто CJK/sans)",
        "add.font.long" => "\
ЛЕВАЯ зона (модель) и ПРАВАЯ (экспозиция + дата).\n\
Принимает:\n\
  • файл .ttf / .otf / .ttc\n\
  • имя семейства из --list-fonts (напр. \"Cascadia Code\", \"Noto Sans CJK SC\")\n\
Без флага → системный sans с поддержкой CJK по возможности.\n\
Не влияет на центр (--font-brand) и на нарисованный --logo.\n\
Пример: --font \"Cascadia Code\"",
        "add.font_brand" => "--font-brand: шрифт текста бренда в центре (по умолчанию с засечками)",
        "add.font_brand.long" => "\
ЦЕНТР, когда логотип не нарисован (текст SONY / Nikon…).\n\
Как --font: путь или имя (напр. \"Fira Code\").\n\
Если --logo (или авто <Brand>.png) успешен — флаг не используется.\n\
Без флага → предпочтительно с засечками.\n\
Пример: --font-brand \"Fira Code\"",
        "add.font_size" => "Базовый кегль (≤16 ⇒ авто по ширине)",
        "add.font_size.long" => "≤16: ≈ ширина/48 (20–80). >16: базовый размер в пикселях.",
        "add.font_size_brand" => "Кегль текста бренда",
        "add.font_size_brand.long" => "Опционально для центра. Игнорируется при логотипе.",
        "add.logo" => "--logo: логотип в центре (PNG/WebP); иначе авто <Brand>.png",
        "add.logo.long" => "\
Логотип в ЦЕНТРЕ. Желателен PNG/WebP с альфой.\n\
Пример: --logo Nikon.png\n\
Без флага — поиск в CWD и рядом с бинарём по Make EXIF\n\
(Nikon.png, SONY.png, …). Иначе текст бренда через --font-brand.\n\
--logo-tint перекрашивает RGB в --text-color (альфа сохраняется).",
        "add.logo_tint" => "Перекрасить логотип в --text-color",
        "add.logo_tint.long" => "RGB логотипа → цвет текста, альфа сохраняется.",
        "add.color" => "Цвет сплошной рамки (hex), по умолчанию #000000",
        "add.color.long" => "Устаревший параметр; матовость даёт размытие.",
        "add.text_color" => "Цвет текста (hex), по умолчанию #ffffff",
        "add.text_color.long" => "Цвет модели / бренда / параметров / даты.",
        "add.opacity" => "--opacity: сила тёмного слоя 0.0–1.0 (по умолчанию 0.7)",
        "add.opacity.long" => "\
Насколько тёмный слой кроет размытую полосу (0.0–1.0, по умолчанию 0.7).\n\
Панель непрозрачна (RGB); параметр только балансирует слой vs размытие.\n\
  • 0.3–0.5 → светлее, больше видно размытие (напр. --opacity 0.5)\n\
  • 0.7     → тёмный frost в стиле Sony (по умолчанию)\n\
  • 0.9–1.0 → почти чёрная полоса, макс. контраст текста\n\
С --blur-radius: сначала размытие, потом затемнение.",
        "add.blur_radius" => "--blur-radius: множитель размытия (по умолчанию 3; 0 = нет)",
        "add.blur_radius.long" => "\
Масштабирует авто-sigma от высоты панели (3 = нейтрально).\n\
Конвейер: низ кадра → даунскейл → Gaussian → апскейл → тёмный слой (--opacity).\n\
  • 0 → без размытия (почти сплошная полоса)\n\
  • 2 → чуть резче (часто с --opacity 0.5)\n\
  • 3 → мягкое стекло по умолчанию\n\
  • 5+ → сильнее и медленнее\n\
Пример: --blur-radius 2",
        "add.format" => "Формат вывода: jpg|png|webp",
        "add.format.long" => "Принудительный кодек. Иначе расширение -o / входа.",
        "add.overwrite" => "Перезаписать входной файл",
        "add.overwrite.long" => "Запись на месте. Иначе <имя>_watermarked.<ext> или -o.",
        "add.exif" => "Записать EXIF в выход (по умолчанию вкл.)",
        "add.exif.long" => "После пикселей пишет Make/Model/… через little_exif.",
        "add.recursive" => "Рекурсия по подкаталогам",
        "add.recursive.long" => "Обработать все поддерживаемые снимки в дереве.",
        "add.output" => "-o/--output: путь результата (только один файл)",
        "add.output.long" => "\
Явный путь вывода для одного входного файла.\n\
  • Без --format расширение выбирает кодек (.png / .jpg / .webp…)\n\
  • Без -o и без --overwrite → <имя>_watermarked.<ext> рядом со входом\n\
  • Пакет/каталог: игнорируется, если путь не каталог (--output-dir)\n\
Пример: -o out.png",
        "add.output_dir" => "-d/--output-dir: каталог пакетных результатов",
        "add.output_dir.long" => "\
Пишет <имя>_watermarked.<ext> в DIR (создаётся при необходимости).\n\
Пример: exifwatermark ./photos add -r -d ./out",
        "remove.border_height" => "Пикселей обрезать снизу (по умолчанию 40)",
        "remove.border_height.long" => "Должно совпадать с высотой при добавлении.",
        "remove.exif" => "Также удалить EXIF водяного знака",
        "remove.exif.long" => "Очистка тегов после обрезки.",
        "remove.overwrite" => "Перезаписать вход (иначе *_cropped.*)",
        "remove.overwrite.long" => "Обрезка на месте.",
        "remove.recursive" => "Рекурсия, если INPUT — каталог",
        "remove.recursive.long" => "Обработать всё дерево.",
        "show.json" => "Печать EXIF в JSON",
        "show.json.long" => "Дамп ExifData для скриптов.",
        "show.field" => "Поля через запятую",
        "show.field.long" => "make,model,lens,aperture,focal_length,shutter,iso,date",
        "msg.input_required" => "Нужен INPUT (или --list-fonts)",
        "msg.no_images" => "Изображения не найдены в",
        "msg.watermark_added" => "Водяной знак добавлен",
        "msg.removing" => "Удаление водяного знака с",
        "msg.saved_cropped" => "Обрезанное изображение сохранено в",
        "msg.exif_removed" => "EXIF-теги водяного знака удалены",
        "msg.img_too_small" => "Предупреждение: изображение слишком мало для рамки",
        "msg.batch_failed" => "Пакетная обработка не удалась",
        "msg.find_failed" => "Не удалось найти изображения",
        "msg.list_fonts_failed" => "Не удалось перечислить шрифты",
        "msg.read_exif_failed" => "Не удалось прочитать EXIF",
        "msg.unknown_field" => "Неизвестное поле",
        "msg.no_exif" => "(EXIF не найден)",
        "msg.exif_header" => "EXIF для",
        "msg.output_dir" => "Каталог вывода",
        _ => return None,
    })
}

/// Apply translated about/help/long_help onto a clap `Command` tree (by arg id).
pub fn localize_command(mut cmd: Command) -> Command {
    let l = lang();
    cmd = cmd
        .about(t_lang(l, "app.about").to_string())
        .long_about(t_lang(l, "app.long_about").to_string())
        .after_help(t_lang(l, "app.after_help").to_string());

    cmd = localize_args(cmd, l);

    let subs: Vec<String> = cmd
        .get_subcommands()
        .map(|s| s.get_name().to_string())
        .collect();
    for name in subs {
        cmd = cmd.mut_subcommand(&name, |sub| {
            let sub = match name.as_str() {
                "add" => sub
                    .about(t_lang(l, "cmd.add").to_string())
                    .long_about(t_lang(l, "cmd.add.long").to_string()),
                "remove" => sub
                    .about(t_lang(l, "cmd.remove").to_string())
                    .long_about(t_lang(l, "cmd.remove.long").to_string()),
                "show" => sub
                    .about(t_lang(l, "cmd.show").to_string())
                    .long_about(t_lang(l, "cmd.show.long").to_string()),
                _ => sub,
            };
            localize_args(sub, l)
        });
    }
    cmd
}

fn localize_args(mut cmd: Command, l: Lang) -> Command {
    let cmd_name = cmd.get_name().to_string();
    let ids: Vec<String> = cmd
        .get_arguments()
        .map(|a| a.get_id().to_string())
        .collect();
    for id in ids {
        let (help_key, long_key) = match id.as_str() {
            "input" => ("arg.input", "arg.input.long"),
            "list_fonts" => ("arg.list_fonts", "arg.list_fonts.long"),
            "lang" => ("arg.lang", "arg.lang.long"),
            "border_height" if cmd_name == "remove" => {
                ("remove.border_height", "remove.border_height.long")
            }
            "border_height" => ("add.border_height", "add.border_height.long"),
            "border_top" => ("add.border_top", "add.border_top.long"),
            "border_side" => ("add.border_side", "add.border_side.long"),
            "font" => ("add.font", "add.font.long"),
            "font_brand" => ("add.font_brand", "add.font_brand.long"),
            "font_size" => ("add.font_size", "add.font_size.long"),
            "font_size_brand" => ("add.font_size_brand", "add.font_size_brand.long"),
            "logo" => ("add.logo", "add.logo.long"),
            "logo_tint" => ("add.logo_tint", "add.logo_tint.long"),
            "color" => ("add.color", "add.color.long"),
            "text_color" => ("add.text_color", "add.text_color.long"),
            "opacity" => ("add.opacity", "add.opacity.long"),
            "blur_radius" => ("add.blur_radius", "add.blur_radius.long"),
            "format" => ("add.format", "add.format.long"),
            "overwrite" if cmd_name == "remove" => {
                ("remove.overwrite", "remove.overwrite.long")
            }
            "overwrite" => ("add.overwrite", "add.overwrite.long"),
            "exif" if cmd_name == "remove" => ("remove.exif", "remove.exif.long"),
            "exif" => ("add.exif", "add.exif.long"),
            "recursive" if cmd_name == "remove" => {
                ("remove.recursive", "remove.recursive.long")
            }
            "recursive" => ("add.recursive", "add.recursive.long"),
            "output" => ("add.output", "add.output.long"),
            "output_dir" => ("add.output_dir", "add.output_dir.long"),
            "json" => ("show.json", "show.json.long"),
            "field" => ("show.field", "show.field.long"),
            _ => continue,
        };
        let help = t_lang(l, help_key).to_string();
        let long_help = t_lang(l, long_key).to_string();
        cmd = cmd.mut_arg(&id, |a| a.help(help.clone()).long_help(long_help.clone()));
    }
    cmd
}
