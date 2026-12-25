<script lang="ts">
  import EmptyState from "./EmptyState.svelte";
  import { spotlight } from "../actions/spotlight";
  import { scrapeGame, type ScrapeResult, type ScrapeSourceOptions, type ScrapeSourceStatus } from "../api";
  import { i18n } from "../stores/i18n.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import { uiStore } from "../stores/ui.svelte";
  import { Button } from "./ui";
  import { PageShell, PageHeader, AsyncState, type ViewState } from "./ui-v2";

  const sources: { key: keyof ScrapeSourceOptions | "vndb" | "bangumi"; label: string; settingKey: string }[] = [
    { key: "vndb", label: "VNDB", settingKey: "vndb_enabled" },
    { key: "bangumi", label: "Bangumi", settingKey: "bangumi_enabled" },
    { key: "dlsite", label: "DLsite", settingKey: "dlsite_enabled" },
    { key: "kungal", label: "Kungal", settingKey: "kungal_enabled" },
    { key: "steam", label: "Steam", settingKey: "steam_enabled" },
    { key: "pcgw", label: "PCGW", settingKey: "pcgw_enabled" },
    { key: "erogamescape", label: "ErogameScape", settingKey: "erogamescape_enabled" },
    { key: "ymgal", label: "Ymgal", settingKey: "ymgal_enabled" },
  ];

  let query = $state("");
  let strategy = $state("full");
  let loading = $state(false);
  let results = $state<ScrapeResult[]>([]);
  let sourceStatus = $state<ScrapeSourceStatus[]>([]);
  let progress = $state<string[]>([]);
  let selectedIndex = $state(0);
  const selectedResult = $derived(results[selectedIndex] ?? null);

  function isEnabled(key: string): boolean {
    return !!(settingsStore.settings as any)[key];
  }

  async function toggleSource(settingKey: string) {
    const s = settingsStore.settings as any;
    await settingsStore.save({ ...s, [settingKey]: !s[settingKey] });
    uiStore.notify("设置已保存", "success");
  }

  const enabledCount = $derived(sources.filter(s => isEnabled(s.settingKey)).length);

  async function runScrape() {
    if (!query.trim()) return;
    loading = true;
    progress = [`${strategyLabel(strategy)}：${query}`];
    try {
      const s = settingsStore.settings;
      const opts: ScrapeSourceOptions = {
        dlsite: s.dlsite_enabled ?? true,
        touchgal: s.touchgal_enabled ?? true,
        erogamescape: s.erogamescape_enabled ?? true,
        ymgal: s.ymgal_enabled ?? true,
        kungal: s.kungal_enabled ?? true,
        steam: s.steam_enabled ?? true,
        pcgw: s.pcgw_enabled ?? true,
      };
      const resp = await scrapeGame(query, s.vndb_enabled, s.bangumi_enabled, opts);
      results = resp.results;
      sourceStatus = resp.source_status;
      selectedIndex = 0;
      const okCount = sourceStatus.filter(s => s.ok).length;
      const failCount = sourceStatus.filter(s => !s.ok).length;
      progress = [...progress, `完成：${results.length} 条结果（${okCount} 源成功，${failCount} 源失败）`];
    } catch (error) {
      progress = [...progress, `失败：${String(error)}`];
    } finally {
      loading = false;
    }
  }

  function strategyLabel(value: string) {
    return value === "incremental" ? "增量刮削" : value === "patch" ? "补缺刮削" : "完整刮削";
  }

  function matchScore(result: ScrapeResult, index: number) {
    const ratingBase = result.rating ? Math.round(result.rating * 10) : 84;
    return Math.max(58, Math.min(98, ratingBase - index * 4));
  }

  const lastProgress = $derived(progress[progress.length - 1] ?? "");
  // 三态统一：未刮削 idle（progress 为空门闩，未刮削≠无结果）/ 刮削中 loading /
  // 末条进度为“失败：”时 error（主行动重试 = runScrape）/ 有进度与结果 ready。
  const scrapeState = $derived<ViewState>(
    loading
      ? "loading"
      : progress.length === 0
        ? "empty"
        : lastProgress.startsWith("失败：")
          ? "error"
          : "ready",
  );
</script>

<PageShell as="div" width="full" scrollable={false} class="scraper-v2-shell" labelledBy="scraper-page-title" ariaLabel={i18n.t("scraper.title")}>
  <div class="scraper-page">
    <div class="v2-grain sp-grain" aria-hidden="true"></div>

    <PageHeader
      id="scraper-page-title"
      class="sp-header"
      eyebrow="スクレイプ / SCRAPER"
      title={i18n.t("scraper.title")}
      description={i18n.t("scraper.subtitle")}
    >
      {#snippet actions()}
        <div class="head-stats">
          <span>{i18n.t("scraper.stats_sources", { count: enabledCount })}</span>
          <span>{i18n.t("scraper.stats_results", { count: results.length })}</span>
        </div>
        <Button press={runScrape} disabled={loading}>
          {loading ? i18n.t("scraper.running") : i18n.t("scraper.run")}
        </Button>
      {/snippet}
    </PageHeader>

    <div class="sp-content">
      <div class="toolbar">
        <input bind:value={query} placeholder={i18n.t("scraper.query_placeholder")} aria-label={i18n.t("scraper.query_aria")} onkeydown={(event) => event.key === "Enter" && runScrape()} />
        <select bind:value={strategy} aria-label={i18n.t("scraper.strategy_aria")}>
          <option value="full">{i18n.t("scraper.strategy_full")}</option>
          <option value="incremental">{i18n.t("scraper.strategy_incremental")}</option>
          <option value="patch">{i18n.t("scraper.strategy_patch")}</option>
        </select>
      </div>

      <div class="content-grid">
        <section class="panel candidate-panel">
          <div class="panel-head">
            <div>
              <p class="eyebrow">来源与候选</p>
              <h2>{i18n.t("scraper.candidates_title")}</h2>
            </div>
            <span class="tabular-num">{enabledCount}/{sources.length}</span>
          </div>

          <div class="source-list">
            {#each sources as source}
              <label class="source" class:enabled={isEnabled(source.settingKey)}>
                <input type="checkbox" checked={isEnabled(source.settingKey)} onchange={() => toggleSource(source.settingKey)} />
                <span>{source.label}</span>
                <em>{isEnabled(source.settingKey) ? "已启用" : "已停用"}</em>
              </label>
            {/each}
          </div>

          {#if sourceStatus.length}
            <div class="source-status">
              {#each sourceStatus as st}
                <span class="src-st" class:ok={st.ok} class:fail={!st.ok} title={st.error ?? ""}>
                  {st.source}
                  {#if st.ok}
                    {st.count}
                  {:else}
                    ✕
                  {/if}
                </span>
              {/each}
            </div>
          {/if}

          {#if results.length}
            <div class="candidate-list" aria-label={i18n.t("scraper.results_aria")}>
              {#each results as result, i}
                <button class="candidate-row" class:active={selectedIndex === i} onclick={() => selectedIndex = i}>
                  <span class="candidate-copy">
                    <strong>{result.title}</strong>
                    <small>{result.source} · {result.release_year ?? i18n.t("scraper.unknown_year")}</small>
                  </span>
                  <span class="match">{matchScore(result, i)}%</span>
                </button>
              {/each}
            </div>
          {/if}

          <AsyncState
            state={scrapeState}
            compact
            title={scrapeState === "error" ? i18n.t("scraper.error_title") : scrapeState === "loading" ? i18n.t("scraper.running") : i18n.t("scraper.idle_title")}
            description={scrapeState === "error" ? lastProgress : i18n.t("scraper.idle_desc")}
            primaryAction={scrapeState === "error" ? { label: i18n.t("button.retry"), onSelect: runScrape } : undefined}
            loadingRows={2}
          >
            <ol class="progress">
              {#each progress as item, i}
                <li><span>{i + 1}</span>{item}</li>
              {/each}
            </ol>
          </AsyncState>
        </section>

        <section class="panel preview-panel" use:spotlight={{ radius: 420 }}>
          <div class="panel-head">
            <div>
              <p class="eyebrow">条目预览</p>
              <h2>{i18n.t("scraper.preview_title")}</h2>
            </div>
            <span class="tabular-num">{results.length}</span>
          </div>
          {#if selectedResult}
            <article class="preview-card">
              {#if selectedResult.cover}
                <img src={selectedResult.cover} alt={selectedResult.title} />
              {/if}
              <div class="preview-body">
                <div class="preview-title-row">
                  <strong>{selectedResult.title}</strong>
                  <span class="match">{matchScore(selectedResult, selectedIndex)}%</span>
                </div>
                <span class="preview-meta"><code>{selectedResult.source}</code> · <em>{selectedResult.release_year ?? i18n.t("scraper.unknown_year")}</em></span>
                <p>{selectedResult.description ?? i18n.t("scraper.no_description")}</p>
              </div>
            </article>
          {:else}
            <EmptyState title={i18n.t("scraper.empty_title")} description={i18n.t("scraper.empty_desc")} />
          {/if}
        </section>
      </div>
    </div>
  </div>
</PageShell>

<style>
  :global(.scraper-v2-shell) { height: 100%; }
  :global(.scraper-v2-shell .v2-page-shell__inner) { height: 100%; padding: 0; }

  .scraper-page {
    position: relative;
    isolation: isolate;
    height: 100%;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    background: var(--bg-void);
    color: var(--text-primary);
  }

  /* Halftone grain background layer (utility class lives in tokens-v2.css). */
  .sp-grain { position: absolute; inset: 0; z-index: 0; opacity: 0.015; }

  :global(.sp-header) {
    position: relative;
    z-index: 1;
    flex-shrink: 0;
    padding: 24px 28px 16px;
    border-bottom: 1px solid rgba(240, 237, 230, 0.09);
  }
  .head-stats { display: flex; gap: 8px; flex-wrap: wrap; justify-content: flex-end; }
  .head-stats span {
    display: inline-flex; align-items: baseline; gap: 5px;
    padding: 6px 10px; border: 1px solid var(--border); border-radius: 2px;
    background: var(--bg-surface); color: var(--text-secondary); font-size: 0.76rem;
    font-variant-numeric: tabular-nums;
  }

  .sp-content {
    position: relative;
    z-index: 1;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    padding: 20px 28px 36px;
    display: flex;
    flex-direction: column;
    gap: 20px;
    scroll-behavior: smooth;
  }

  .eyebrow {
    margin: 0 0 4px;
    font-size: 0.72rem;
    letter-spacing: 0.08em;
    color: var(--text-muted);
  }
  h2 {
    font-family: var(--font-display, "Shippori Mincho", "Noto Serif SC", Georgia, serif);
    font-size: 17px;
    font-weight: 600;
    margin: 0;
    letter-spacing: -0.01em;
  }
  .tabular-num { font-variant-numeric: tabular-nums; }

  .toolbar { min-width: 0; max-width: 100%; box-sizing: border-box; display: grid; grid-template-columns: minmax(0, 1fr) 180px; gap: 12px; }
  .toolbar input,
  .toolbar select {
    background: var(--bg-surface); color: var(--text-primary);
    border: 1px solid var(--border); border-radius: 2px;
    padding: 10px 14px; outline: none;
  }
  .toolbar input:focus-visible,
  .toolbar select:focus-visible { border-color: var(--border-hover); }

  .content-grid { min-width: 0; max-width: 100%; display: grid; grid-template-columns: minmax(0, 1.4fr) minmax(320px, 1fr); gap: 18px; min-height: 0; align-items: start; }
  .panel { min-width: 0; max-width: 100%; box-sizing: border-box; border-radius: 3px; padding: 20px; background: var(--bg-surface); border: 1px solid rgba(240, 237, 230, 0.09); box-shadow: none; }
  .panel-head { display: flex; justify-content: space-between; gap: 12px; align-items: flex-start; margin-bottom: 14px; padding-bottom: 10px; border-bottom: 1px solid rgba(240, 237, 230, 0.09); }
  .panel-head > span { color: var(--text-secondary); font-size: 0.82rem; font-variant-numeric: tabular-nums; }

  .source-list { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; }
  .source {
    display: grid;
    grid-template-columns: 18px minmax(0, 1fr) auto;
    gap: 10px;
    align-items: center;
    padding: 10px 13px;
    border-radius: 3px;
    background: var(--bg-deep);
    border: 1px solid rgba(240, 237, 230, 0.1);
    cursor: pointer;
    transition: border-color 150ms ease, background 150ms ease;
  }
  .source:hover { border-color: rgba(240, 237, 230, 0.24); }
  .source input[type="checkbox"] {
    appearance: none;
    -webkit-appearance: none;
    width: 16px;
    height: 16px;
    margin: 0;
    border: 1px solid rgba(240, 237, 230, 0.26);
    border-radius: 2px;
    background: color-mix(in srgb, var(--bg-void, #080809) 85%, transparent);
    display: grid;
    place-items: center;
    cursor: pointer;
    transition: border-color 140ms ease, background 140ms ease;
  }
  .source input[type="checkbox"]::after {
    content: "";
    width: 8px;
    height: 4px;
    border-left: 1.8px solid #0b0b0c;
    border-bottom: 1.8px solid #0b0b0c;
    transform: rotate(-45deg) translate(1px, -1px);
    opacity: 0;
    transition: opacity 120ms ease;
  }
  .source input[type="checkbox"]:checked {
    border-color: var(--accent, #c9b896);
    background: var(--accent, #c9b896);
  }
  .source input[type="checkbox"]:checked::after { opacity: 1; }
  .source span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 0.86rem; font-weight: 500; }
  .source em { font-style: normal; font-size: 0.72rem; color: var(--text-dim); padding: 2px 6px; border-radius: 2px; border: 1px solid transparent; }
  .source.enabled { border-color: color-mix(in srgb, var(--accent, #c9b896) 42%, rgba(240, 237, 230, 0.12)); background: color-mix(in srgb, var(--accent, #c9b896) 9%, var(--bg-deep)); }
  .source.enabled em { color: var(--accent, #c9b896); border-color: color-mix(in srgb, var(--accent, #c9b896) 30%, transparent); background: color-mix(in srgb, var(--accent, #c9b896) 10%, transparent); }

  .source-status { display: flex; flex-wrap: wrap; gap: 6px; padding: 12px 0 4px; }
  .src-st {
    font-size: 11px; font-weight: 500; padding: 2px 8px; border-radius: 2px;
    border: 1px solid rgba(240, 237, 230, 0.09);
    font-variant-numeric: tabular-nums;
  }
  .src-st.ok { background: var(--bg-deep); color: var(--text-secondary); border-color: rgba(129, 199, 132, 0.35); }
  .src-st.fail { background: var(--bg-deep); color: #d48a8a; border-color: rgba(212, 138, 138, 0.35); }

  .candidate-list { display: grid; border-top: 1px solid rgba(240, 237, 230, 0.09); margin-top: 8px; }
  .candidate-row {
    min-width: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 12px;
    align-items: center;
    padding: 12px 4px;
    border: 0;
    border-bottom: 1px solid rgba(240, 237, 230, 0.09);
    background: transparent;
    color: var(--text-secondary);
    text-align: left;
    cursor: pointer;
  }
  .candidate-row:last-child { border-bottom: 0; }
  .candidate-row.active,
  .candidate-row:hover { color: var(--text-primary); background: var(--bg-hover); }
  .candidate-copy { min-width: 0; display: grid; gap: 3px; color: inherit; }
  .candidate-copy strong,
  .candidate-copy small { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .candidate-copy small { color: var(--text-muted); font-size: 0.75rem; font-variant-numeric: tabular-nums; }
  .match { color: var(--accent); font-size: 0.82rem; font-variant-numeric: tabular-nums; }

  .progress { list-style: none; padding: 0; margin: 12px 0 0; color: var(--text-secondary); line-height: 1.65; display: flex; flex-direction: column; }
  .progress li {
    display: grid; grid-template-columns: 28px minmax(0, 1fr); gap: 8px; align-items: start;
    padding: 9px 4px; border-top: 1px solid rgba(240, 237, 230, 0.09);
    font-size: 0.84rem;
  }
  .progress li span { color: var(--text-muted); font-variant-numeric: tabular-nums; }

  .preview-panel { position: relative; overflow: hidden; }
  .preview-card { display: grid; grid-template-columns: 96px 1fr; gap: 16px; padding: 4px 0 0; background: transparent; }
  .preview-card img { width: 96px; height: 128px; border-radius: 2px; object-fit: cover; border: 1px solid rgba(240, 237, 230, 0.09); }
  .preview-title-row { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 10px; align-items: start; }
  .preview-meta { display: block; color: var(--text-muted); font-size: 12px; margin: 5px 0; font-variant-numeric: tabular-nums; }
  code, em { font-style: normal; }
  .preview-card p {
    margin: 0; color: var(--text-secondary); line-height: 1.6; font-size: 13px;
    display: -webkit-box; -webkit-line-clamp: 3; line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden;
  }

  @media (max-width: 900px) {
    .content-grid, .toolbar { grid-template-columns: minmax(0, 1fr); }
  }
  @media (max-width: 560px) {
    :global(.sp-header) { padding: 18px 16px 14px; }
    .sp-content { padding: 16px 16px 32px; }
    .source-list { grid-template-columns: minmax(0, 1fr); }
    .panel-head { flex-direction: column; }
    .head-stats { justify-content: flex-start; }
    .preview-card { grid-template-columns: minmax(0, 1fr); }
    .preview-card img { width: 100%; height: auto; max-height: 220px; aspect-ratio: 3 / 4; }
  }

  /* ── Reduced motion ── */
  @media (prefers-reduced-motion: reduce) {
    .sp-content { scroll-behavior: auto; }
  }
  :global([data-motion="reduce"]) .sp-content { scroll-behavior: auto; }
</style>
