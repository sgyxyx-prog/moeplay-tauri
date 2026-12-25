<script lang="ts">
  import Card from "../../components/ui/Card.svelte";
  import Icon from "../../components/Icon.svelte";
  import SourceCenterPanel from "./SourceCenterPanel.svelte";
  import { createSourceCenterStore, type SourceCenterStore } from ".";
  import {
    CAPABILITY_LABELS,
    SOURCE_ADAPTER_MANIFESTS,
    SOURCE_ECOSYSTEM_LABELS,
  } from "../../sources/sourceRegistry";
  import { importExternalRules, type ExternalRuleImportReport } from "../../api/rules";
  export let store: SourceCenterStore = createSourceCenterStore();
  let importOpen = false;
  let importPayload = "";
  let importFilename = "";
  let importBusy = false;
  let importError = "";
  let importReport: ExternalRuleImportReport | null = null;
  let importFileInput: HTMLInputElement | undefined;

  async function handleImportFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    importFilename = file.name;
    importPayload = await file.text();
    importError = "";
    importReport = null;
    input.value = "";
  }

  async function submitExternalImport() {
    const text = importPayload.trim();
    if (!text) {
      importError = "请先选择规则文件或粘贴内容。";
      return;
    }
    importBusy = true;
    importError = "";
    importReport = null;
    try {
      importReport = await importExternalRules(text, importFilename || undefined);
    } catch (err) {
      importError = err instanceof Error ? err.message : String(err);
    } finally {
      importBusy = false;
    }
  }
  const novelSources = SOURCE_ADAPTER_MANIFESTS.filter((source) => source.mediaType === "novel" && source.lifecycle === "active");
  const gameMetadataSources = SOURCE_ADAPTER_MANIFESTS.filter(
    (source) => source.mediaType === "game" && source.id !== "local-game-library",
  );

  const lifecycleLabel = {
    active: "可接入",
    planned: "待配置",
    reference: "资料参考",
  } as const;
</script>

<section class="source-center-page" data-testid="source-center-page">
  <Card class="head" padding="md">
    <div><span class="eyebrow">来源控制</span><h1>来源中心</h1><p>统一查看动画、漫画、小说和外部运行时来源，并显示自动选择所依据的健康度。</p></div>
    <div class="safety" aria-label="来源中心安全说明"><Icon name="check" size={16} /><span>扩展目录只读取元数据，不下载或执行第三方扩展代码。</span></div>
  </Card>
  <Card class="novel-sources" padding="md">
    <div class="novel-source-title"><span class="eyebrow">公版文学来源</span><h2>内置小说来源</h2><p>只接入公版或自由许可目录；下载能力仅对上游明确提供的合法文件开放。</p></div>
    <div class="novel-source-grid">
      {#each novelSources as source (source.id)}
        <article><Icon name="book" size={20} /><div><strong>{source.name}</strong><span>{source.capabilities.map((capability) => capability === "text" ? "正文" : capability === "download" ? "下载" : capability === "search" ? "搜索" : capability === "detail" ? "详情" : capability === "chapters" ? "目录" : "元数据").join(" · ")}</span><small>{source.note}</small></div><b>已内置</b></article>
      {/each}
    </div>
  </Card>
  <Card class="game-sources" padding="md">
    <div class="novel-source-title">
      <span class="eyebrow">资料目录</span>
      <h2>视觉小说与游戏资料源</h2>
      <p>Windows 与 Android 共用同一份元数据目录；这里只提供检索、详情和正版商店入口，不包含受版权保护内容的下载。</p>
    </div>
    <div class="game-source-grid">
      {#each gameMetadataSources as source (source.id)}
        <article>
          <Icon name="gamepad" size={20} />
          <div>
            <strong>{source.name}</strong>
            <span>{SOURCE_ECOSYSTEM_LABELS[source.ecosystem]} · {source.capabilities.map((capability) => CAPABILITY_LABELS[capability]).join(" · ")}</span>
            <small>{source.note}</small>
          </div>
          <b class:planned={source.lifecycle === "planned"} class:reference={source.lifecycle === "reference"}>{lifecycleLabel[source.lifecycle]}</b>
        </article>
      {/each}
    </div>
  </Card>
  <Card class="source-panel-wrap" padding="md"><SourceCenterPanel {store} /></Card>
  <Card class="external-import-card" padding="md">
    <div class="import-head">
      <div>
        <span class="eyebrow">自定义来源</span>
        <h2>导入外部规则</h2>
        <p>支持 MoePlay 原生 JSON、Legado 书源 JSON 与 Mangayomi 漫源 JS；导入前会经本地沙箱校验并探测连通性。</p>
      </div>
      <button type="button" class="import-toggle" on:click={() => (importOpen = !importOpen)} data-testid="source-center-import-toggle">
        {importOpen ? "收起" : "打开导入"}
      </button>
    </div>
    {#if importOpen}
      <div class="import-body" data-testid="source-center-import-panel">
        <div class="import-toolbar">
          <input bind:this={importFileInput} type="file" accept=".json,.js,.mjs" on:change={handleImportFile} hidden />
          <button type="button" class="import-btn" on:click={() => importFileInput?.click()}>选择文件</button>
          {#if importFilename}<span class="import-file">{importFilename}</span>{/if}
          <span class="import-size">{new TextEncoder().encode(importPayload).length.toLocaleString()} / 2,097,152 字节</span>
        </div>
        <textarea class="import-textarea" bind:value={importPayload} rows={6} placeholder="粘贴 Legado 书源 JSON、Mangayomi JS 插件或原生规则 JSON…"></textarea>
        <div class="import-actions">
          <button type="button" class="import-btn primary" disabled={importBusy} on:click={submitExternalImport}>
            {importBusy ? "校验导入中…" : "校验并导入"}
          </button>
          {#if importPayload}<button type="button" class="import-btn" on:click={() => { importPayload = ""; importFilename = ""; importError = ""; importReport = null; }}>清空</button>{/if}
        </div>
        {#if importError}<p class="import-error">{importError}</p>{/if}
        {#if importReport}
          <div class="import-report" data-testid="source-center-import-report">
            <div class="import-summary">
              识别格式：<strong>{importReport.detectedFormat === "legado" ? "Legado 书源" : importReport.detectedFormat === "mangayomi" ? "Mangayomi 扩展" : "原生规则"}</strong>
              · 成功 {importReport.imported.length} 项 · 跳过 {importReport.skipped.length} 项
            </div>
            {#each importReport.imported as item (item.id)}
              {@const probe = importReport.probeResults.find((p) => p.sourceId === item.id)}
              <div class="import-row">
                <span>{item.name}</span>
                <small>{item.contentType} · {probe ? (probe.ok ? `${probe.latencyMs} ms` : (probe.error ?? "暂不可达")) : "已导入"}</small>
              </div>
            {/each}
            {#each importReport.skipped as skip (`${skip.index}-${skip.name ?? ""}`)}
              <div class="import-row skipped">
                <span>{skip.name ?? `条目 ${skip.index + 1}`}</span>
                <small>{skip.reason}</small>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
  </Card>
</section>

<style>
  .source-center-page { min-width: 0; height: 100%; padding: clamp(20px, 2.4vw, 32px); overflow: auto; display: grid; align-content: start; gap: 18px; background: var(--bg-void, var(--bg-base)); }
  :global(.head) { display: flex; justify-content: space-between; align-items: center; gap: 20px; border-radius: 3px; border-color: rgba(240, 237, 230, 0.09); background: var(--bg-surface); box-shadow: none; }
  .eyebrow { display: block; margin-bottom: 6px; color: var(--text-muted); font-size: 11px; line-height: 1; letter-spacing: 0.1em; }
  h1, h2 { margin: 0; color: var(--text-primary); font: 600 clamp(24px, 3vw, 32px)/1.15 var(--font-display, "Shippori Mincho", "Noto Serif SC", Georgia, serif); letter-spacing: -0.02em; }
  h2 { font-size: 19px; }
  p { margin: 8px 0 0; color: var(--text-muted); font-size: 13px; line-height: 1.6; }
  .safety { max-width: 340px; display: flex; gap: 8px; align-items: center; padding: 10px 12px; border: 1px solid rgba(240, 237, 230, 0.09); border-radius: 2px; color: var(--text-secondary); background: var(--bg-deep, var(--bg-elev)); font-size: 12px; line-height: 1.5; }
  .safety :global(.icon) { color: var(--accent); flex: 0 0 auto; }
  :global(.novel-sources), :global(.game-sources), :global(.source-panel-wrap) { display: grid; gap: 14px; border-radius: 3px; border-color: rgba(240, 237, 230, 0.09); background: var(--bg-surface); box-shadow: none; font-variant-numeric: tabular-nums; }
  .novel-source-grid, .game-source-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; }
  .novel-source-grid article, .game-source-grid article {
    min-width: 0;
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: start;
    gap: 12px;
    padding: 15px 16px;
    border: 1px solid rgba(240, 237, 230, 0.1);
    border-radius: 3px;
    background: color-mix(in srgb, var(--bg-deep, var(--bg-elev)) 86%, transparent);
    transition: border-color 150ms ease, background 150ms ease, transform 150ms ease;
  }
  .novel-source-grid article:hover, .game-source-grid article:hover {
    border-color: color-mix(in srgb, var(--accent, #c9b896) 44%, rgba(240, 237, 230, 0.18));
    background: color-mix(in srgb, var(--bg-hover, #1f1f24) 80%, transparent);
    transform: translateY(-1px);
  }
  .novel-source-grid article > :global(.icon), .game-source-grid article > :global(.icon) { color: var(--accent); margin-top: 2px; }
  .novel-source-grid article div, .game-source-grid article div { min-width: 0; display: grid; gap: 4px; }
  .novel-source-grid strong, .game-source-grid strong { color: var(--text-primary); font-size: 13.5px; font-weight: 550; }
  .novel-source-grid span, .novel-source-grid small, .game-source-grid span, .game-source-grid small { color: var(--text-muted); font-size: 11.5px; line-height: 1.5; }
  .novel-source-grid b {
    padding: 3px 8px;
    border: 1px solid rgba(74, 222, 128, 0.36);
    border-radius: 2px;
    background: rgba(74, 222, 128, 0.1);
    color: #86efac;
    font-size: 10.5px;
    font-weight: 500;
    line-height: 1.2;
    white-space: nowrap;
  }
  .game-source-grid b {
    padding: 3px 8px;
    border: 1px solid color-mix(in srgb, var(--accent, #c9b896) 42%, transparent);
    border-radius: 2px;
    background: color-mix(in srgb, var(--accent, #c9b896) 11%, transparent);
    color: var(--accent, #c9b896);
    font-size: 10.5px;
    font-weight: 500;
    line-height: 1.2;
    white-space: nowrap;
  }
  .game-source-grid b.planned { border-color: rgba(251, 191, 36, 0.35); background: rgba(251, 191, 36, 0.08); color: #fcd34d; }
  .game-source-grid b.reference { border-color: rgba(240, 237, 230, 0.16); background: transparent; color: var(--text-muted); }
  :global(.external-import-card) { display: grid; gap: 12px; border-radius: 3px; border-color: rgba(240, 237, 230, 0.09); background: var(--bg-surface); box-shadow: none; font-variant-numeric: tabular-nums; }
  .import-head { display: flex; justify-content: space-between; align-items: flex-start; gap: 16px; }
  .import-body { display: grid; gap: 10px; padding-top: 12px; border-top: 1px solid rgba(240, 237, 230, 0.09); }
  .import-toolbar, .import-actions { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  .import-file, .import-size { color: var(--text-muted); font-size: 11px; }
  .import-size { margin-left: auto; }
  .import-toggle, .import-btn { padding: 7px 14px; border: 1px solid rgba(240, 237, 230, 0.16); border-radius: 2px; background: transparent; color: var(--text-primary); font-size: 12px; cursor: pointer; white-space: nowrap; }
  .import-btn.primary { background: var(--text-primary); color: var(--bg-void, #0b0b0c); border-color: var(--text-primary); font-weight: 500; }
  .import-btn:disabled { opacity: 0.55; cursor: wait; }
  .import-textarea { width: 100%; box-sizing: border-box; padding: 10px 12px; border: 1px solid rgba(240, 237, 230, 0.12); border-radius: 2px; background: var(--bg-deep, #0e0e10); color: var(--text-primary); font: 12px/1.55 ui-monospace, SFMono-Regular, Menlo, monospace; resize: vertical; }
  .import-error { margin: 0; color: #e28f88; font-size: 12px; }
  .import-report { display: grid; gap: 6px; padding-top: 10px; border-top: 1px solid rgba(240, 237, 230, 0.09); font-size: 12px; }
  .import-summary { color: var(--text-secondary); }
  .import-row { display: flex; justify-content: space-between; gap: 12px; padding: 6px 0; border-bottom: 1px solid rgba(240, 237, 230, 0.06); color: var(--text-primary); }
  .import-row small { color: var(--text-muted); }
  .import-row.skipped small { color: #d8a97b; }
  @media (max-width: 760px) { .source-center-page { padding: 14px; } :global(.head), .import-head { align-items: flex-start; flex-direction: column; } .safety { max-width: none; } .novel-source-grid, .game-source-grid { grid-template-columns: 1fr; } }
</style>
