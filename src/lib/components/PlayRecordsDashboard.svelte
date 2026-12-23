<script lang="ts">
  import { onMount } from "svelte";
  import { animeStore, type AnimeHistory } from "../stores/anime.svelte";
  import { comicStore, type ReadRecord } from "../stores/comic.svelte";
  import { novelStore } from "../features/novel/store.svelte";
  import type { NovelHistoryEntry } from "../features/novel/types";
  import { gameStore } from "../stores/games.svelte";
  import { platformStore } from "../platform";
  import { uiStore } from "../stores/ui.svelte";
  import { formatPlayTime, getPlaytimeSummary, type Game, type PlaySessionEntry, type PlaytimeSummary } from "../api";
  import { createActivityStore, tauriActivityApi, type ActivityEventPatch, type ActivityEventView, type ActivityFilters, type ContinueCandidate } from "../features/activity";
  import { backfillLegacyGameActivityOnce, shouldFallbackActivityV2 } from "./activity/backfill";
  import { debugLog } from "../utils/debug";
  import { splitActivityDurations } from "./activity/metrics";
  import { openUnifiedMediaHistory } from "../features/media-history/open";
  import ActivityEditorDialog from "./activity/ActivityEditorDialog.svelte";
  import ActivityV2Section from "./activity/ActivityV2Section.svelte";
  import LegacyInsightsSection from "./activity/LegacyInsightsSection.svelte";
  import LegacyOverviewSection from "./activity/LegacyOverviewSection.svelte";
  import RecordsArchiveView from "./activity/RecordsArchiveView.svelte";
  import type { DashboardMediaActivity, DashboardStat } from "./activity/dashboard-model";
  import {
    activityChartPoints,
    buildLocalSummary,
    buildMediaActivities,
    countMediaKinds,
    countRecentActivities,
    dailyChartPoints,
    fillActivityBars,
    fillDailyBars,
    formatCompactSeconds,
    monthlyChartPoints,
    summarizeChart,
    toDashboardSessions,
    toDashboardTopGames,
    uniqueArchiveActivities,
  } from "./activity/dashboard-data";
  import { PageHeader, PageShell } from "./ui-v2";

  type RecordsMode = "archive" | "index";

  const activityStore = createActivityStore(tauriActivityApi);
  let summary = $state<PlaytimeSummary | null>(null);
  let loading = $state(true);
  let summaryWarning = $state<string | null>(null);
  let activityV2State = $state(activityStore.getSnapshot());
  let activityV2Loaded = $state(false);
  let activityV2Unavailable = $state(false);
  let activityV2LoadError = $state<string | null>(null);
  let activityExportPath = $state("activity-export.json");
  let activityExportFormat = $state<"json" | "csv">("json");
  let activityExportStatus = $state<string | null>(null);
  let editActivity = $state<ActivityEventView | null>(null);
  let editing = $state(false);
  let deletingActivityId = $state<string | null>(null);
  let recordsMode = $state<RecordsMode>("archive");

  const localSummary = $derived(buildLocalSummary(gameStore.allGames));
  const activeSummary = $derived(summary ?? localSummary);
  const mediaActivities = $derived(buildMediaActivities(activeSummary.recent_sessions, animeStore.history, comicStore.readHistory, novelStore.history, gameStore.allGames));
  const archiveActivities = $derived(uniqueArchiveActivities(mediaActivities));
  const continueItems = $derived(mediaActivities.slice(0, 5));
  const hasRecords = $derived(activeSummary.session_count > 0 || activeSummary.total_seconds > 0 || animeStore.history.length > 0 || comicStore.readHistory.length > 0 || novelStore.history.length > 0);
  const canLaunchGames = $derived(platformStore.capabilities.gameLaunch);
  const canImportGames = $derived(platformStore.capabilities.localGameScan || platformStore.capabilities.steamIntegration);
  const dailyBars = $derived(fillDailyBars(activeSummary.daily, 14));
  const monthlyBars = $derived(activeSummary.monthly.slice(-8));
  const activityBars = $derived(fillActivityBars(mediaActivities, 14));
  const dailyPoints = $derived(dailyChartPoints(dailyBars));
  const monthlyPoints = $derived(monthlyChartPoints(monthlyBars));
  const combinedActivityPoints = $derived(activityChartPoints(activityBars));
  const dailySummary = $derived(summarizeChart(dailyPoints, "游玩时长"));
  const monthlySummary = $derived(summarizeChart(monthlyPoints, "游玩时长"));
  const activitySummaryText = $derived(summarizeChart(combinedActivityPoints, "活动"));
  const mediaCounts = $derived(countMediaKinds(mediaActivities));
  const recentActivityCount = $derived(countRecentActivities(mediaActivities, 14));
  const topGames = $derived(toDashboardTopGames(activeSummary, gameStore.allGames));
  const recentSessions = $derived(toDashboardSessions(activeSummary, gameStore.allGames));
  const lastPlayedGame = $derived(findGame(activeSummary.top_games[0]?.game_id));
  const latestActivity = $derived(mediaActivities[0] ?? null);
  const activityV2Summary = $derived(activityV2State.summary);
  const activityV2Metrics = $derived(splitActivityDurations(activityV2Summary));
  const activityV2MutationError = $derived(activityV2State.error && !activityV2State.error.cancelled ? activityV2State.error.message : null);
  const focusBreakdown = $derived.by(() => {
    let trackedSessions = 0;
    let activeSeconds = 0;
    let idlePausedSeconds = 0;
    for (const entry of activeSummary.recent_sessions) {
      if (typeof entry.session.active_focus_seconds === "number") {
        trackedSessions += 1;
        activeSeconds += entry.session.active_focus_seconds;
        idlePausedSeconds += entry.session.idle_paused_seconds ?? 0;
      }
    }
    return trackedSessions > 0 ? { trackedSessions, activeSeconds, idlePausedSeconds } : null;
  });
  const dashboardStats = $derived<DashboardStat[]>([
    {
      id: "playtime",
      label: "总游玩时长",
      value: formatPlayTime(activeSummary.total_seconds),
      detail: focusBreakdown
        ? `${activeSummary.play_days} 个活跃日 · 专注 ${formatCompactSeconds(focusBreakdown.activeSeconds)}`
        : `${activeSummary.play_days} 个活跃日`,
      tone: "accent",
    },
    { id: "anime", label: "番剧历史", value: animeStore.history.length, detail: animeStore.history[0]?.lastEpisodeName ?? "开始观看后自动记录" },
    { id: "comic", label: "漫画历史", value: comicStore.readHistory.length, detail: comicStore.readHistory[0]?.last_title ?? "开始阅读后自动记录" },
    { id: "novel", label: "小说历史", value: novelStore.history.length, detail: novelStore.history[0]?.book.title ?? "开始阅读后自动记录" },
    { id: "recent", label: "近 14 天活动", value: recentActivityCount, detail: "游戏 / 番剧 / 漫画 / 小说合计", tone: "success" },
  ]);

  onMount(() => {
    const unsubscribe = activityStore.subscribe((next) => { activityV2State = next; });
    void loadSummary();
    void loadActivityV2();
    return () => { unsubscribe(); activityStore.cancelTimeline(); activityStore.cancelContinue(); };
  });

  async function loadSummary() {
    loading = true; summaryWarning = null;
    try { summary = await getPlaytimeSummary(30, 12, 10); }
    catch (error) { summary = null; summaryWarning = "当前环境未连接原生统计服务，已使用本地游戏库数据预览。"; debugLog("[records] playtime summary fallback:", error); }
    finally { loading = false; }
  }

  async function loadActivityV2() {
    activityV2Loaded = false; activityV2Unavailable = false; activityV2LoadError = null;
    try {
      await backfillLegacyGameActivityOnce();
      await activityStore.load({});
      const timelineError = activityStore.getSnapshot().error;
      if (timelineError && shouldFallbackActivityV2(timelineError.operation)) throw new Error(timelineError.message);
      await activityStore.loadContinue({ limit: 12 });
      const continueError = activityStore.getSnapshot().error;
      if (continueError && shouldFallbackActivityV2(continueError.operation)) throw new Error(continueError.message);
      activityV2Loaded = true;
    } catch (error) {
      activityV2Unavailable = true;
      activityV2LoadError = error instanceof Error ? error.message : "Activity v2 unavailable";
      debugLog("[records] activity v2 fallback:", error);
    }
  }

  async function applyActivityFilters(filters: ActivityFilters) {
    if (!activityV2Loaded || activityV2Unavailable) return;
    await activityStore.load(filters);
    const nextError = activityStore.getSnapshot().error;
    if (nextError && shouldFallbackActivityV2(nextError.operation)) { activityV2Unavailable = true; activityV2LoadError = nextError.message; }
  }

  function findGame(id: string | undefined): Game | null { return id ? gameStore.allGames.find((game) => game.id === id) ?? null : null; }
  function openGame(gameId: string | undefined) { const game = findGame(gameId); if (!game) return; gameStore.selectGame(game.id); uiStore.currentView = "game-detail"; }
  function openGameImport() { uiStore.currentView = canImportGames ? "steam-import" : "home"; }
  async function resumeGame(gameId: string | undefined) {
    if (!gameId) return;
    if (canLaunchGames) {
      await gameStore.launch(gameId);
    } else {
      openGame(gameId);
    }
  }

  async function openActivity(item: DashboardMediaActivity) {
    if (item.kind === "game") { openGame((item.payload as PlaySessionEntry).game_id); return; }
    await openUnifiedMediaHistory({ kind: item.kind, payload: item.payload as AnimeHistory | ReadRecord | NovelHistoryEntry });
  }

  async function openContinueCandidate(candidate: ContinueCandidate) {
    if (candidate.resourceKind === "game") { openGame(candidate.resourceId); return; }
    if (candidate.resourceKind === "anime") { const history = animeStore.history.find((item) => item.key === candidate.resourceId); if (history) await openUnifiedMediaHistory({ kind: "anime", payload: history }); else uiStore.currentView = "anime"; return; }
    const history = comicStore.readHistory.find((item) => item.id === candidate.resourceId);
    if (history) await openUnifiedMediaHistory({ kind: "comic", payload: history }); else uiStore.currentView = "comic";
  }

  function editActivityEvent(event: ActivityEventView) { editActivity = event; activityExportStatus = null; }
  function closeActivityEditor() { if (!editing) editActivity = null; }
  async function saveActivityEdit(patch: ActivityEventPatch) {
    if (!editActivity || editing) return;
    editing = true;
    await activityStore.edit(editActivity.id, patch);
    editing = false;
    if (activityStore.getSnapshot().error?.operation !== "edit") editActivity = null;
  }
  async function deleteActivityEvent(event: ActivityEventView) {
    if (deletingActivityId) return;
    if (typeof window !== "undefined" && !window.confirm("删除这条活动记录？此操作不可撤销。")) return;
    deletingActivityId = event.id; await activityStore.remove(event.id); deletingActivityId = null;
  }
  async function exportActivity(path: string, format: "json" | "csv") {
    activityExportPath = path; activityExportFormat = format; activityExportStatus = null;
    if (!path.trim()) { activityExportStatus = "请输入导出路径。"; return; }
    const exported = await activityStore.export(format, path.trim());
    activityExportStatus = exported ? `已导出：${exported}` : null;
  }
</script>

<PageShell as="div" ariaLabel="游玩记录" width="full" class="records-v2-shell">
  <div class="records-modebar">
    <div><strong>游玩记录</strong></div>
    <div role="group" aria-label="记录页视图">
      <button type="button" class:active={recordsMode === "archive"} aria-pressed={recordsMode === "archive"} onclick={() => (recordsMode = "archive")}>档案</button>
      <button type="button" class:active={recordsMode === "index"} aria-pressed={recordsMode === "index"} onclick={() => (recordsMode = "index")}>索引管理</button>
    </div>
  </div>

  {#if recordsMode === "archive"}
    <RecordsArchiveView
      items={archiveActivities}
      stats={dashboardStats}
      {dailyPoints}
      {monthlyPoints}
      warning={summaryWarning}
      {loading}
      onOpen={(item) => { void openActivity(item); }}
      onImport={openGameImport}
    />
  {:else}
    <section class="records-index" aria-labelledby="records-page-title">
      <PageHeader title="活动索引" description="筛选、编辑、删除和导出完整活动记录；Activity v2 不可用时保留旧版聚合数据。" id="records-page-title">
        {#snippet actions()}
          <div class="records-header-actions">
            {#if latestActivity}<button class="primary" type="button" onclick={() => openActivity(latestActivity)}>继续 {latestActivity.title}</button>
            {:else if lastPlayedGame}<button class="primary" type="button" onclick={() => resumeGame(lastPlayedGame?.id)}>继续 {lastPlayedGame.name}</button>
            {:else}<button class="primary" type="button" onclick={openGameImport}>{canImportGames ? "导入游戏" : "查看资料库"}</button>{/if}
            {#if lastPlayedGame}<button type="button" onclick={() => openGame(lastPlayedGame?.id)}>查看最近游戏</button>{/if}
          </div>
        {/snippet}
      </PageHeader>

      {#if focusBreakdown}
        <div
          class="focus-metrics-badge"
          role="status"
          title={`近期 ${focusBreakdown.trackedSessions} 次会话已启用前台焦点计时：活跃专注 ${formatPlayTime(focusBreakdown.activeSeconds)}，空闲暂停 ${formatPlayTime(focusBreakdown.idlePausedSeconds)}`}
        >
          <span class="focus-metrics-label">专注时长</span>
          <strong>{formatPlayTime(focusBreakdown.activeSeconds)}</strong>
          {#if focusBreakdown.idlePausedSeconds > 0}
            <span class="focus-metrics-sep" aria-hidden="true">·</span>
            <span class="focus-metrics-idle">空闲暂停 {formatPlayTime(focusBreakdown.idlePausedSeconds)}</span>
          {/if}
          <span class="focus-metrics-meta">近期 {focusBreakdown.trackedSessions} 次会话</span>
        </div>
      {/if}

      <ActivityV2Section
        state={activityV2State}
        loaded={activityV2Loaded}
        unavailable={activityV2Unavailable}
        loadError={activityV2LoadError}
        mutationError={activityV2MutationError}
        exportStatus={activityExportStatus}
        exportPath={activityExportPath}
        exportFormat={activityExportFormat}
        exactSeconds={activityV2Metrics.exactSeconds}
        estimatedSeconds={activityV2Metrics.estimatedSeconds}
        progressOnlyEvents={activityV2Metrics.progressOnlyEvents}
        onFiltersChange={(filters) => { void applyActivityFilters(filters); }}
        onClearFilters={() => { void applyActivityFilters({}); }}
        onContinue={(candidate) => { void openContinueCandidate(candidate); }}
        onLoadMore={() => { void activityStore.loadMore(); }}
        onEdit={editActivityEvent}
        onDelete={(event) => { void deleteActivityEvent(event); }}
        onExport={(path, format) => { void exportActivity(path, format); }}
        onRetry={() => { void loadActivityV2(); }}
      />
      <LegacyOverviewSection loading={loading} {hasRecords} stats={dashboardStats} continueItems={continueItems} warning={summaryWarning} onOpenActivity={(item) => { void openActivity(item); }} onImport={openGameImport} onHome={() => (uiStore.currentView = "home")} />
      <LegacyInsightsSection {hasRecords} {dailyPoints} {dailySummary} {monthlyPoints} {monthlySummary} activityPoints={combinedActivityPoints} activitySummary={activitySummaryText} {mediaCounts} {topGames} mediaActivities={mediaActivities} {recentSessions} onOpenGame={openGame} onOpenActivity={(item) => { void openActivity(item); }} />
    </section>
  {/if}
</PageShell>

{#if editActivity}
  <ActivityEditorDialog event={editActivity} saving={editing} error={activityV2State.error?.operation === "edit" ? activityV2State.error.message : null} onCancel={closeActivityEditor} onSave={saveActivityEdit} />
{/if}

<style>
  :global(.records-v2-shell) { height: 100%; overflow: auto; background: var(--bg-deep); color: var(--text-primary); }
  :global(.records-v2-shell .v2-page-shell__inner) { display: block; width: 100%; max-width: none; min-height: 100%; padding: 0; }
  .records-modebar { position: sticky; top: 0; z-index: 18; min-height: 54px; display: flex; align-items: stretch; justify-content: space-between; padding-inline: clamp(24px, 4vw, 56px); border-bottom: 1px solid var(--border); background: var(--bg-deep); backdrop-filter: none; -webkit-backdrop-filter: none; color: var(--text-primary); }
  .records-modebar > div:first-child { display: flex; align-items: center; }
  .records-modebar strong { font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif); font-size: 16px; font-weight: 500; letter-spacing: 0.01em; color: var(--text-primary); }
  .records-modebar [role="group"] { display: flex; align-items: stretch; gap: 24px; }
  .records-modebar button { position: relative; min-width: 0; padding: 0 2px; border: 0; border-bottom: 1.5px solid transparent; border-radius: 0; background: transparent; color: var(--text-muted); font: 400 13px/1 var(--v2-font-body, var(--font-ui)); letter-spacing: 0.03em; cursor: pointer; transition: color 140ms ease, border-color 140ms ease; }
  .records-modebar button:hover { color: var(--text-primary); }
  .records-modebar button.active { color: var(--text-primary); border-bottom-color: var(--text-primary); font-weight: 500; }
  .records-modebar button:focus-visible { outline: 1px solid var(--text-primary); outline-offset: -3px; }
  .records-index { display: grid; align-content: start; gap: 28px; max-width: 104rem; margin: 0 auto; padding: clamp(28px, 4vw, 56px); }
  .records-index :global(.v2-page-header__title) { font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif); font-weight: 500; letter-spacing: -0.015em; }
  .records-header-actions { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 10px; }
  .records-header-actions button { min-height: 36px; padding: 0 16px; border: 1px solid var(--border); border-radius: 2px; background: transparent; color: var(--text-primary); font: 450 12.5px/1 var(--v2-font-body, var(--font-ui)); cursor: pointer; box-shadow: none; transition: border-color 140ms ease, opacity 140ms ease; }
  .records-header-actions button:hover { border-color: var(--border-hover, var(--text-primary)); }
  .records-header-actions button.primary { border-color: var(--text-primary); background: var(--text-primary); color: var(--bg-deep); font-weight: 500; }
  .records-header-actions button.primary:hover { opacity: 0.86; }
  .records-header-actions button:focus-visible { outline: 1px solid var(--text-primary); outline-offset: 2px; }
  .focus-metrics-badge { display: flex; flex-wrap: wrap; align-items: baseline; gap: 8px 16px; width: 100%; padding: 14px 0; border: 0; border-block: 1px solid var(--border); background: transparent; color: var(--text-primary); font: 400 13px/1.3 var(--v2-font-body, var(--font-ui)); }
  .focus-metrics-label { color: var(--text-muted); font-size: 12px; font-weight: 400; letter-spacing: 0.02em; }
  .focus-metrics-badge strong { font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif); font-variant-numeric: tabular-nums; font-size: 20px; font-weight: 500; }
  .focus-metrics-sep, .focus-metrics-idle, .focus-metrics-meta { color: var(--text-muted); font-size: 12.5px; font-variant-numeric: tabular-nums; }
  @media(max-width:760px){.records-modebar{padding-inline:18px}.records-modebar [role="group"]{gap:16px}.records-index{padding:20px}.records-header-actions{width:100%;justify-content:stretch}.records-header-actions button{flex:1 1 auto}}
  @media(prefers-reduced-motion:reduce){.records-modebar button,.records-header-actions button{transition:none}}
  :global([data-motion="reduce"]) .records-modebar button,:global([data-motion="reduce"]) .records-header-actions button{transition:none}
</style>
