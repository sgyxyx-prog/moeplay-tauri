<script lang="ts">
  import { onMount } from "svelte";
  import { gsap } from "gsap";
  import type { ChartData, ChartOptions } from "chart.js";
  import { gameStore } from "../stores/games.svelte";
  import { coverOf, gameCompletionStatus, gameTotalSeconds, tagsOf } from "../utils/game";
  import {
    getDashboardData,
    toCollectionCountItems,
    toCountItems,
    toStatusCountItems,
    type CollectionCountItem,
    type DashboardData,
  } from "../api/dashboard";
  import { uiStore } from "../stores/ui.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { Card, Chart, EmptyState, StatBlock, Tag } from "./ui";
  import {
    buildCompletionDoughnutData,
    buildMonthlyTrendData,
    buildStatusDistributionData,
    commonChartOptions,
    doughnutOptions,
    statusBarOptions,
  } from "../utils/chart";
  import { PageShell, PageHeader, StateBoundary, type ViewState } from "./ui-v2";

  let data = $state<DashboardData | null>(null);
  let loading = $state(true);
  let error = $state<string | null>(null);

  let heroNumEl = $state<HTMLSpanElement>();
  let doneNumEl = $state<HTMLSpanElement>();
  let chartInk = $state("#f0ede6");
  let chartMuted = $state("#9d968c");
  let chartRule = $state("rgba(240, 237, 230, 0.14)");
  let chartSurface = $state("#161516");
  let chartAccent = $state("#c9b99b");

  function syncChartPalette() {
    if (typeof window === "undefined") return;
    const style = getComputedStyle(document.documentElement);
    const read = (key: string, fallback: string) => style.getPropertyValue(key).trim() || fallback;
    chartInk = read("--text-primary", "#f0ede6");
    chartMuted = read("--text-muted", "#9d968c");
    chartRule = read("--border", "rgba(240, 237, 230, 0.14)");
    chartSurface = read("--bg-surface", "#161516");
    chartAccent = document.documentElement.dataset.themePack === "phantom-pop"
      ? "#c9382e"
      : document.documentElement.dataset.themePack === "shift-editorial"
        ? "#6b6257"
        : "#c9b99b";
  }

  function calmDoughnutData(rate: number): ChartData<"doughnut"> {
    const base = buildCompletionDoughnutData(rate);
    return {
      ...base,
      datasets: base.datasets.map((ds) => ({
        ...ds,
        backgroundColor: [chartAccent, chartRule],
        hoverOffset: 2,
      })),
    };
  }

  function calmStatusData(items: ReturnType<typeof toStatusCountItems>): ChartData<"bar"> {
    const base = buildStatusDistributionData(items, statusLabels);
    return {
      ...base,
      datasets: base.datasets.map((ds) => ({
        ...ds,
        backgroundColor: chartAccent,
        borderColor: chartAccent,
        borderWidth: 0,
        borderRadius: 0,
        barThickness: 8,
      })),
    };
  }

  function calmTrendData(items: DashboardData["monthly_heatmap"]): ChartData<"line"> {
    const base = buildMonthlyTrendData(items);
    return {
      ...base,
      datasets: base.datasets.map((ds) => ({
        ...ds,
        borderColor: chartInk,
        backgroundColor: "transparent",
        borderWidth: 1.5,
        pointBackgroundColor: chartAccent,
        pointBorderColor: chartSurface,
        pointBorderWidth: 1.5,
        pointRadius: 2.5,
        pointHoverRadius: 4,
        fill: false,
        tension: 0.2,
      })),
    };
  }

  const calmCommonOptions = $derived<ChartOptions>({
    ...commonChartOptions,
    plugins: {
      legend: { display: false },
      tooltip: {
        backgroundColor: chartSurface,
        titleColor: chartInk,
        bodyColor: chartInk,
        borderColor: chartRule,
        borderWidth: 1,
        padding: 8,
        cornerRadius: 2,
        displayColors: false,
      },
    },
    scales: {
      x: { grid: { color: chartRule }, ticks: { color: chartMuted, font: { size: 11 } }, border: { display: false } },
      y: { grid: { color: chartRule }, ticks: { color: chartMuted, font: { size: 11 } }, border: { display: false }, beginAtZero: true },
    },
  });

  const calmStatusOptions = $derived<ChartOptions<"bar">>({
    ...statusBarOptions,
    plugins: {
      legend: { display: false },
      tooltip: {
        backgroundColor: chartSurface,
        titleColor: chartInk,
        bodyColor: chartInk,
        borderColor: chartRule,
        borderWidth: 1,
        padding: 8,
        cornerRadius: 2,
        displayColors: false,
      },
    },
    scales: {
      x: { grid: { color: chartRule }, ticks: { color: chartMuted, font: { size: 11 } }, border: { display: false }, beginAtZero: true },
      y: { grid: { display: false }, ticks: { color: chartInk, font: { size: 12 } }, border: { display: false } },
    },
  });

  const calmDoughnutOptions = $derived<ChartOptions<"doughnut">>({
    ...doughnutOptions,
    cutout: "84%",
    plugins: {
      legend: { display: false },
      tooltip: {
        backgroundColor: chartSurface,
        bodyColor: chartInk,
        borderColor: chartRule,
        borderWidth: 1,
        padding: 8,
        cornerRadius: 2,
        displayColors: false,
        callbacks: {
          label: (ctx) => `${ctx.label}: ${ctx.raw}%`,
        },
      },
    },
  });
  const statusLabels = $derived<Record<string, string>>({
    not_started: i18n.t("stats.status_not_started"),
    playing: i18n.t("stats.status_playing"),
    completed: i18n.t("stats.status_completed"),
    dropped: i18n.t("stats.status_dropped"),
    on_hold: i18n.t("stats.status_on_hold"),
    plan_to_play: i18n.t("stats.status_plan_to_play"),
    replaying: i18n.t("stats.status_replaying"),
  });

  // 三态统一：加载 / 错误 / 空 / 就绪收敛到 StateBoundary。
  const viewState = $derived<ViewState>(
    loading ? "loading" : error ? "error" : data ? "ready" : "empty",
  );

  function buildLocalDashboardFallback(): DashboardData | null {
    const games = gameStore.allGames;
    if (!games.length) return null;
    const total = games.length;
    const installed = gameStore.installedGames.length;
    const statusMap = new Map<string, number>();
    const tagMap = new Map<string, number>();
    let completed = 0;
    let totalSec = 0;
    let withMeta = 0;
    for (const g of games) {
      const st = gameCompletionStatus(g) || "not_started";
      statusMap.set(st, (statusMap.get(st) ?? 0) + 1);
      if (st === "completed") completed += 1;
      totalSec += gameTotalSeconds(g);
      if (coverOf(g) || tagsOf(g).length > 0) withMeta += 1;
      for (const tag of tagsOf(g)) {
        const clean = tag.trim();
        if (clean) tagMap.set(clean, (tagMap.get(clean) ?? 0) + 1);
      }
    }
    const topTags = [...tagMap.entries()].sort((a, b) => b[1] - a[1]).slice(0, 10);
    return {
      total_games: total,
      installed_games: installed,
      completed_games: completed,
      playtime_hours: Math.round((totalSec / 3600) * 10) / 10,
      completion_rate: total > 0 ? Math.round((completed / total) * 1000) / 10 : 0,
      scrape_coverage: total > 0 ? Math.round((withMeta / total) * 1000) / 10 : 0,
      disk_usage_gb: 0,
      recent_games: games.slice(0, 6).map((g) => g.name),
      top_tags: topTags,
      completion_distribution: [...statusMap.entries()],
      monthly_heatmap: [],
      collections: [],
    };
  }

  async function loadDashboard() {
    loading = true;
    error = null;
    try {
      data = await getDashboardData();
    } catch (e) {
      const fallback = buildLocalDashboardFallback();
      if (fallback) {
        data = fallback;
        error = null;
      } else {
        error = String(e);
      }
    } finally {
      loading = false;
    }
  }

  function handleCollectionClick(c: CollectionCountItem) {
    const name = c.name.toLowerCase();
    if (name.includes("未玩") || name.includes("计划")) gameStore.filterTag = "未玩";
    else if (name.includes("通关") || name.includes("完成")) gameStore.filterTag = "已通关";
    else if (name.includes("收藏")) gameStore.filterTag = "收藏";
    else gameStore.filterTag = c.name;
    uiStore.currentView = "home";
  }

  onMount(() => {
    syncChartPalette();
    void loadDashboard();
    const observer = new MutationObserver(syncChartPalette);
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme-pack", "data-theme"] });
    return () => observer.disconnect();
  });

  $effect(() => {
    if (!data || loading) return;
    const d = data;
    const reduce =
      window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches ||
      document.documentElement.dataset.motion === "reduce";
    if (reduce) return;

    const ctx = gsap.context(() => {
      const total = { v: 0 };
      gsap.to(total, {
        v: d.total_games,
        duration: 1.2,
        ease: "power2.out",
        onUpdate: () => {
          if (heroNumEl) heroNumEl.textContent = Math.round(total.v).toString();
        },
      });

      const completed = { v: 0 };
      gsap.to(completed, {
        v: d.completed_games,
        duration: 1.0,
        ease: "power2.out",
        delay: 0.15,
        onUpdate: () => {
          if (doneNumEl) doneNumEl.textContent = Math.round(completed.v).toString();
        },
      });
    });
    return () => ctx.revert();
  });
</script>

<PageShell as="div" width="full" scrollable={false} class="stats-v2-shell" labelledBy="stats-page-title" ariaLabel={i18n.t("stats.title")}>
  <div class="st">
    <div class="v2-grain st-grain" aria-hidden="true"></div>

    <PageHeader
      id="stats-page-title"
      class="st-header"
      eyebrow="統計 / STATS"
      title={i18n.t("stats.title")}
      description={i18n.t("stats.subtitle")}
    />

    <main class="st-content">
      <StateBoundary
        state={viewState}
        onRetry={loadDashboard}
        retryLabel={i18n.t("button.retry")}
        title={viewState === "error" ? i18n.t("stats.error_title") : i18n.t("stats.empty_title")}
        description={viewState === "error" ? (error ?? undefined) : i18n.t("stats.empty_desc")}
        loadingRows={5}
      >
        {#if data}
          <div class="bento">
            <Card class="metric-card hero">
              <span class="label">{i18n.t("stats.total_games")}</span>
              <span class="value hero-value" bind:this={heroNumEl}>{data.total_games}</span>
              <span class="hint">{i18n.t("stats.completion_rate")} <span class="mono">{data.completion_rate}%</span></span>
            </Card>

            <StatBlock label={i18n.t("stats.completed_games")} value={data.completed_games} class="stat-cell" />

            <StatBlock label={i18n.t("stats.total_hours")} value={data.playtime_hours.toFixed(0)} unit="h" class="stat-cell" />

            <StatBlock
              label={i18n.t("stats.disk_usage")}
              value={data.disk_usage_gb.toFixed(1)}
              unit="GB"
              hint={i18n.t("stats.disk_hint")}
              class="stat-cell"
            />

            <Card class="metric-card donut-card">
              <span class="label">{i18n.t("stats.completion_rate")}</span>
              <div class="donut">
                <Chart type="doughnut" data={calmDoughnutData(data.completion_rate)} options={calmDoughnutOptions} />
                <span class="donut-num mono">{data.completion_rate}%</span>
              </div>
            </Card>

            <Card class="metric-card wide">
              <span class="label">{i18n.t("stats.status_dist")}</span>
              <div class="status-chart">
                <Chart
                  type="bar"
                  data={calmStatusData(toStatusCountItems(data.completion_distribution))}
                  options={calmStatusOptions}
                />
              </div>
            </Card>

            <Card class="metric-card">
              <span class="label">{i18n.t("stats.top_tags")}</span>
              <div class="tag-cloud">
                {#each toCountItems(data.top_tags).slice(0, 10) as tag}
                  <Tag class="tag-chip">
                    {tag.name}<small class="mono">{tag.count}</small>
                  </Tag>
                {/each}
              </div>
            </Card>

            <Card class="metric-card">
              <span class="label">{i18n.t("stats.data_coverage")}</span>
              <div class="flat-list">
                <div class="list-row">
                  <span>{i18n.t("stats.installed")}</span>
                  <span class="mono muted">{data.installed_games} / {data.total_games}</span>
                </div>
                <div class="list-row">
                  <span>{i18n.t("stats.scraped")}</span>
                  <span class="mono muted">{data.scrape_coverage.toFixed(1)}%</span>
                </div>
              </div>
            </Card>

            <Card class="metric-card wide">
              <span class="label">{i18n.t("stats.monthly_heatmap")}</span>
              {#if (data.monthly_heatmap ?? []).length > 0}
                <div class="trend-chart">
                  <Chart
                    type="line"
                    data={calmTrendData(data.monthly_heatmap)}
                    options={calmCommonOptions}
                  />
                </div>
              {:else}
                <EmptyState title={i18n.t("stats.no_data")} />
              {/if}
            </Card>

            <Card class="metric-card wide">
              <span class="label">{i18n.t("stats.recent_games")}</span>
              {#if data.recent_games.length > 0}
                <div class="sessions">
                  {#each data.recent_games.slice(0, 5) as game, index}
                    <div class="session-row">
                      <span class="game-name">{game}</span>
                      <span class="muted">最近</span>
                      <span class="mono">{index + 1}</span>
                    </div>
                  {/each}
                </div>
              {:else}
                <EmptyState title={i18n.t("stats.no_records")} />
              {/if}
            </Card>

            <Card class="metric-card wide">
              <span class="label">{i18n.t("stats.smart_collections")}</span>
              <div class="collection-grid">
                {#each toCollectionCountItems(data.collections).slice(0, 8) as collection}
                  <Card
                    class="collection-action"
                    padding="none"
                    hoverable
                    onclick={() => handleCollectionClick(collection)}
                    ariaLabel={collection.name}
                  >
                    <span class="collection-count mono">{collection.count}</span>
                    <span class="collection-name">{collection.name}</span>
                  </Card>
                {/each}
              </div>
            </Card>
          </div>
        {/if}
      </StateBoundary>
    </main>
  </div>
</PageShell>

<style>
  :global(.stats-v2-shell) { height: 100%; }
  :global(.stats-v2-shell .v2-page-shell__inner) { height: 100%; padding: 0; }

  .st {
    position: relative;
    height: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    color: var(--text-primary);
  }

  /* Halftone grain background layer (utility class lives in tokens-v2.css). */
  .st-grain { position: absolute; inset: 0; z-index: 0; opacity: 0.16; pointer-events: none; }

  :global(.st-header) {
    position: relative;
    z-index: 1;
    width: 100%;
    max-width: 1180px;
    margin: 0 auto;
    padding: 36px 32px 24px;
    flex-shrink: 0;
  }

  :global(.st-header .v2-page-header__eyebrow) {
    color: var(--text-muted);
    font-weight: 400;
    letter-spacing: 0.1em;
    font-size: 11px;
  }

  :global(.st-header .v2-page-header__title) {
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-weight: 500;
    letter-spacing: -0.02em;
  }

  .st-content {
    position: relative;
    z-index: 1;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    width: 100%;
    max-width: 1180px;
    margin: 0 auto;
    padding: 0 32px 56px;
    display: flex;
    flex-direction: column;
    gap: 24px;
    scroll-behavior: smooth;
  }

  .bento {
    min-width: 0;
    width: 100%;
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 1fr) minmax(0, 1fr);
    grid-auto-flow: dense;
    gap: 28px 36px;
  }

  :global(.ui-card.metric-card),
  :global(.ui-stat.stat-cell) {
    min-width: 0;
    border: 0;
    border-top: 1px solid var(--border);
    border-radius: 0;
    background: transparent;
    box-shadow: none;
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
    padding: 20px 0 8px;
  }

  :global(.ui-card.metric-card) {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: 124px;
  }

  :global(.ui-stat.stat-cell) {
    min-height: 124px;
  }

  :global(.ui-stat.stat-cell .ui-stat__label) {
    color: var(--text-muted);
    font-size: 12px;
    font-weight: 400;
  }

  :global(.ui-stat.stat-cell .ui-stat__value) {
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-variant-numeric: tabular-nums;
    font-weight: 500;
    font-size: clamp(28px, 3vw, 40px);
  }

  :global(.ui-stat.stat-cell .ui-stat__value small) {
    font-family: var(--v2-font-body, var(--font-ui));
    font-weight: 400;
  }

  :global(.ui-card.metric-card.wide) {
    grid-column: span 2;
  }

  :global(.ui-card.metric-card.hero) {
    grid-column: 1;
    grid-row: span 2;
    justify-content: center;
  }

  .label {
    color: var(--text-muted);
    font-size: 12px;
    font-weight: 400;
    line-height: 1.3;
    letter-spacing: 0.02em;
  }

  .value {
    min-width: 0;
    display: flex;
    align-items: baseline;
    gap: 6px;
    color: var(--text-primary);
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-variant-numeric: tabular-nums;
    font-size: 36px;
    font-weight: 500;
    line-height: 1;
    overflow-wrap: anywhere;
  }

  .value.hero-value {
    font-size: clamp(52px, 7.5vw, 80px);
    letter-spacing: -0.025em;
  }

  .hint,
  .muted {
    color: var(--text-muted);
  }

  .hint {
    font-size: 13px;
    line-height: 1.4;
  }

  .mono {
    font-variant-numeric: tabular-nums;
  }

  :global(.ui-card.donut-card) {
    align-items: flex-start;
  }

  .donut {
    position: relative;
    width: 112px;
    height: 112px;
    display: grid;
    place-items: center;
  }

  .donut-num {
    position: absolute;
    color: var(--text-primary);
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: 20px;
    font-weight: 500;
  }

  .status-chart,
  .trend-chart {
    min-width: 0;
    flex: 1;
    min-height: 0;
    position: relative;
  }

  .status-chart {
    height: 164px;
  }

  .trend-chart {
    height: 184px;
  }

  .flat-list,
  .sessions {
    min-width: 0;
    display: grid;
    gap: 0;
  }

  .tag-cloud {
    min-width: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 10px 18px;
  }

  :global(.tag-chip) {
    border: 0;
    border-bottom: 1px solid var(--border);
    border-radius: 0;
    background: transparent;
    padding: 2px 0;
    min-height: auto;
    color: var(--text-secondary);
    font-weight: 400;
    white-space: normal;
    overflow: visible;
    text-overflow: clip;
    overflow-wrap: anywhere;
  }

  :global(.tag-chip small) {
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }

  .list-row,
  .session-row {
    min-width: 0;
    display: grid;
    gap: 12px;
    align-items: center;
    padding: 10px 0;
    border-bottom: 1px solid var(--border);
    color: var(--text-secondary);
    font-size: 13px;
  }

  .list-row {
    grid-template-columns: minmax(0, 1fr) auto;
  }

  .session-row {
    grid-template-columns: minmax(0, 1fr) 84px 42px;
  }

  .list-row span:first-child,
  .game-name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-primary);
  }

  .collection-grid {
    min-width: 0;
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 16px 24px;
  }

  :global(.ui-card.collection-action) {
    min-width: 0;
    min-height: 62px;
    padding: 12px 0;
    border: 0;
    border-top: 1px solid var(--border);
    border-radius: 0;
    background: transparent;
    box-shadow: none;
    display: grid;
    justify-items: start;
    align-content: center;
    gap: 4px;
    color: var(--text-secondary);
    font: inherit;
    transition: border-color 140ms ease, color 140ms ease;
  }

  :global(.ui-card.collection-action:hover) {
    color: var(--text-primary);
    border-top-color: var(--text-primary);
    background: transparent;
    transform: none;
  }

  .collection-count {
    color: var(--text-primary);
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: 22px;
    font-weight: 500;
  }

  .collection-name {
    min-width: 0;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12.5px;
  }

  /* ── Responsive ── */
  @media (max-width: 900px) {
    .bento {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }

    :global(.ui-card.metric-card.wide),
    :global(.ui-card.metric-card.hero) {
      grid-column: span 2;
    }

    .collection-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }

  @media (max-width: 560px) {
    .st-content { padding: 0 16px 36px; }
    :global(.st-header) { padding: 20px 16px 12px; }

    .bento,
    .collection-grid {
      grid-template-columns: 1fr;
    }

    :global(.ui-card.metric-card),
    :global(.ui-card.metric-card.wide),
    :global(.ui-card.metric-card.hero),
    :global(.ui-stat.stat-cell) {
      grid-column: 1;
    }
  }

  /* ── Reduced motion ── */
  @media (prefers-reduced-motion: reduce) {
    .st-content { scroll-behavior: auto; }
  }
  :global([data-motion="reduce"]) .st-content { scroll-behavior: auto; }
</style>
