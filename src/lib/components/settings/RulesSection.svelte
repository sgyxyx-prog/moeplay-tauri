<script lang="ts">
  // 设置页「内置源规则」区块（spec task-02 Step 7.5）：
  // 展示规则包版本/来源/更新时间/数量，「检查更新」「立即健康检查」按钮。
  import { onMount } from "svelte";
  import { uiStore } from "../../stores/ui.svelte";
  import {
    checkAndUpdateRules,
    getRulesMeta,
    importExternalRules,
    importKazumiRules,
    probeHealth,
    type ExternalRuleFormat,
    type ExternalRuleImportReport,
    type HealthProbeResult,
    type RulesMetaInfo,
  } from "../../api/rules";
  import Card from "../ui/Card.svelte";
  import Button from "../ui/Button.svelte";
  import Icon from "../Icon.svelte";
  import "./settings-shared.css";

  let meta: RulesMetaInfo | null = $state(null);
  let checking = $state(false);
  let probing = $state(false);
  let syncingKazumi = $state(false);

  const MAX_IMPORT_BYTES = 2 * 1024 * 1024;
  let importOpen = $state(false);
  let importPayload = $state("");
  let importFilename = $state<string | null>(null);
  let importing = $state(false);
  let importError = $state<string | null>(null);
  let importReport = $state<ExternalRuleImportReport | null>(null);
  let fileInputEl = $state<HTMLInputElement | null>(null);

  const formatLabels: Record<ExternalRuleFormat, string> = {
    native: "MoePlay 原生 JSON",
    legado: "Legado 书源 JSON",
    mangayomi: "Mangayomi JS 插件",
  };

  const payloadBytes = $derived(new TextEncoder().encode(importPayload).length);

  function probeFor(sourceId: string): HealthProbeResult | undefined {
    return importReport?.probeResults.find((p) => p.sourceId === sourceId);
  }

  function formatLatency(probe: HealthProbeResult | undefined): string {
    if (!probe) return "未探测";
    if (probe.ok) return `${probe.latencyMs} ms`;
    return `${probe.latencyMs} ms · 失败`;
  }

  async function onPickFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    importError = null;
    if (file.size > MAX_IMPORT_BYTES) {
      importError = `文件超过 2 MiB 上限（当前 ${file.size.toLocaleString()} 字节）`;
      input.value = "";
      return;
    }
    try {
      importPayload = await file.text();
      importFilename = file.name;
      importReport = null;
    } catch (e) {
      importError = `读取文件失败：${String(e)}`;
    } finally {
      input.value = "";
    }
  }

  function onClearImport() {
    importPayload = "";
    importFilename = null;
    importError = null;
    importReport = null;
  }

  async function onSubmitImport() {
    if (!importPayload.trim()) {
      importError = "请先选择文件或粘贴规则内容";
      return;
    }
    if (payloadBytes > MAX_IMPORT_BYTES) {
      importError = `内容超过 2 MiB 上限（当前 ${payloadBytes.toLocaleString()} 字节）`;
      return;
    }
    importing = true;
    importError = null;
    try {
      const report = await importExternalRules(importPayload, importFilename ?? undefined);
      importReport = report;
      const summary = `已导入 ${report.imported.length} 条${report.skipped.length > 0 ? `，跳过 ${report.skipped.length} 条` : ""}`;
      uiStore.notify(
        `${formatLabels[report.detectedFormat]} · ${summary}`,
        report.imported.length > 0 ? "success" : "error",
      );
      if (report.imported.length > 0) {
        meta = await getRulesMeta().catch(() => meta);
      }
    } catch (e) {
      importReport = null;
      importError = String(e);
      uiStore.notify(`导入失败：${String(e)}`, "error");
    } finally {
      importing = false;
    }
  }

    async function onSyncKazumi() {
      syncingKazumi = true;
      try {
        const result = await importKazumiRules(true);
        const total = result.imported + result.unchanged;
        uiStore.notify(
          `Kazumi 规则库同步完成：${total} 个源可用（新增 ${result.imported}，跳过 ${result.unchanged}）`,
          result.syncFailed > 0 ? "error" : "success",
        );
      } catch (e) {
        uiStore.notify(`Kazumi 同步失败：${String(e)}`, "error");
      } finally {
        syncingKazumi = false;
      }
    }

  onMount(() => {
    void getRulesMeta()
      .then((m) => {
        meta = m;
      })
      .catch(() => {
        meta = null;
      });
  });

  function formatTs(ts: number | null | undefined): string {
    if (ts == null) return "—";
    try {
      return new Date(ts * 1000).toLocaleString();
    } catch {
      return String(ts);
    }
  }

  async function onCheckUpdate() {
    checking = true;
    try {
      const result = await checkAndUpdateRules(true);
      if (result.status === "updated") {
        uiStore.notify(`规则已更新至 v${result.toVersion}（${result.updatedRules} 条）`, "success");
      } else if (result.status === "alreadyLatest") {
        uiStore.notify("已是最新", "info");
      } else {
        // FallbackCached：更新失败，已继续使用本地规则（FR-04 用户无感知中断）
        uiStore.notify("更新失败，已继续使用本地规则", "info");
      }
      meta = await getRulesMeta().catch(() => meta);
    } catch (e) {
      uiStore.notify(`检查更新失败：${String(e)}`, "error");
    } finally {
      checking = false;
    }
  }

  async function onProbeHealth() {
    probing = true;
    try {
      const results = await probeHealth();
      const ok = results.filter((r) => r.ok).length;
      uiStore.notify(`健康检查完成：${ok}/${results.length} 个源可用`, "success");
    } catch (e) {
      uiStore.notify(`健康检查失败：${String(e)}`, "error");
    } finally {
      probing = false;
    }
  }
</script>

<span class="section-anchor" id="settings-rules" aria-hidden="true"></span>
<Card class="s-section" padding="lg" ariaLabel="settings-rules">
  <div class="s-head">
    <h2 class="s-title"><Icon name="layers" size={17} className="s-title-ic" /> 内置源规则<span class="s-title-sub">RULES / ルール</span></h2>
  </div>

  <p class="s-note">内置源规则包可带签名校验静默热更新；健康检查探测各源搜索可用性，异常源在源列表中沉底显示。</p>

  <div class="src-grid">
    <div class="src-item">
      <div class="src-info">
        <span class="src-name">规则包版本</span>
        <span class="src-desc" data-testid="rules-meta-version">{meta?.packageVersion ?? "…"}</span>
      </div>
    </div>
    <div class="src-item">
      <div class="src-info">
        <span class="src-name">来源</span>
        <span class="src-desc" data-testid="rules-meta-source">
          {meta ? (meta.source === "remoteCache" ? "远端缓存" : "内置") : "…"}
        </span>
      </div>
    </div>
    <div class="src-item">
      <div class="src-info">
        <span class="src-name">更新时间</span>
        <span class="src-desc" data-testid="rules-meta-updated">{meta ? formatTs(meta.updatedAt) : "…"}</span>
      </div>
    </div>
    <div class="src-item">
      <div class="src-info">
        <span class="src-name">规则数量</span>
        <span class="src-desc" data-testid="rules-meta-count">{meta?.ruleCount ?? "…"} 条</span>
      </div>
    </div>
  </div>

  <div class="s-divider"></div>

  <div class="src-item">
    <div class="src-info">
      <span class="src-name">检查更新</span>
      <span class="src-desc">从远端规则仓库拉取最新规则包；网络/签名失败自动继续使用本地规则</span>
    </div>
    <Button
      size="sm"
      variant="secondary"
      press={onCheckUpdate}
      loading={checking}
    >
      检查更新
    </Button>
  </div>

  <div class="src-item">
    <div class="src-info">
      <span class="src-name">立即健康检查</span>
      <span class="src-desc">对全部内置源执行一次搜索探测，刷新健康状态并落盘</span>
    </div>
    <Button
      size="sm"
      variant="secondary"
      press={onProbeHealth}
      loading={probing}
    >
      立即健康检查
    </Button>
  </div>

  <div class="src-item">
    <div class="src-info">
      <span class="src-name">同步 Kazumi 规则库</span>
      <span class="src-desc">从 kazumi 官方规则仓库（KazumiRules）拉取最新源；kazumi 更新源后点这里即可跟进，无需等应用更新</span>
    </div>
    <Button
      size="sm"
      variant="secondary"
      press={onSyncKazumi}
      loading={syncingKazumi}
    >
      同步 Kazumi 源
    </Button>
  </div>

  <div class="src-item">
    <div class="src-info">
      <span class="src-name">导入外部规则</span>
      <span class="src-desc">自动识别 MoePlay 原生 JSON、Legado 书源 JSON（单条或数组）与 Mangayomi JS 插件，导入后自动快速探测</span>
    </div>
    <span data-testid="rules-import-toggle">
      <Button
        size="sm"
        variant="secondary"
        press={() => { importOpen = !importOpen; }}
      >
        {importOpen ? "收起面板" : "导入规则"}
      </Button>
    </span>
  </div>

  {#if importOpen}
    <div class="import-panel" data-testid="rules-import-panel">
      <div class="import-toolbar">
        <input
          bind:this={fileInputEl}
          type="file"
          accept=".json,.js,.mjs"
          class="import-file-input"
          onchange={onPickFile}
        />
        <Button
          size="sm"
          variant="secondary"
          press={() => fileInputEl?.click()}
          disabled={importing}
        >
          选择文件（.json / .js）
        </Button>
        {#if importFilename}
          <span class="import-filename">{importFilename}</span>
        {:else}
          <span class="import-hint">或直接在下方粘贴内容（上限 2 MiB）</span>
        {/if}
      </div>

      <textarea
        class="import-textarea"
        bind:value={importPayload}
        placeholder="粘贴 MoePlay JSON、Legado 书源 JSON（单条/数组）或 Mangayomi JS 源码…"
        spellcheck="false"
        aria-label="外部规则源码"
      ></textarea>

      <div class="import-actions">
        <span class="import-bytes" class:is-over={payloadBytes > MAX_IMPORT_BYTES}>
          {payloadBytes.toLocaleString()} / {MAX_IMPORT_BYTES.toLocaleString()} 字节
        </span>
        <div class="import-btns">
          <Button
            size="sm"
            variant="ghost"
            press={onClearImport}
            disabled={importing || (!importPayload && !importReport && !importError)}
          >
            清空
          </Button>
          <Button
            size="sm"
            variant="primary"
            press={onSubmitImport}
            loading={importing}
            disabled={!importPayload.trim() || payloadBytes > MAX_IMPORT_BYTES}
          >
            导入并检测
          </Button>
        </div>
      </div>

      {#if importError}
        <p class="import-error" role="alert">{importError}</p>
      {/if}

      {#if importReport}
        <div class="import-report" data-testid="external-import-report">
          <div class="import-report-head">
            <span>{formatLabels[importReport.detectedFormat]}</span>
            <span class="import-report-summary">
              成功 {importReport.imported.length} 条 · 跳过 {importReport.skipped.length} 条
            </span>
          </div>

          {#if importReport.imported.length > 0}
            <ul class="import-list">
              {#each importReport.imported as item (item.id)}
                {@const probe = probeFor(item.id)}
                <li class="import-row">
                  <div class="import-row-main">
                    <span class="import-row-name">{item.name}</span>
                    <span class="import-row-meta">{item.contentType} · {item.id} · {item.baseUrl}</span>
                  </div>
                  <span
                    class="import-latency"
                    class:is-ok={probe?.ok === true}
                    class:is-fail={probe?.ok === false}
                    title={probe?.error ?? undefined}
                  >
                    {formatLatency(probe)}
                  </span>
                </li>
              {/each}
            </ul>
          {/if}

          {#if importReport.skipped.length > 0}
            <ul class="import-list import-list--skipped">
              {#each importReport.skipped as item (`${item.index}-${item.name ?? ""}`)}
                <li class="import-row">
                  <div class="import-row-main">
                    <span class="import-row-name">跳过项 #{item.index + 1}{item.name ? ` · ${item.name}` : ""}</span>
                    <span class="import-row-reason">{item.reason}</span>
                  </div>
                </li>
              {/each}
            </ul>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
</Card>

<style>
  .import-panel {
    margin-top: 8px;
    padding: 16px;
    border: 1px solid var(--border);
    border-radius: 2px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .import-toolbar {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }

  .import-file-input {
    display: none;
  }

  .import-filename {
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--text-primary);
  }

  .import-hint {
    font-size: 12px;
    color: var(--text-muted);
  }

  :global(:root .s-section) textarea.import-textarea {
    width: 100%;
    min-height: 148px;
    resize: vertical;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: 2px;
    font-family: var(--font-mono);
    font-size: 12px;
    line-height: 1.55;
    color: var(--text-primary);
    background: transparent;
    box-sizing: border-box;
  }

  :global(:root .s-section) textarea.import-textarea:focus-visible {
    border-color: var(--text-primary);
    outline: none;
  }

  .import-actions {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .import-bytes {
    font-family: var(--font-mono);
    font-size: 11.5px;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
  }

  .import-bytes.is-over {
    color: var(--color-error);
  }

  .import-btns {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .import-error {
    margin: 0;
    padding: 8px 12px;
    border-left: 2px solid var(--color-error);
    font-size: 12px;
    line-height: 1.5;
    color: var(--color-error);
  }

  .import-report {
    border-top: 1px solid var(--border);
    padding-top: 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .import-report-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    font-size: 12.5px;
    font-weight: 500;
    color: var(--text-primary);
  }

  .import-report-summary {
    font-family: var(--font-mono);
    font-size: 11.5px;
    font-weight: 400;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }

  .import-list {
    list-style: none;
    margin: 0;
    padding: 0;
    border-top: 1px solid var(--border);
  }

  .import-list--skipped {
    border-top-style: dashed;
  }

  .import-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 8px 0;
    border-bottom: 1px solid var(--border);
  }

  .import-row:last-child {
    border-bottom: none;
  }

  .import-row-main {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .import-row-name {
    font-size: 12.5px;
    color: var(--text-primary);
  }

  .import-row-meta {
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text-dim);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .import-row-reason {
    font-size: 11.5px;
    color: var(--color-error);
    line-height: 1.45;
  }

  .import-latency {
    flex-shrink: 0;
    font-family: var(--font-mono);
    font-size: 11.5px;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
  }

  .import-latency.is-ok {
    color: var(--text-primary);
  }

  .import-latency.is-fail {
    color: var(--color-error);
  }
</style>
