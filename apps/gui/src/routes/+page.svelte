<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { open, save } from "@tauri-apps/plugin-dialog";

  type Settings = {
    border_height: number;
    border_side: number;
    font: string;
    font_brand: string;
    font_size: number;
    font_size_brand: number;
    logo: string;
    logo_tint: boolean;
    color: string;
    text_color: string;
    opacity: number;
    blur_radius: number;
  };

  let inputPath = $state("");
  let outputPath = $state("");
  let overwrite = $state(false);
  let writeExif = $state(true);
  let format = $state("");
  let status = $state("");
  let busy = $state(false);
  let fontsLoading = $state(true);
  let fonts = $state<string[]>([]);
  let fontFilter = $state("");
  let exifPreview = $state("");
  let ready = $state(false);
  let batchMode = $state(false);
  let recursive = $state(false);
  let batchDir = $state("");
  let batchFiles = $state<string[]>([]);
  let previewUrl = $state("");
  let previewHint = $state("");
  let previewWorking = $state(false);
  let batchCurrent = $state(0);
  let batchTotal = $state(0);
  let batchCurrentName = $state("");
  let previewSeq = 0;
  let unlistenBatch: UnlistenFn | undefined;

  let settings = $state<Settings>({
    border_height: 0,
    border_side: 0,
    font: "",
    font_brand: "",
    font_size: 12,
    font_size_brand: 0,
    logo: "",
    logo_tint: false,
    color: "#000000",
    text_color: "#ffffff",
    opacity: 0.7,
    blur_radius: 3,
  });

  const imageFilters = [
    {
      name: "Images",
      extensions: [
        "jpg",
        "jpeg",
        "png",
        "webp",
        "gif",
        "bmp",
        "tif",
        "tiff",
        "nef",
        "cr2",
        "cr3",
        "arw",
        "dng",
        "raf",
        "orf",
	"JPG",
	"NEF"
      ],
    },
  ];

  let filteredFonts = $derived(
    fontFilter.trim()
      ? fonts.filter((f) => f.toLowerCase().includes(fontFilter.trim().toLowerCase()))
      : fonts,
  );

  let fileName = $derived(inputPath ? inputPath.split(/[/\\]/).pop() ?? inputPath : "");
  let previewSource = $derived(batchMode ? batchFiles[0] ?? "" : inputPath);

  onMount(() => {
    ready = true;
    void loadFonts();
    void listen<{
      current: number;
      total: number;
      input: string;
    }>("batch-progress", (ev) => {
      batchCurrent = ev.payload.current;
      batchTotal = ev.payload.total;
      batchCurrentName = ev.payload.input.split(/[/\\]/).pop() ?? ev.payload.input;
    }).then((fn) => {
      unlistenBatch = fn;
    });
  });

  onDestroy(() => {
    unlistenBatch?.();
  });

  function n(v: number | string): number {
    const x = typeof v === "number" ? v : Number(v);
    return Number.isFinite(x) ? x : 0;
  }

  async function loadFonts() {
    fontsLoading = true;
    try {
      fonts = await invoke<string[]>("list_fonts");
      if (!status || status.startsWith("Fonts") || status.startsWith("字体")) {
        status = `字体已就绪（${fonts.length}）`;
      }
    } catch (e) {
      status = `字体列表失败：${e}`;
    } finally {
      fontsLoading = false;
    }
  }

  async function pickInput() {
    const selected = await open({
      multiple: batchMode,
      title: batchMode ? "选择多张照片" : "选择照片",
      filters: imageFilters,
    });
    if (typeof selected === "string") {
      inputPath = selected;
      batchFiles = [selected];
      batchDir = "";
      void loadExifPreview(selected);
      void loadPreview(selected);
    } else if (Array.isArray(selected) && selected.length) {
      batchFiles = selected;
      inputPath = selected[0];
      batchDir = "";
      void loadExifPreview(selected[0]);
      void loadPreview(selected[0]);
    }
  }

  async function pickFolder() {
    const selected = await open({
      directory: true,
      title: "选择照片文件夹",
    });
    if (typeof selected !== "string") return;
    batchMode = true;
    batchDir = selected;
    inputPath = selected;
    try {
      batchFiles = await invoke<string[]>("list_batch_images", {
        path: selected,
        recursive,
      });
      status = `文件夹内 ${batchFiles.length} 张图`;
      if (batchFiles[0]) {
        void loadExifPreview(batchFiles[0]);
        void loadPreview(batchFiles[0]);
      }
    } catch (e) {
      status = `列出图片失败：${e}`;
    }
  }

  async function refreshBatchList() {
    if (!batchDir) return;
    try {
      batchFiles = await invoke<string[]>("list_batch_images", {
        path: batchDir,
        recursive,
      });
      status = `文件夹内 ${batchFiles.length} 张图`;
    } catch (e) {
      status = `列出图片失败：${e}`;
    }
  }

  async function pickOutput() {
    const selected = await save({
      title: "保存加水印图片",
      filters: [
        { name: "PNG", extensions: ["png"] },
        { name: "JPEG", extensions: ["jpg", "jpeg"] },
        { name: "WebP", extensions: ["webp"] },
      ],
      defaultPath: suggestOutputName(),
    });
    if (typeof selected === "string") {
      outputPath = selected;
      const ext = selected.split(".").pop()?.toLowerCase() ?? "";
      if (ext === "jpg" || ext === "jpeg") format = "jpg";
      else if (ext === "png" || ext === "webp") format = ext;
    }
  }

  async function pickLogo() {
    const selected = await open({
      multiple: false,
      title: "选择品牌 Logo",
      filters: [{ name: "Logo (PNG/WebP)", extensions: ["png", "webp"] }],
    });
    if (typeof selected === "string") settings.logo = selected;
  }

  async function pickFontFile(which: "font" | "font_brand") {
    const selected = await open({
      multiple: false,
      title: which === "font" ? "选择正文字体文件" : "选择品牌字体文件",
      filters: [{ name: "Fonts", extensions: ["ttf", "otf", "ttc", "otc"] }],
    });
    if (typeof selected === "string") {
      if (which === "font") settings.font = selected;
      else settings.font_brand = selected;
    }
  }

  function clearLogo() {
    settings.logo = "";
  }

  function suggestOutputName(): string | undefined {
    if (!inputPath || batchMode) return undefined;
    const base = inputPath.replace(/\.[^.]+$/, "");
    return `${base}_watermarked.png`;
  }

  async function pickOutputDir() {
    const selected = await open({
      directory: true,
      title: "选择批量输出目录",
    });
    if (typeof selected === "string") outputPath = selected;
  }

  function settingsPayload() {
    return {
      border_height: Math.round(n(settings.border_height)),
      border_side: Math.round(n(settings.border_side)) || null,
      font: settings.font.trim() || null,
      font_brand: settings.font_brand.trim() || null,
      font_size: Math.round(n(settings.font_size)),
      font_size_brand:
        Math.round(n(settings.font_size_brand)) > 0
          ? Math.round(n(settings.font_size_brand))
          : null,
      logo: settings.logo.trim() || null,
      logo_tint: settings.logo_tint,
      color: settings.color,
      text_color: settings.text_color,
      opacity: n(settings.opacity),
      blur_radius: Math.round(n(settings.blur_radius)),
    };
  }

  async function loadPreview(path: string) {
    previewWorking = true;
    try {
      const r = await invoke<{
        jpeg_base64: string;
        width: number;
        height: number;
        orig_width: number;
        orig_height: number;
      }>("prepare_preview", { path });
      previewUrl = `data:image/jpeg;base64,${r.jpeg_base64}`;
      previewHint = `${r.orig_width}×${r.orig_height} · 预览 ${r.width}×${r.height}`;
      void runPreview();
    } catch (e) {
      previewHint = `预览失败：${e}`;
    } finally {
      previewWorking = false;
    }
  }

  async function runPreview() {
    if (!previewSource) return;
    const seq = ++previewSeq;
    previewWorking = true;
    try {
      const r = await invoke<{ jpeg_base64: string }>("preview_watermark", {
        settings: settingsPayload(),
      });
      if (seq !== previewSeq) return;
      previewUrl = `data:image/jpeg;base64,${r.jpeg_base64}`;
    } catch {
      /* cache not ready */
    } finally {
      if (seq === previewSeq) previewWorking = false;
    }
  }

  $effect(() => {
    void settings.opacity;
    void settings.blur_radius;
    void settings.border_height;
    void settings.border_side;
    void settings.font;
    void settings.font_brand;
    void settings.font_size;
    void settings.font_size_brand;
    void settings.logo;
    void settings.logo_tint;
    void settings.text_color;
    if (!previewSource) return;
    const t = setTimeout(() => void runPreview(), 130);
    return () => clearTimeout(t);
  });

  async function loadExifPreview(path: string) {
    try {
      const data = await invoke<Record<string, string | null>>("read_exif", { path });
      const parts = [
        data.make,
        data.model,
        data.lens_model,
        data.focal_length,
        data.f_number ? `f/${data.f_number}` : null,
        data.exposure_time,
        data.iso_speed ? `ISO${data.iso_speed}` : null,
        data.date_time_original,
      ].filter(Boolean);
      exifPreview = parts.length ? parts.join(" · ") : "（无 EXIF）";
    } catch {
      exifPreview = "";
    }
  }

  function isCustomFont(value: string): boolean {
    if (!value) return false;
    return !fonts.includes(value);
  }

  async function runAdd(event: Event) {
    event.preventDefault();
    if (batchMode) {
      if (!batchDir && batchFiles.length === 0) {
        status = "请先选择文件夹或多张图片";
        return;
      }
    } else if (!inputPath) {
      status = "请先选择输入图片";
      return;
    }
    busy = true;
    status = batchMode ? "批量处理中…" : "Saving…";
    batchCurrent = 0;
    batchTotal = batchMode ? batchFiles.length : 1;
    await new Promise((r) => requestAnimationFrame(() => r(null)));
    try {
      const payload = settingsPayload();
      if (batchMode) {
        const result = batchDir
          ? await invoke<{ total: number; success: number; failed: number }>(
              "add_watermark_batch",
              {
                input: batchDir,
                recursive,
                settings: payload,
                outputDir: outputPath.trim() || null,
                overwrite,
                writeExif,
                format: format.trim() || null,
              },
            )
          : await invoke<{ total: number; success: number; failed: number }>(
              "add_watermark_paths",
              {
                paths: batchFiles,
                settings: payload,
                outputDir: outputPath.trim() || null,
                overwrite,
                writeExif,
                format: format.trim() || null,
              },
            );
        status = `批量完成：成功 ${result.success} / ${result.total}${
          result.failed ? `，失败 ${result.failed}` : ""
        }`;
      } else {
        const result = await invoke<{ output: string }>("add_watermark", {
          input: inputPath,
          settings: payload,
          output: outputPath.trim() || null,
          overwrite,
          writeExif,
          format: format.trim() || null,
        });
        status = `已保存：${result.output}`;
      }
    } catch (e) {
      status = `错误：${e}`;
    } finally {
      busy = false;
    }
  }
</script>

<div class="shell" class:ready>
  <aside class="hero">
    <div class="hero-inner">
      <p class="eyebrow">exifwatermark</p>
      <h1>毛玻璃 EXIF 水印</h1>
      <p class="lede">与 CLI 共用同一引擎。预览走降采样缓存，保存才走完整导出。</p>

      <div class="preview-frame" class:empty={!previewUrl}>
        {#if previewUrl}
          <img src={previewUrl} alt="水印预览" />
        {:else}
          <p>选择图片后显示实时预览</p>
        {/if}
        {#if previewWorking}
          <span class="preview-badge">更新中</span>
        {/if}
      </div>
      {#if previewHint}
        <p class="preview-hint">{previewHint}</p>
      {/if}

      <div class="file-card" class:has-file={!!inputPath || batchFiles.length > 0}>
        <div class="mode-row">
          <label class="check light"
            ><input type="checkbox" bind:checked={batchMode} /> 批量</label
          >
        </div>
        {#if batchMode}
          <p class="file-name">{batchDir || (batchFiles.length ? `${batchFiles.length} 个文件` : "尚未选择")}</p>
          <p class="exif">{batchFiles.length} 张 · 预览第一张</p>
        {:else if inputPath}
          <p class="file-name">{fileName}</p>
          {#if exifPreview}
            <p class="exif">{exifPreview}</p>
          {/if}
        {:else}
          <p class="file-name muted">尚未选择图片</p>
          <p class="exif">支持 JPEG / PNG / WebP / RAW…</p>
        {/if}
        <div class="row wrap">
          <button type="button" class="primary" onclick={pickInput}
            >{batchMode ? "选择图片…" : "选择图片…"}</button
          >
          {#if batchMode}
            <button type="button" class="primary" onclick={pickFolder}>选择文件夹…</button>
          {/if}
        </div>
      </div>

      <p class="status-line" class:busy-text={busy}>{status || "就绪"}</p>
    </div>
  </aside>

  <main class="controls">
    <form class="panel" onsubmit={runAdd}>
      <section class="block">
        <h2>文件</h2>
        {#if batchMode}
          <label class="check"><input type="checkbox" bind:checked={recursive} onchange={refreshBatchList} /> 递归子目录</label>
          <label class="field">
            <span>输出目录</span>
            <div class="row">
              <input type="text" bind:value={outputPath} placeholder="可选；默认写在各文件旁边" />
              <button type="button" onclick={pickOutputDir}>浏览…</button>
            </div>
          </label>
        {:else}
        <label class="field">
          <span>输出路径</span>
          <div class="row">
            <input type="text" bind:value={outputPath} placeholder="可选；默认 *_watermarked.*" />
            <button type="button" onclick={pickOutput}>另存为…</button>
          </div>
        </label>
        {/if}
        <label class="field">
          <span>Logo（中区）</span>
          <div class="row">
            <input type="text" bind:value={settings.logo} placeholder="空则自动 &lt;Brand&gt;.png" />
            <button type="button" onclick={pickLogo}>浏览…</button>
            {#if settings.logo}
              <button type="button" class="ghost" onclick={clearLogo}>清除</button>
            {/if}
          </div>
        </label>
      </section>

      <section class="block">
        <h2>毛玻璃</h2>
        <div class="grid">
          <label class="field">
            <span class="slider-label"
              >Opacity <input class="num" type="number" min="0" max="1" step="0.05" bind:value={settings.opacity} /></span
            >
            <input type="range" min="0" max="1" step="0.05" bind:value={settings.opacity} />
          </label>
          <label class="field">
            <span class="slider-label"
              >Blur <input class="num" type="number" min="0" max="10" step="1" bind:value={settings.blur_radius} /></span
            >
            <input type="range" min="0" max="10" step="1" bind:value={settings.blur_radius} />
          </label>
        </div>
      </section>

      <section class="block">
        <h2>布局</h2>
        <div class="grid">
          <label class="field">
            <span class="slider-label"
              >面板高度 <input class="num" type="number" min="0" max="200" step="2" bind:value={settings.border_height} /></span
            >
            <input type="range" min="0" max="200" step="2" bind:value={settings.border_height} />
            <span class="hint">{Math.round(n(settings.border_height)) === 0 ? "0 = 自动" : "px"}</span>
          </label>
          <label class="field">
            <span class="slider-label"
              >左右边距 <input class="num" type="number" min="0" max="80" step="1" bind:value={settings.border_side} /></span
            >
            <input type="range" min="0" max="80" step="1" bind:value={settings.border_side} />
            <span class="hint">{Math.round(n(settings.border_side)) === 0 ? "0 = 自动" : "px"}</span>
          </label>
        </div>
      </section>

      <section class="block">
        <h2>字体</h2>
        <label class="field">
          <span>筛选字体族</span>
          <input type="search" bind:value={fontFilter} placeholder="关键字过滤…" />
          <span class="hint"
            >{fontsLoading ? "加载中…" : `${filteredFonts.length} / ${fonts.length}`}</span
          >
        </label>
        <div class="grid">
          <div class="field">
            <span>正文（左/右）</span>
            <div class="row">
              <select bind:value={settings.font} disabled={fontsLoading}>
                <option value="">自动</option>
                {#if isCustomFont(settings.font)}
                  <option value={settings.font}>{settings.font}</option>
                {/if}
                {#each filteredFonts as f}
                  <option value={f}>{f}</option>
                {/each}
              </select>
              <button type="button" onclick={() => pickFontFile("font")}>文件…</button>
            </div>
          </div>
          <div class="field">
            <span>品牌（中区字）</span>
            <div class="row">
              <select bind:value={settings.font_brand} disabled={fontsLoading}>
                <option value="">自动</option>
                {#if isCustomFont(settings.font_brand)}
                  <option value={settings.font_brand}>{settings.font_brand}</option>
                {/if}
                {#each filteredFonts as f}
                  <option value={f}>{f}</option>
                {/each}
              </select>
              <button type="button" onclick={() => pickFontFile("font_brand")}>文件…</button>
            </div>
          </div>
        </div>
        <div class="grid">
          <label class="field">
            <span class="slider-label"
              >正文字号 <input class="num" type="number" min="8" max="80" step="1" bind:value={settings.font_size} /></span
            >
            <input type="range" min="8" max="80" step="1" bind:value={settings.font_size} />
            <span class="hint">≤16 按图宽自动</span>
          </label>
          <label class="field">
            <span class="slider-label"
              >品牌字号 <input class="num" type="number" min="0" max="120" step="1" bind:value={settings.font_size_brand} /></span
            >
            <input type="range" min="0" max="120" step="1" bind:value={settings.font_size_brand} />
            <span class="hint">0 = 自动；有 Logo 忽略</span>
          </label>
        </div>
        <div class="grid">
          <label class="field">
            <span>文字颜色</span>
            <div class="row">
              <input type="color" bind:value={settings.text_color} />
              <input type="text" class="hex" bind:value={settings.text_color} />
            </div>
          </label>
          <div class="checks">
            <label class="check"
              ><input type="checkbox" bind:checked={settings.logo_tint} /> Logo 着色</label
            >
          </div>
        </div>
      </section>

      <section class="block">
        <h2>输出</h2>
        <div class="grid">
          <label class="field">
            <span>格式</span>
            <select bind:value={format}>
              <option value="">跟随路径 / 输入</option>
              <option value="png">png</option>
              <option value="jpg">jpg</option>
              <option value="webp">webp</option>
            </select>
          </label>
          <div class="checks">
            <label class="check"><input type="checkbox" bind:checked={overwrite} /> 覆盖原图</label>
            <label class="check"><input type="checkbox" bind:checked={writeExif} /> 写回 EXIF</label>
          </div>
        </div>
      </section>

      <div class="actions">
        <button type="button" class="ghost" onclick={loadFonts} disabled={fontsLoading || busy}>
          刷新字体
        </button>
        <button
          type="submit"
          class="go"
          disabled={busy || (!batchMode && !inputPath) || (batchMode && batchFiles.length === 0)}
        >
          {busy ? (batchMode ? `处理 ${batchCurrent}/${batchTotal}…` : "Saving…") : batchMode ? `批量添加（${batchFiles.length}）` : "添加水印"}
        </button>
      </div>
    </form>
  </main>
</div>

{#if busy}
  <div class="saving" role="status" aria-live="polite">
    <div class="saving-card">
      <div class="pulse" aria-hidden="true"></div>
      <p>{batchMode ? `批量 ${batchCurrent}/${batchTotal || "…"}` : "Saving…"}</p>
      <p class="saving-sub">
        {batchMode
          ? batchCurrentName || "大图需要一点时间，界面不会卡死"
          : "大图需要一点时间，界面不会卡死"}
      </p>
    </div>
  </div>
{/if}

<style>
  :global(html),
  :global(body) {
    margin: 0;
    min-height: 100%;
    background: #dfe6df;
    color: #1a1d21;
    font-family: "IBM Plex Sans", "Segoe UI", "Noto Sans CJK SC", sans-serif;
  }

  .shell {
    display: grid;
    grid-template-columns: minmax(280px, 0.95fr) minmax(360px, 1.15fr);
    min-height: 100vh;
    opacity: 0;
    transform: translateY(8px);
    transition:
      opacity 0.45s ease,
      transform 0.45s ease;
  }

  .shell.ready {
    opacity: 1;
    transform: none;
  }

  .hero {
    position: relative;
    padding: 2.5rem 2rem;
    background:
      radial-gradient(1200px 500px at 10% -10%, #c8d9c8 0%, transparent 55%),
      linear-gradient(160deg, #2f5d3a 0%, #1e3a28 55%, #15261b 100%);
    color: #f3f7f3;
    overflow: hidden;
  }

  .hero::after {
    content: "";
    position: absolute;
    inset: auto -20% -30% 20%;
    height: 60%;
    background: radial-gradient(circle, rgba(255, 255, 255, 0.08), transparent 60%);
    animation: drift 12s ease-in-out infinite alternate;
    pointer-events: none;
  }

  .hero-inner {
    position: relative;
    z-index: 1;
    max-width: 36rem;
    display: flex;
    flex-direction: column;
    gap: 1rem;
    height: 100%;
  }

  .preview-frame {
    position: relative;
    margin-top: 0.4rem;
    min-height: 10rem;
    max-height: 42vh;
    background: rgba(0, 0, 0, 0.28);
    border: 1px solid rgba(255, 255, 255, 0.14);
    display: grid;
    place-items: center;
    overflow: hidden;
  }

  .preview-frame.empty p {
    margin: 0;
    opacity: 0.7;
    font-size: 0.88rem;
  }

  .preview-frame img {
    display: block;
    max-width: 100%;
    max-height: 42vh;
    object-fit: contain;
  }

  .preview-badge {
    position: absolute;
    top: 0.5rem;
    right: 0.5rem;
    font-size: 0.72rem;
    padding: 0.15rem 0.45rem;
    background: rgba(20, 32, 24, 0.7);
    border: 1px solid rgba(255, 255, 255, 0.2);
  }

  .preview-hint {
    margin: 0;
    font-size: 0.75rem;
    opacity: 0.7;
  }

  .mode-row {
    display: flex;
    gap: 0.75rem;
  }

  .check.light {
    color: inherit;
    opacity: 0.9;
  }

  .row.wrap {
    flex-wrap: wrap;
  }

  .eyebrow {
    margin: 0;
    letter-spacing: 0.14em;
    text-transform: uppercase;
    font-size: 0.75rem;
    opacity: 0.75;
  }

  h1 {
    margin: 0;
    font-size: clamp(1.8rem, 3vw, 2.4rem);
    letter-spacing: -0.03em;
    line-height: 1.15;
  }

  .lede {
    margin: 0;
    opacity: 0.85;
    line-height: 1.5;
  }

  .file-card {
    margin-top: 1rem;
    padding: 1.1rem 1.15rem;
    border: 1px solid rgba(255, 255, 255, 0.18);
    background: rgba(255, 255, 255, 0.08);
    backdrop-filter: blur(8px);
    display: flex;
    flex-direction: column;
    gap: 0.65rem;
    transition:
      transform 0.25s ease,
      background 0.25s ease;
  }

  .file-card.has-file {
    background: rgba(255, 255, 255, 0.12);
  }

  .file-card:hover {
    transform: translateY(-2px);
  }

  .file-name {
    margin: 0;
    font-weight: 600;
    word-break: break-all;
  }

  .file-name.muted {
    opacity: 0.7;
    font-weight: 500;
  }

  .exif {
    margin: 0;
    font-size: 0.82rem;
    line-height: 1.4;
    opacity: 0.8;
  }

  .status-line {
    margin-top: auto;
    font-size: 0.85rem;
    opacity: 0.8;
    word-break: break-all;
  }

  .status-line.busy-text {
    opacity: 1;
    animation: blink 1.2s ease-in-out infinite;
  }

  .controls {
    overflow: auto;
    max-height: 100vh;
    padding: 1.25rem 1.25rem 2rem;
  }

  .panel {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    animation: rise 0.5s ease 0.08s both;
  }

  .block {
    padding: 0.9rem 1rem;
    background: #f7f9f6;
    border: 1px solid #c5cec4;
  }

  .block h2 {
    margin: 0 0 0.6rem;
    font-size: 0.75rem;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: #5a675c;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    font-size: 0.88rem;
    margin-bottom: 0.55rem;
  }

  .field > span:first-child,
  .slider-label {
    font-weight: 600;
  }

  .slider-label {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.5rem;
  }

  .hint {
    font-size: 0.75rem;
    color: #6a756c;
    font-weight: 400;
  }

  .row {
    display: flex;
    gap: 0.45rem;
    align-items: center;
  }

  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.65rem 0.9rem;
  }

  input[type="text"],
  input[type="search"],
  input[type="number"],
  select {
    flex: 1;
    min-width: 0;
    padding: 0.45rem 0.55rem;
    border: 1px solid #a8b3a7;
    background: #fff;
    color: inherit;
    font: inherit;
  }

  input.num {
    width: 4.2rem;
    flex: 0 0 auto;
    text-align: right;
  }

  input.hex {
    max-width: 7rem;
    font-family: ui-monospace, monospace;
  }

  input[type="color"] {
    width: 2.3rem;
    height: 2rem;
    padding: 0;
    border: 1px solid #a8b3a7;
    background: #fff;
  }

  input[type="range"] {
    width: 100%;
    accent-color: #2f5d3a;
  }

  .checks {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    justify-content: center;
    padding-top: 0.9rem;
  }

  .check {
    display: flex;
    gap: 0.35rem;
    align-items: center;
    font-weight: 400;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.6rem;
    padding-top: 0.25rem;
  }

  button {
    padding: 0.5rem 0.9rem;
    border: 1px solid #2f5d3a;
    background: transparent;
    color: #2f5d3a;
    font: inherit;
    cursor: pointer;
    white-space: nowrap;
    transition:
      background 0.2s ease,
      color 0.2s ease,
      transform 0.15s ease;
  }

  button:hover:not(:disabled) {
    transform: translateY(-1px);
  }

  button.primary,
  button.go {
    background: #2f5d3a;
    color: #f4f7f4;
  }

  .hero button.primary {
    border-color: rgba(255, 255, 255, 0.45);
    background: #f4f7f4;
    color: #1e3a28;
    align-self: flex-start;
  }

  button.ghost {
    color: #2f5d3a;
  }

  button:disabled {
    opacity: 0.55;
    cursor: not-allowed;
    transform: none;
  }

  .saving {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: grid;
    place-items: center;
    background: rgba(20, 32, 24, 0.35);
    backdrop-filter: blur(4px);
    animation: fadeIn 0.2s ease;
  }

  .saving-card {
    min-width: 220px;
    padding: 1.4rem 1.6rem;
    background: #f7f9f6;
    border: 1px solid #c5cec4;
    text-align: center;
    box-shadow: 0 12px 40px rgba(0, 0, 0, 0.18);
    animation: pop 0.25s ease;
  }

  .saving-card p {
    margin: 0.35rem 0 0;
    font-weight: 600;
  }

  .saving-sub {
    font-weight: 400 !important;
    font-size: 0.82rem;
    color: #5a675c;
  }

  .pulse {
    width: 2.2rem;
    height: 2.2rem;
    margin: 0 auto;
    border-radius: 50%;
    border: 3px solid #c5cec4;
    border-top-color: #2f5d3a;
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  @keyframes fadeIn {
    from {
      opacity: 0;
    }
    to {
      opacity: 1;
    }
  }

  @keyframes pop {
    from {
      opacity: 0;
      transform: scale(0.96) translateY(6px);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }

  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(10px);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }

  @keyframes drift {
    from {
      transform: translateX(0);
    }
    to {
      transform: translateX(-8%);
    }
  }

  @keyframes blink {
    50% {
      opacity: 0.55;
    }
  }

  @media (max-width: 900px) {
    .shell {
      grid-template-columns: 1fr;
      min-height: auto;
    }

    .controls {
      max-height: none;
    }

    .grid {
      grid-template-columns: 1fr;
    }
  }
</style>
