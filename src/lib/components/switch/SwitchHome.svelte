<script lang="ts">
  import { onMount } from "svelte";
  import { gameStore } from "../../stores/games.svelte";
  import { uiStore } from "../../stores/ui.svelte";
  import { navigateTo } from "../../stores/router.svelte";
  import { gameCompletionStatus, gameLastPlayed, gameTotalSeconds, tagsOf } from "../../utils/game";
  import { formatPlayTime } from "../../api";
  import ContinueHeroRail from "./ContinueHeroRail.svelte";
  import type { ViewState } from "../ui-v2";
  import { AsyncState, FilterBar, PageHeader, PageShell } from "../ui-v2";
  import Icon from "../Icon.svelte";
  import GameGrid from "../GameGrid.svelte";
  import { MediaModeSwitcher } from "../../features/media-workspace/components";
  import { AdaptiveChromaStage } from "../../features/media-workspace/chroma";
  import { GameSceneV2, GameVisualV2 } from "../../features/media-workspace/v2";
  import { MediaWorkspaceShell } from "../../features/media-workspace/shell";
  import { adaptGamesToPresentation, type ContentMode, type MediaPresentationAction, type MediaPresentationItem } from "../../features/media-workspace/model";
  import { mediaWorkspaceState } from "../../features/media-workspace/state";
  import { platformStore } from "../../platform";
  import { composeGameVisual } from "../../features/media-workspace/composition";
  import LibraryHealthPanel from "../library/LibraryHealthPanel.svelte";
  import { readLibraryV2Flag } from "../library/feature-flag";
  import { KineticStage, kineticStageStore } from "../../features/kinetic";
  let { taskActiveCount = 0, taskFailedCount = 0 }: { taskActiveCount?: number; taskFailedCount?: number } = $props();

  const quickFilters = [
    { id: "", label: "全部" },
    { id: "recent", label: "最近" },
    { id: "installed", label: "已安装" },
    { id: "favorite", label: "收藏" },
    { id: "playing", label: "游玩中" },
    { id: "completed", label: "已通关" },
    { id: "unplayed", label: "未开玩" },
    { id: "missing_metadata", label: "待补全" },
  ];

  const sortOptions = [
    { id: "recent", label: "最近游玩" },
    { id: "added", label: "最近添加" },
    { id: "name", label: "名称" },
    { id: "rating", label: "评分" },
    { id: "playtime", label: "游玩时长" },
  ];
  const viewModes = [
    { id: "grid", label: "标准", icon: "collection" },
    { id: "compact", label: "封面墙", icon: "diamond" },
    { id: "list", label: "列表", icon: "paperclip" },
  ] as const;

  let now = $state(new Date());
  let searchInput = $state<HTMLInputElement>();
  let healthOpen = $state(false);
  let libraryV2Enabled = $state(false);
  const pendingMediaActions = new Set<string>();

  const allGames = $derived(gameStore.allGames);
  const availabilityGames = $derived(gameStore.availabilityGames);
  const localOnly = $derived(gameStore.availabilityScope === "local");
  const searching = $derived(!!gameStore.searchQuery.trim());
  const workspaceMode = $derived(mediaWorkspaceState.memoryFor("games").mode);
  const effectiveMode = $derived<ContentMode>(searching ? "index" : workspaceMode);
  const showGrid = $derived(effectiveMode === "index");
  const allGamesTitle = $derived(
    searching ? `搜索：${gameStore.searchQuery}` : localOnly ? "本地已安装" : uiStore.viewMode === "list" ? "列表视图" : uiStore.viewMode === "compact" ? "封面墙" : "全部游戏",
  );
  const activeFilterLabel = $derived(quickFilters.find((item) => item.id === (gameStore.quickFilter ?? ""))?.label ?? "全部");
  const activeFilterCount = $derived([
    searching,
    Boolean(gameStore.quickFilter),
    Boolean(gameStore.filterTag),
    gameStore.sortBy !== "recent",
    localOnly,
  ].filter(Boolean).length);
  const libraryState = $derived.by<ViewState>(() => {
    if (gameStore.loadError && availabilityGames.length > 0) return "partial";
    if (gameStore.loadError) return "error";
    if (gameStore.loading && availabilityGames.length > 0) return "refreshing";
    if (gameStore.loading) return "loading";
    if (availabilityGames.length === 0) return "empty";
    return "ready";
  });
  const tagOptions = $derived.by(() => {
    const counts = new Map<string, number>();
    for (const game of availabilityGames) {
      for (const tag of tagsOf(game)) {
        const clean = tag.trim();
        if (!clean) continue;
        counts.set(clean, (counts.get(clean) ?? 0) + 1);
      }
    }
    return [...counts.entries()]
      .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0], "zh-CN"))
      .slice(0, 32)
      .map(([name, count]) => ({ name, count }));
  });

  function dateOf(value: string | null | undefined): number {
    return value ? new Date(value).getTime() || 0 : 0;
  }

  const recent = $derived.by(() => {
    const played = availabilityGames
      .filter((game) => gameLastPlayed(game))
      .sort((a, b) => dateOf(gameLastPlayed(b)) - dateOf(gameLastPlayed(a)));
    const fresh = availabilityGames
      .filter((game) => !gameLastPlayed(game))
      .sort((a, b) => dateOf(b.created_at || b.add_date) - dateOf(a.created_at || a.add_date));
    return [...played, ...fresh].slice(0, 16);
  });

  const homeStats = $derived.by(() => {
    const games = gameStore.allGames;
    const total = games.length;
    const installed = gameStore.installedGames.length;
    const playing = games.filter((game) => gameCompletionStatus(game) === "playing").length;
    const playSeconds = games.reduce((sum, game) => sum + gameTotalSeconds(game), 0);
    return { total, installed, playing, playTime: formatPlayTime(playSeconds) };
  });
  const selected = $derived(gameStore.selectedGame ?? recent[0] ?? null);
  const clock = $derived(now.toLocaleTimeString("zh-CN", { hour: "2-digit", minute: "2-digit", hour12: false }));
  const presentationItems = $derived.by(() => adaptGamesToPresentation(availabilityGames, {
    open: (game) => onactivate(game.id),
    select: onselect,
    launch: onlaunch,
    toggleFavorite: (id) => gameStore.toggleFavorite(id),
  }));
  const visualComposition = $derived.by(() => composeGameVisual(presentationItems, selected?.id ?? null));
  const adaptiveChromaSource = $derived(visualComposition.chromaAsset?.src ?? null);

  $effect(() => {
    if (recent[0] && (!gameStore.selectedGame || !availabilityGames.some((game) => game.id === gameStore.selectedGame?.id))) {
      gameStore.selectGame(recent[0].id);
    }
  });

  let kineticBoot = $state(false);

  onMount(() => {
    libraryV2Enabled = readLibraryV2Flag();
    const storedMode = window.localStorage.getItem("moeplay:game-workspace-mode");
    if (storedMode === "visual" || storedMode === "index" || storedMode === "scene") {
      setWorkspaceMode(storedMode, false);
    } else if (uiStore.libraryMode === "all") {
      setWorkspaceMode("index", false);
    }
    const timer = setInterval(() => (now = new Date()), 30_000);
    // Kinetic 舞台延后到浏览器空闲再挂载，避免 three.js 初始化阻塞首屏（0.16.0 性能项）。
    const idleId = window.requestIdleCallback(() => { kineticBoot = true; }, { timeout: 900 });
    return () => {
      window.cancelIdleCallback(idleId);
      clearInterval(timer);
    };
  });

  function setWorkspaceMode(mode: ContentMode, persist = true) {
    mediaWorkspaceState.setMode(mode, "games");
    uiStore.libraryMode = mode === "index" ? "all" : "home";
    if (persist && typeof window !== "undefined") window.localStorage.setItem("moeplay:game-workspace-mode", mode);
  }

  function onselect(id: string) {
    gameStore.selectGame(id);
    mediaWorkspaceState.selectItem(id, "games");
  }
  function onactivate(id: string) {
    onselect(id);
    uiStore.libraryMode = workspaceMode === "index" ? "all" : "home";
    navigateTo("game-detail", { entity: { kind: "game", id }, focus: "start" });
  }
  function onlaunch(id: string) {
    return gameStore.launch(id);
  }
  async function onMediaAction(item: MediaPresentationItem, action: MediaPresentationAction) {
    const key = `${item.id}:${action.id}`;
    if (pendingMediaActions.has(key)) return;
    pendingMediaActions.add(key);
    if (action.id === "launch") uiStore.notify(`正在启动 ${item.title}…`);
    try {
      await action.run();
    } catch (error) {
      const verb = action.id === "launch" ? "启动" : action.id === "toggle-favorite" ? "收藏操作" : "操作";
      uiStore.notify(`${verb}失败：${error instanceof Error ? error.message : String(error)}`, "error");
    } finally {
      pendingMediaActions.delete(key);
    }
  }
  function focusSearch() { searchInput?.focus(); }
  function closeSearchOrGrid() {
    if (gameStore.searchQuery) {
      gameStore.searchQuery = "";
      return;
    }
    if (effectiveMode === "index") setWorkspaceMode("visual");
  }
  function clearGridFilters() {
    gameStore.searchQuery = "";
    gameStore.quickFilter = null;
    gameStore.filterTag = null;
    gameStore.sortBy = "recent";
  }
  function importLocalGame() {
    if (!platformStore.capabilities.localGameScan) return;
    void gameStore.importGame();
  }
  function openPlatformImport() { navigateTo("steam-import", { focus: "start" }); }
</script>

<PageShell as="div" width="full" scrollable={false} ariaLabel="游戏库" class="library-page-shell">
  {#if kineticBoot}<KineticStage enabled={kineticStageStore.enabled} class="switch-home-kinetic-stage" />{/if}
  <MediaWorkspaceShell
    mode={workspaceMode}
    {searching}
    count={availabilityGames.length}
    {localOnly}
    localCount={gameStore.installedGames.length}
    onToggleLocal={() => (gameStore.availabilityScope = localOnly ? "all" : "local")}
    searchValue={gameStore.searchQuery}
    bind:searchInput
    healthLegacy={!libraryV2Enabled}
    {healthOpen}
    onModeChange={setWorkspaceMode}
    onSearchInput={(value) => (gameStore.searchQuery = value)}
    onClearSearch={() => { gameStore.searchQuery = ""; searchInput?.focus(); }}
    onOpenHealth={() => (healthOpen = true)}
    onImport={importLocalGame}
  >
    {#snippet content()}
      <AsyncState
        state={libraryState}
        loadingDelayMs={0}
        preserveContent={libraryState === "refreshing" || libraryState === "partial"}
        title={libraryState === "empty" ? "还没有游戏" : libraryState === "error" ? "游戏库加载失败" : undefined}
        description={libraryState === "empty"
          ? (localOnly
            ? "没有检测到本地已安装游戏；切换到“全部”可查看已同步的云端库。"
            : platformStore.capabilities.localGameScan
              ? "同步 Steam / Epic、添加本地游戏，开始建立你的游戏库。"
              : "手机版用于浏览、整理和补全已同步的游戏资料；本地 PC 游戏导入请回到桌面端。")
          : libraryState === "error"
            ? (gameStore.loadError ?? undefined)
            : libraryState === "partial"
              ? `部分游戏库数据未能刷新：${gameStore.loadError}`
              : undefined}
        primaryAction={libraryState === "empty" && platformStore.capabilities.localGameScan
          ? { label: "添加本地游戏", onSelect: importLocalGame }
          : libraryState === "error" || libraryState === "partial"
            ? { label: "重试", onSelect: () => gameStore.load() }
            : undefined}
        secondaryAction={libraryState === "empty" && platformStore.capabilities.localGameScan ? { label: "Steam / Epic 导入", onSelect: openPlatformImport } : undefined}
        class="library-async-state"
      >
        {#snippet children()}
          <div class="home-stage">
          {#if showGrid && !searching}
            <div class="home-overview">
              <ContinueHeroRail />
            </div>
          {/if}
          {#if showGrid}
            <div class="index-workbench" data-module-style="cinematic" data-testid="all-games-panel">
              <section class="index-toolbar" aria-labelledby="library-page-title">
                {#snippet gridHeaderActions()}
                  {#if platformStore.capabilities.localGameScan}
                  <button class="header-action add-game" type="button" onclick={importLocalGame}><Icon name="plus" size={14} /> 添加游戏</button>
                  {/if}
                {/snippet}
                <PageHeader
                  id="library-page-title"
                  title={allGamesTitle}
                  description={searching || gameStore.games.length !== allGames.length || (activeFilterLabel && activeFilterLabel !== "全部")
                    ? `${gameStore.games.length}${gameStore.games.length !== allGames.length ? ` / ${allGames.length}` : ""}${activeFilterLabel && activeFilterLabel !== "全部" ? ` · ${activeFilterLabel}` : ""}`
                    : undefined}
                  actions={gridHeaderActions}
                  class="library-grid-header"
                >
                  {#if !searching}
                    <div class="home-stats-row" role="list" aria-label="库概览">
                      <div class="home-stat" role="listitem"><b>{homeStats.total}</b><span>总数</span></div>
                      <div class="home-stat" role="listitem"><b>{homeStats.installed}</b><span>已装</span></div>
                      <div class="home-stat" role="listitem"><b>{homeStats.playing}</b><span>在玩</span></div>
                      <div class="home-stat" role="listitem"><b>{homeStats.playTime}</b><span>时长</span></div>
                      {#if taskActiveCount > 0 || taskFailedCount > 0}
                        <button class="home-task-pill" type="button" onclick={() => navigateTo("tasks")}>
                          <span class="home-task-dot" aria-hidden="true"></span>
                          任务 {taskActiveCount} 进行中
                          {#if taskFailedCount > 0}<span class="home-task-fail">{taskFailedCount} 失败</span>{/if}
                        </button>
                      {/if}
                    </div>
                  {/if}
                </PageHeader>
                {#snippet filterControls()}
                  <div class="chips" role="group" aria-label="快速筛选">
                    {#each quickFilters as filter}
                      <button type="button" class:active={(gameStore.quickFilter ?? "") === filter.id} aria-pressed={(gameStore.quickFilter ?? "") === filter.id} onclick={() => (gameStore.quickFilter = filter.id || null)}>{filter.label}</button>
                    {/each}
                  </div>
                {/snippet}
                {#snippet filterActions()}
                  <div class="selects">
                    <div class="view-switch" role="group" aria-label="视图模式">
                      {#each viewModes as view}
                        <button type="button" class:active={uiStore.viewMode === view.id} aria-pressed={uiStore.viewMode === view.id} onclick={() => (uiStore.viewMode = view.id)}><Icon name={view.icon} size={14}/>{view.label}</button>
                      {/each}
                    </div>
                    <label><span>标签</span><select value={gameStore.filterTag ?? ""} onchange={(event) => (gameStore.filterTag = event.currentTarget.value || null)}><option value="">全部标签</option>{#each tagOptions as tag}<option value={tag.name}>{tag.name} · {tag.count}</option>{/each}</select></label>
                    <label><span>排序</span><select value={gameStore.sortBy} onchange={(event) => (gameStore.sortBy = event.currentTarget.value)}>{#each sortOptions as option}<option value={option.id}>{option.label}</option>{/each}</select></label>
                  </div>
                {/snippet}
                <FilterBar controls={filterControls} actions={filterActions} activeCount={activeFilterCount} onClear={clearGridFilters} busy={gameStore.loading} class="library-filter-bar" />
              </section>
              <div class="index-grid" data-testid="all-games-grid"><GameGrid /></div>
            </div>
          {:else if effectiveMode === "scene"}
            <section class="workspace-view" data-module-style="film-sequence" data-testid="switch-home-scene"><AdaptiveChromaStage src={adaptiveChromaSource} strength="immersive" style="height: 100%;"><GameSceneV2 items={presentationItems} selectedId={selected?.id ?? null} onAction={onMediaAction} onImport={importLocalGame} /></AdaptiveChromaStage></section>
          {:else}
            <section class="workspace-view" data-module-style="cube-editorial" data-testid="switch-home-stage"><AdaptiveChromaStage src={adaptiveChromaSource} strength="balanced" style="height: 100%;"><GameVisualV2 items={presentationItems} selectedId={selected?.id ?? null} onAction={onMediaAction} onImport={importLocalGame} /></AdaptiveChromaStage></section>
          {/if}
          </div>
        {/snippet}
      </AsyncState>
    {/snippet}
  </MediaWorkspaceShell>
  <LibraryHealthPanel open={healthOpen} games={allGames} onClose={() => (healthOpen = false)} />
</PageShell>

<style>
  :global(.library-page-shell.v2-page-shell) { height: 100%; overflow: hidden; }
  :global(.library-page-shell > .v2-page-shell__inner) { height: 100%; max-width: none; padding: 0; display: flex; min-height: 0; position: relative; }
  :global(.switch-home-kinetic-stage) { position: absolute; inset: 0; z-index: 0; pointer-events: none; }
  :global(.library-page-shell .mw-shell) { z-index: 1; }
  :global(.library-page-shell .library-async-state) { width: 100%; height: 100%; min-height: 0; }
  :global(.library-page-shell .library-async-state[data-state]:not([data-state="ready"])) { margin: 1.5rem; height: auto; }
  .workspace-view { width: 100%; height: 100%; min-height: 0; overflow: hidden; }
  .home-stage { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .home-overview { flex: 0 0 auto; background: var(--bg-deep); }
  .home-overview:empty,
  .home-overview:not(:has(*)) { display: none; }
  .home-stats-row { display: inline-flex; align-items: center; gap: 14px; flex-wrap: wrap; }
  .home-stat { display: inline-flex; align-items: baseline; gap: 4px; padding: 0; border-right: 0; line-height: 1; }
  .home-stat b { font-family: var(--v2-font-body, var(--font-ui)); font-size: 12.5px; font-weight: 500; font-variant-numeric: tabular-nums; color: var(--text-primary); }
  .home-stat span { color: var(--text-muted); font-size: 11.5px; font-family: var(--v2-font-body, var(--font-ui)); }
  .home-task-pill { height: 24px; min-height: 24px; display: inline-flex; align-items: center; gap: 6px; padding: 0 2px; border: 0; border-bottom: 1px solid var(--border-hover); border-radius: 0; background: transparent; color: var(--text-secondary); font: 400 11.5px/1 var(--v2-font-body, var(--font-ui)); cursor: pointer; }
  .home-task-pill:focus-visible { outline: 1px solid var(--text-primary); outline-offset: 3px; }
  .home-task-dot { width: 5px; height: 5px; border-radius: 999px; background: var(--accent); animation: home-task-pulse 2s ease-in-out infinite; }
  @keyframes home-task-pulse { 0%, 100% { opacity: 1; } 50% { opacity: 0.35; } }
  .home-task-fail { color: var(--color-error); }
  @media (prefers-reduced-motion: reduce) { .home-task-dot { animation: none; } }
  :global([data-motion="reduce"]) .home-task-dot { animation: none; }
  .home-stage > .index-workbench,
  .home-stage > .workspace-view { flex: 1 1 auto; height: auto; min-height: 0; }
  .index-workbench { height: 100%; min-height: 0; display: grid; grid-template-rows: auto minmax(0, 1fr); background: var(--bg-deep); }
  .index-toolbar { display: grid; gap: 14px; padding: 20px 28px 0; border-bottom: 0; background: transparent; }
  .index-grid { min-height: 0; display: flex; overflow: hidden; padding-bottom: 64px; }
  :global(.index-toolbar .library-grid-header.v2-page-header) { align-items: baseline; gap: 16px; min-height: 36px; padding: 0; border-bottom: 0; }
  :global(.index-toolbar .library-grid-header.v2-page-header .v2-page-header__copy) { display: flex; align-items: baseline; flex-wrap: wrap; gap: 4px 10px; }
  :global(.index-toolbar .library-grid-header.v2-page-header .v2-page-header__title) { font-family: "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif; font-size: clamp(26px, 2.6vw, 36px); font-weight: 500; line-height: 1.1; letter-spacing: -0.015em; }
  :global(.index-toolbar .library-grid-header.v2-page-header .v2-page-header__description) { margin-top: 0; padding: 0; border: 0; border-radius: 0; background: transparent; color: var(--text-muted); font: 400 13px/1.2 var(--v2-font-body, var(--font-ui)); font-variant-numeric: tabular-nums; white-space: nowrap; }
  :global(.index-toolbar .library-filter-bar.v2-filter-bar) { display: flex; align-items: flex-end; gap: 16px; padding: 0; border: 0; border-bottom: 1px solid var(--border); border-radius: 0; background: transparent; backdrop-filter: none; -webkit-backdrop-filter: none; box-shadow: none; flex-wrap: nowrap; }
  :global(.index-toolbar .library-filter-bar .v2-filter-bar__controls) { flex: 1 1 auto; min-width: 0; flex-wrap: nowrap; overflow: hidden; }
  :global(.index-toolbar .library-filter-bar .v2-filter-bar__actions) { flex: 0 0 auto; flex-wrap: nowrap; gap: 14px; padding-bottom: 6px; }
  .header-action { height: 32px; min-height: 32px; display: inline-flex; align-items: center; gap: 5px; padding: 0 14px; border: 1px solid var(--border-hover); border-radius: 2px; background: transparent; color: var(--text-primary); font: 450 12px/1 var(--v2-font-body, var(--font-ui)); cursor: pointer; }
  .header-action.add-game { border: 0; border-radius: 2px; background: #F0EDE6; color: #0B0B0C; font-weight: 500; }
  .header-action.add-game:hover { opacity: 0.86; }
  :global(html[data-theme-pack="shift-editorial"]) .header-action.add-game { background: #1A1816; color: #F4F0E8; }
  .chips { min-width: 0; display: flex; align-items: center; gap: 20px; overflow-x: auto; scrollbar-width: none; }
  .chips button { flex: 0 0 auto; height: 32px; min-height: 32px; padding: 0 1px 8px; border: 0; border-bottom: 1.5px solid transparent; border-radius: 0; background: transparent; color: var(--text-muted); font: 400 13px/1 var(--v2-font-body, var(--font-ui)); letter-spacing: 0.02em; cursor: pointer; white-space: nowrap; transition: color 140ms ease, border-color 140ms ease; }
  .chips button:hover { color: var(--text-primary); }
  .chips button.active { color: var(--text-primary); border-bottom-color: var(--text-primary); font-weight: 500; }
  .selects { display: flex; align-items: center; gap: 14px; }
  .selects label { min-width: 0; display: inline-flex; align-items: center; gap: 5px; white-space: nowrap; }
  .selects label > span { color: var(--text-muted); font-size: 11.5px; font-family: var(--v2-font-body, var(--font-ui)); }
  .selects select { height: 26px; min-height: 26px; max-width: 8.5rem; padding: 0 16px 0 2px; border: 0; border-bottom: 1px solid var(--border); border-radius: 0; background: transparent; color: var(--text-primary); font: 400 12px/1 var(--v2-font-body, var(--font-ui)); cursor: pointer; }
  .selects select:focus-visible { outline: none; border-bottom-color: var(--text-primary); }
  .view-switch { display: inline-flex; align-items: center; gap: 12px; border: 0; border-radius: 0; overflow: visible; }
  .view-switch button { height: 26px; min-height: 26px; display: inline-flex; align-items: center; gap: 4px; padding: 0 1px 2px; border: 0; border-bottom: 1px solid transparent; background: transparent; color: var(--text-muted); font: 400 12px/1 var(--v2-font-body, var(--font-ui)); cursor: pointer; white-space: nowrap; transition: color 140ms ease, border-color 140ms ease; }
  .view-switch button:hover { color: var(--text-primary); }
  .view-switch button.active { color: var(--text-primary); border-bottom-color: var(--text-primary); font-weight: 500; }
  @media (max-width: 1060px) {
    :global(.index-toolbar .library-filter-bar.v2-filter-bar) { flex-wrap: wrap; }
    .selects label > span { display: none; }
  }
  @media (max-width: 760px) {
    .index-toolbar { padding: 8px 12px; gap: 6px; }
    :global(.index-toolbar .library-filter-bar .v2-filter-bar__actions) { width: 100%; flex-wrap: wrap; justify-content: flex-start; }
    .home-stat { padding-right: 8px; }
    .selects { width: 100%; flex-wrap: wrap; }
    .selects label { flex: 1; min-width: 7rem; }
    .selects select { width: 100%; max-width: none; }
    .view-switch { width: 100%; }
    .view-switch button { flex: 1; justify-content: center; }
  }
</style>
