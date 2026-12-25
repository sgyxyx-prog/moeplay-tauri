<script lang="ts">
  import { onMount } from "svelte";
  import { animeStore, COLLECT_TYPES } from "../stores/anime.svelte";
  import type { SearchItem, BangumiSubject } from "../stores/anime.svelte";
  import AnimeDetail from "./anime/AnimeDetail.svelte";
  import SearchDrawer from "./anime/SearchDrawer.svelte";
  import SourceSheet from "./anime/SourceSheet.svelte";
  import AnimeEditorialHome from "./anime/editorial/AnimeEditorialHome.svelte";
  import { focusRovingItem, nextRovingIndex } from "./anime/a11y";
  import Icon from "./Icon.svelte";
  import { Button, Card, EmptyState, SegmentControl, StatBlock, Tag } from "./ui";
  import { AsyncSection, MediaCard, PageShell } from "./ui-v2";
  import type { ViewState } from "./ui-v2";
  import { formatSourceBadge } from "../features/anime-search/merge";
  import { friendlyRecommendationError } from "../features/anime-home/recommendationError";
  import { platformStore } from "../platform/runtime.svelte";
  import { navigateTo } from "../stores/router.svelte";
  import { uiStore } from "../stores/ui.svelte";
  import HandheldMediaShell from "../features/handheld/HandheldMediaShell.svelte";
  import HandheldAnimeHub from "../features/handheld/HandheldAnimeHub.svelte";
  import HandheldStatePanel from "../features/handheld/HandheldStatePanel.svelte";
  import { followingStore, type FollowingItem } from "../features/anime-home/following.svelte";

  let searchInput = $state("");
  let searchInputEl = $state<HTMLInputElement | null>(null);
  let isSearching = $state(false);

  $effect(() => {
    if (uiStore.focusSearchSignal > 0 && uiStore.focusSearchScope === "anime" && searchInputEl) {
      searchInputEl.focus({ preventScroll: true });
      searchInputEl.select?.();
      uiStore.consumeFocusSearchSignal();
    }
  });
  let importText = $state("");
  let importMsg = $state("");
  let searchFocused = $state(false);
  let syncingKazumi = $state(false);
  let kazumiSyncMsg = $state("");
  let kazumiSyncError = $state(false);
  let ruleQuery = $state("");
  let ruleFilter = $state<"all" | "updatable" | "api" | "webview" | "captcha" | "unhealthy">("all");
  let ruleTestStates = $state<Record<string, {
    loading: boolean;
    status?: "ok" | "empty" | "unsupported" | "captcha" | "error";
    count?: number;
    elapsedMs?: number;
    error?: string;
  }>>({});
  let providerV2Active = $state(false);
  let detailReturnFocus = $state<HTMLElement | null>(null);
  let providerV2ReturnFocus = $state<HTMLElement | null>(null);
  let mainTabRefs = $state<Array<HTMLButtonElement | null>>([]);

  const MAIN_TABS = [
    { id: "recommend", label: "推荐", icon: "star" },
    { id: "calendar", label: "时间表", icon: "calendar" },
    { id: "my", label: "我的", icon: "user" },
    { id: "rules", label: "规则", icon: "settings" },
  ] as const;
  type MainTab = (typeof MAIN_TABS)[number]["id"];

  function searchSectionState(): ViewState {
    const resultCount = animeStore.searchResults.reduce((total, [, items]) => total + items.length, 0);
    if (animeStore.loading && resultCount === 0) return "loading";
    if (animeStore.loading && resultCount > 0) return "refreshing";
    if (animeStore.error?.includes("未找到")) return "no-results";
    if (animeStore.error) return "error";
    return resultCount > 0 ? "ready" : "empty";
  }

  function recommendationNotice(error: string | null): string {
    return friendlyRecommendationError(error, "番剧推荐暂时不可用，请检查网络或规则源后重试");
  }

  async function handleSearch(e: Event) {
    e.preventDefault();
    const keyword = searchInput.trim();
    if (!keyword) return;
    searchFocused = false;
    animeStore.addSearchHistory(keyword);
    isSearching = true;
    await animeStore.search(keyword);
    isSearching = false;
  }

  async function runQuickHistorySearch(keyword: string) {
    searchInput = keyword;
    searchFocused = false;
    animeStore.addSearchHistory(keyword);
    isSearching = true;
    await animeStore.search(keyword);
    isSearching = false;
  }

  async function handleSyncKazumi() {
    if (syncingKazumi) return;
    syncingKazumi = true;
    kazumiSyncMsg = "";
    kazumiSyncError = false;
    try {
      const res = await animeStore.syncKazumiRules(true);
      kazumiSyncMsg = `Kazumi 同步完成：共 ${res.total} 个源（新增 ${res.imported}，跳过 ${res.unchanged}${res.syncFailed > 0 ? `，失败 ${res.syncFailed}` : ""}）`;
      kazumiSyncError = res.syncFailed > 0;
    } catch (e) {
      kazumiSyncMsg = `Kazumi 同步失败：${String(e)}`;
      kazumiSyncError = true;
    } finally {
      syncingKazumi = false;
    }
  }

  async function handleTestRule(ruleName: string) {
    if (ruleTestStates[ruleName]?.loading) return;
    ruleTestStates = { ...ruleTestStates, [ruleName]: { loading: true } };
    const result = await animeStore.testRule(ruleName);
    ruleTestStates = { ...ruleTestStates, [ruleName]: { loading: false, ...result } };
  }

  function handleResetRuleHealth(ruleName: string) {
    animeStore.resetRuleHealth(ruleName);
    const next = { ...ruleTestStates };
    delete next[ruleName];
    ruleTestStates = next;
  }

  async function searchFromHandheld(keyword: string) {
    searchInput = keyword;
    await animeStore.search(keyword);
  }

  function clearSearch() {
    searchInput = "";
    animeStore.goHome();
  }

  async function handleImport() {
    if (!importText.trim()) return;
    importMsg = "";
    try {
      const count = await animeStore.importRules(importText.trim());
      importMsg = `导入成功: ${count} 条规则`;
      importText = "";
    } catch (e) {
      importMsg = `导入失败: ${e}`;
    }
  }

  function openResult(ruleName: string, item: SearchItem, trigger?: HTMLElement) {
    detailReturnFocus = trigger ?? (document.activeElement instanceof HTMLElement ? document.activeElement : null);
    animeStore.openDetail(ruleName, item);
  }

  // ── 搜索合并网格：首屏 24 条，其余"显示更多"展开 ─────────────────────
  const SEARCH_GRID_LIMIT = 24;
  let showAllResults = $state(false);
  const mergedResults = $derived(animeStore.mergedSearchResults);
  const updatableCount = $derived(animeStore.updatableRules.length);
  const filteredCatalog = $derived.by(() => {
    const q = ruleQuery.trim().toLowerCase();
    return animeStore.catalog.filter((item) => {
      if (q && !item.name.toLowerCase().includes(q) && !item.author.toLowerCase().includes(q)) return false;
      if (ruleFilter === "updatable") {
        return animeStore.isRuleInstalled(item.name) && animeStore.getRuleVersion(item.name) !== item.version;
      }
      if (ruleFilter === "captcha") return Boolean(item.antiCrawlerEnabled);
      if (ruleFilter === "api" || ruleFilter === "webview" || ruleFilter === "unhealthy") return false;
      return true;
    });
  });
  const filteredInstalledRules = $derived.by(() => {
    void animeStore.healthRevision;
    const q = ruleQuery.trim().toLowerCase();
    return animeStore.rules.filter((rule) => {
      if (q && !rule.name.toLowerCase().includes(q) && !rule.baseUrl.toLowerCase().includes(q)) return false;
      if (ruleFilter === "updatable") {
        const cat = animeStore.catalog.find((c) => c.name === rule.name);
        return Boolean(cat && cat.version !== rule.version);
      }
      if (ruleFilter === "api") return Boolean(rule.api);
      if (ruleFilter === "webview") return Boolean(rule.useWebview);
      if (ruleFilter === "captcha") return Boolean(rule.antiCrawlerConfig?.enabled);
      if (ruleFilter === "unhealthy") return animeStore.getSourceHealth(rule.name).consecutiveFailures > 0;
      return true;
    });
  });
  // Native/fixture backends may return null while the calendar is unavailable.
  // Keep the page renderable and let the dedicated calendar state communicate the
  // failure instead of leaking a TypeError through the page shell.
  const calendarItems = $derived(animeStore.calendar ?? []);
  // 逐源搜索状态汇总（成功/无结果/无搜索配置/需验证/失败）
  const sourceStatusSummary = $derived.by(() => {
    const values = Object.values(animeStore.searchSourceStatus);
    return {
      total: values.length,
      ok: values.filter((s) => s.status === "ok").length,
      empty: values.filter((s) => s.status === "empty").length,
      unsupported: values.filter((s) => s.status === "unsupported").length,
      captcha: values.filter((s) => s.status === "captcha").length,
      error: values.filter((s) => s.status === "error").length,
    };
  });
  const failedSourceDetails = $derived(
    Object.entries(animeStore.searchSourceStatus).filter(
      ([, s]) => s.status === "error" || s.status === "captcha" || s.status === "unsupported",
    ),
  );
  let showSourceFailures = $state(false);
  const visibleMergedResults = $derived(showAllResults ? mergedResults : mergedResults.slice(0, SEARCH_GRID_LIMIT));
  const hiddenResultCount = $derived(Math.max(0, mergedResults.length - SEARCH_GRID_LIMIT));
  const followingItems = $derived(followingStore.items);

  // 收藏是旧版本最稳定的入口：幂等关联到独立追番库，旧记录没有来源时
  // 仍保留条目，页面会显示需要绑定来源，而不会把它静默丢弃。
  $effect(() => {
    followingStore.syncCollections(animeStore.collection);
  });

  function followingUnwatched(item: FollowingItem): number {
    return item.knownEpisodes.filter((episode) => !item.watchedEpisodeIds.includes(episode.id)).length;
  }

  async function checkFollowing(item: FollowingItem) {
    await followingStore.check(item.key);
  }

  function openFollowing(item: FollowingItem) {
    if (item.sourceId === "unknown" || !item.sourceUrl) {
      // Keep the entry visible until the user binds a playable source.
      animeStore.setTab("recommend");
      searchInput = item.title;
      return;
    }
    const trigger = document.activeElement instanceof HTMLElement ? document.activeElement : undefined;
    detailReturnFocus = trigger ?? null;
    animeStore.openDetail(item.sourceId, { name: item.title, url: item.sourceUrl }, item.image);
    // AnimeDetail will load the current source and use the matching history
    // entry for the actual episode/progress resume.
  }

  // 关键词变化（新搜索）时重置展开态
  $effect(() => {
    void animeStore.searchKeyword;
    showAllResults = false;
  });

  function showMoreResults() {
    showAllResults = true;
    animeStore.ensureSearchCovers(mergedResults.length);
  }

  function searchBangumi(subject: BangumiSubject, trigger?: HTMLElement) {
    // 点封面 → 进 Bangumi 详情页（简介/吐槽/角色/制作人员），而非直接插件搜索。
    // 选播放源由详情页的「开始观看」触发。
    detailReturnFocus = trigger ?? (document.activeElement instanceof HTMLElement ? document.activeElement : null);
    animeStore.openInfo(subject);
  }


  function activateMainTab(tab: MainTab, index = MAIN_TABS.findIndex((item) => item.id === tab)) {
    animeStore.setTab(tab);
    if (index >= 0) focusRovingItem(mainTabRefs, index);
  }

  function handleMainTabKeydown(event: KeyboardEvent, index: number) {
    const next = nextRovingIndex(event.key, index, MAIN_TABS.length, "horizontal");
    if (next === null) return;
    event.preventDefault();
    activateMainTab(MAIN_TABS[next].id, next);
  }

  function openProviderV2(event?: MouseEvent) {
    providerV2ReturnFocus = event?.currentTarget instanceof HTMLElement ? event.currentTarget : document.activeElement instanceof HTMLElement ? document.activeElement : null;
    providerV2Active = true;
  }

  function closeProviderV2() {
    providerV2Active = false;
    queueMicrotask(() => providerV2ReturnFocus?.focus({ preventScroll: true }));
  }

  function fmtDate(ts: number) {
    if (!ts) return "";
    const d = new Date(ts);
    return `${d.getFullYear()}-${String(d.getMonth()+1).padStart(2,"0")}-${String(d.getDate()).padStart(2,"0")}`;
  }

  function fmtRelativeTime(iso: string): string {
    if (!iso) return "";
    const diff = Date.now() - new Date(iso).getTime();
    const mins = Math.floor(diff / 60000);
    if (mins < 1) return "刚刚";
    if (mins < 60) return `${mins}分钟前`;
    const hours = Math.floor(mins / 60);
    if (hours < 24) return `${hours}小时前`;
    const days = Math.floor(hours / 24);
    if (days < 30) return `${days}天前`;
    return fmtDate(new Date(iso).getTime());
  }

  function onKeydown(e: KeyboardEvent) {
    if (providerV2Active) return;
    if (e.key === "Escape") {
      if (animeStore.view === "player") {
        return; // 让播放器自己处理 Escape（先退出全屏，再关闭）
      } else if (animeStore.view === "detail") {
        e.stopImmediatePropagation();
        animeStore.closeDetail();
      } else if (animeStore.view === "search") {
        e.stopImmediatePropagation();
        animeStore.goHome();
      }
    }
  }

  function closeAnimeSurface() {
    if (animeStore.view === "player") animeStore.closePlayer();
    else if (animeStore.view === "detail") animeStore.closeDetail();
    else if (animeStore.view === "search") animeStore.goHome();
    else navigateTo("home");
  }

  onMount(() => {
    window.addEventListener("keydown", onKeydown, { capture: true });
    animeStore.init();
    followingStore.startAutoCheck();
    // 预取播放器 chunk（hls.js 较大）：进入番剧页即后台编译加载，避免播放时再等
    void import("./anime/AnimePlayer.svelte").catch(() => {});
    if (animeStore.activeTab === "recommend") {
      animeStore.loadRecommendations();
    }
    // 预取放送表：主页「今日放送」rail 与时间表 tab 共用同一份数据（幂等）
    void animeStore.loadCalendar();
    return () => {
      window.removeEventListener("keydown", onKeydown, { capture: true });
      followingStore.stopAutoCheck();
    };
  });

  const WEEKDAY_NAMES = ["", "周一", "周二", "周三", "周四", "周五", "周六", "周日"];
</script>

{#snippet animePageContent()}
  <section class="anime-page-frame" data-testid="anime-page">
  <div class="anime-shell" class:hidden-by-overlay={providerV2Active || animeStore.view === "detail" || animeStore.view === "player"}>
    <header class="editorial-chrome">
      <div class="editorial-identity">
        <span class="editorial-kicker">MOEPLAY // ANIME</span>
        <strong>番剧节目画报</strong>
      </div>
      <form class="search-form" onsubmit={handleSearch}>
        <label class="search-wrap" aria-label="搜索番剧">
          <Icon name="search" size={14} />
          <input
            bind:this={searchInputEl}
            class="search-input"
            type="search"
            placeholder="搜索番剧..."
            bind:value={searchInput}
            aria-busy={animeStore.loading}
            data-search-scope="anime"
            data-gamepad-nav-down="#anime-tab-recommend"
            onfocus={() => (searchFocused = true)}
            onblur={() => setTimeout(() => { searchFocused = false; }, 160)}
          />
          {#if searchInput}<button class="search-clear" type="button" aria-label="清空搜索" onclick={clearSearch}><Icon name="x" size={13} /></button>{/if}
        </label>
        {#if animeStore.rules.length > 0}
          <label class="rule-filter"><span class="sr-only">搜索来源</span><select class="rule-select" aria-label="搜索来源" onchange={(e) => animeStore.setSelectedRule((e.currentTarget as HTMLSelectElement).value || null)}><option value="">全部源</option>{#each animeStore.rules as rule (rule.name)}<option value={rule.name}>{rule.name}</option>{/each}</select></label>
        {/if}
        <button class="editorial-search-submit" type="submit" disabled={!searchInput.trim() || isSearching}>{isSearching ? "搜索中" : "搜索"}</button>
      </form>
      <button class="provider-v2-entry" type="button" onclick={openProviderV2}><Icon name="layers" size={15} /><span>Provider v2</span></button>
    </header>

    {#if searchFocused && !searchInput.trim() && animeStore.searchHistory.length > 0}
      <div class="search-history-strip" aria-label="最近搜索">
        <span class="history-strip-label">最近搜索</span>
        <div class="history-strip-chips">
          {#each animeStore.searchHistory.slice(0, 8) as kw (kw)}
            <button type="button" class="history-chip" onmousedown={(e) => { e.preventDefault(); void runQuickHistorySearch(kw); }}>{kw}</button>
          {/each}
        </div>
        <button type="button" class="history-strip-clear" onmousedown={(e) => { e.preventDefault(); animeStore.clearSearchHistory(); }}>清空</button>
      </div>
    {/if}

    <!-- Tab Bar -->
    <div class="tab-bar" role="tablist" aria-label="番剧内容分类">
      {#if animeStore.view === "search"}
        <span class="search-label" aria-live="polite">搜索：“{animeStore.searchKeyword}”</span>
        <Button variant="ghost" size="sm" press={clearSearch}>清除</Button>
      {:else}
        {#each MAIN_TABS as tab, index (tab.id)}
          <button
            bind:this={mainTabRefs[index]}
            class="tab-btn"
            class:active={animeStore.activeTab === tab.id}
            type="button"
            role="tab"
            id={`anime-tab-${tab.id}`}
            aria-selected={animeStore.activeTab === tab.id}
            aria-controls={`anime-panel-${tab.id}`}
            data-gamepad-activate="切换栏目"
            tabindex={animeStore.activeTab === tab.id ? 0 : -1}
            onclick={() => activateMainTab(tab.id, index)}
            onkeydown={(event) => handleMainTabKeydown(event, index)}
          >
            <Icon name={tab.icon} size={14} />
            {tab.label}
            {#if tab.id === "rules" && updatableCount > 0}
              <span class="tab-update-badge" title={`${updatableCount} 个规则可更新`}>{updatableCount}</span>
            {/if}
          </button>
        {/each}
      {/if}
    </div>

    <!-- Content -->
    <div class="anime-content">
      {#if animeStore.loading && animeStore.view !== "search"}
        <div class="content-loading">
          <div class="spinner"></div>
          <span>加载中...</span>
        </div>

      <!-- 搜索结果 -->
      {:else if animeStore.view === "search"}
        <AsyncSection
          title={`搜索：“${animeStore.searchKeyword}”`}
          description="跨来源合并同名番剧，封面自动补全；部分来源失败时保留已经返回的结果。"
          state={searchSectionState()}
          details={animeStore.error || undefined}
          preserveContent={animeStore.searchResults.length > 0}
          primaryAction={animeStore.error ? { label: "重新搜索", onSelect: () => void animeStore.search(animeStore.searchKeyword) } : undefined}
          class="search-results-section"
        >
          {#if sourceStatusSummary.total > 0}
            <div class="source-status-bar" role="status">
              <span class="source-status-ok">{sourceStatusSummary.ok} 源成功</span>
              {#if sourceStatusSummary.empty > 0}
                <span class="source-status-empty">· {sourceStatusSummary.empty} 源无结果</span>
              {/if}
              {#if sourceStatusSummary.unsupported > 0}
                <span class="source-status-empty">· {sourceStatusSummary.unsupported} 源无搜索</span>
              {/if}
              {#if sourceStatusSummary.captcha > 0}
                <button type="button" class="source-status-error" onclick={() => (showSourceFailures = !showSourceFailures)}>
                  · {sourceStatusSummary.captcha} 源需验证 {showSourceFailures ? "▲" : "▼"}
                </button>
              {/if}
              {#if sourceStatusSummary.error > 0}
                <button type="button" class="source-status-error" onclick={() => (showSourceFailures = !showSourceFailures)}>
                  · {sourceStatusSummary.error} 源失败 {showSourceFailures ? "▲" : "▼"}
                </button>
              {/if}
              {#if sourceStatusSummary.error > 0 || sourceStatusSummary.captcha > 0}
                <Button variant="ghost" size="sm" press={() => animeStore.retryFailedSources()}
                  disabled={animeStore.retryingSources.size > 0}>
                  {animeStore.retryingSources.size > 0 ? "重试中..." : "重试失败源"}
                </Button>
              {/if}
              {#if animeStore.coverFailedCount > 0}
                <span class="cover-fail-note">· {animeStore.coverFailedCount} 条封面加载失败（Bangumi 连接异常）</span>
              {/if}
            </div>
            {#if showSourceFailures && failedSourceDetails.length > 0}
              <ul class="source-failure-list">
                {#each failedSourceDetails as [name, st] (name)}
                  <li>
                    <span class="failure-source">{name}</span>
                    <span class="failure-reason">
                      {st.status === "captcha" ? "需验证" : st.status === "unsupported" ? "无搜索" : "失败"}
                      · {st.error || "未知错误"}
                    </span>
                    {#if st.status === "captcha"}
                      <Button variant="secondary" size="sm" press={() => void animeStore.openRuleVerification(name, animeStore.searchKeyword, "search")}>
                        打开源站验证
                      </Button>
                    {/if}
                  </li>
                {/each}
              </ul>
            {/if}
          {/if}
          <div class="search-grid" role="list" aria-label="跨源合并搜索结果">
            {#each visibleMergedResults as entry (entry.key)}
              {@const cover = animeStore.getSearchCover(entry.key)}
              <MediaCard
                title={entry.name}
                subtitle={formatSourceBadge(entry.sources)}
                imageSrc={cover || undefined}
                imageAlt={entry.name}
                variant="poster"
                focusKey={`anime-search-${entry.key}`}
                ariaLabel={`查看 ${entry.name} 详情`}
                gamepadActivateLabel="打开番剧详情"
                class="search-cover-card"
                onActivate={(event) => openResult(entry.sources[0], entry.items[0], event.currentTarget as HTMLElement)}
              />
            {/each}
          </div>
          {#if hiddenResultCount > 0 && !showAllResults}
            <div class="search-more">
              <Button variant="ghost" size="sm" press={showMoreResults}>显示更多（剩余 {hiddenResultCount} 条）</Button>
            </div>
          {/if}
        </AsyncSection>

      <!-- ═══════════════════════════════════════════════════════════
           推荐页 — Kazumi 风格 (热门 + 本季新番 + 高分)
           ═══════════════════════════════════════════════════════════ -->
      {:else if animeStore.activeTab === "recommend"}
        <div class="rec-page" id="anime-panel-recommend" role="tabpanel" aria-labelledby="anime-tab-recommend" tabindex="0">
          {#if animeStore.recError}
            <div class="recommendation-notice" role="status">
              <span>{recommendationNotice(animeStore.recError)}</span>
              <button type="button" onclick={() => animeStore.refreshRecommendations()}>重新加载</button>
            </div>
          {/if}
          {#if platformStore.isAndroid && animeStore.recError && animeStore.recSeasonal.length === 0 && animeStore.recTrending.length === 0 && animeStore.recTopRated.length === 0 && animeStore.history.length === 0}
            <HandheldStatePanel
              state="error"
              title="番剧内容暂时不可用"
              description="推荐源没有返回可用数据，搜索入口仍可使用。请检查网络或规则源后重试。"
              primaryAction={{ label: "重新加载", run: () => animeStore.refreshRecommendations() }}
              secondaryAction={{ label: "打开规则", run: () => animeStore.setTab("rules") }}
            />
          {:else}
            <AnimeEditorialHome
              history={animeStore.history}
              seasonal={animeStore.recSeasonal}
              trending={animeStore.recTrending}
              topRated={animeStore.recTopRated}
              seasonalLoading={animeStore.recSeasonalLoading}
              trendingLoading={animeStore.recTrendingLoading}
              topRatedLoading={animeStore.recTopRatedLoading}
              seasonalMore={animeStore.recSeasonalTotal > animeStore.recSeasonal.length}
              trendingMore={animeStore.recTrendingTotal > animeStore.recTrending.length}
              topRatedMore={animeStore.recTopRatedTotal > animeStore.recTopRated.length}
              getImage={(url) => animeStore.getImg(url)}
              onOpenSubject={searchBangumi}
              onResumeHistory={(item, trigger) => { detailReturnFocus = trigger; animeStore.openDetail(item.ruleName, { name: item.name, url: item.sourceUrl }, item.image); }}
              onMoreSeasonal={() => animeStore.loadMoreSeasonal()}
              onMoreTrending={() => animeStore.loadMoreTrending()}
              onMoreTopRated={() => animeStore.loadMoreTopRated()}
              schedule={calendarItems.length ? calendarItems : undefined}
              scheduleLoading={animeStore.calendarLoading}
              onOpenScheduleSubject={(subject, trigger) => { detailReturnFocus = trigger; searchBangumi(subject, trigger); }}
              onOpenCalendarTab={() => animeStore.setTab("calendar")}
            />
          {/if}
        </div>

      <!-- ═══════════════════════════════════════════════════════════
           时间表 — Bangumi Calendar
           ═══════════════════════════════════════════════════════════ -->
      {:else if animeStore.activeTab === "calendar"}
        {#if animeStore.calendarLoading}
          <div class="content-loading">
            <div class="spinner"></div>
            <span>加载时间表...</span>
          </div>
        {:else if calendarItems.length > 0}
          <div class="calendar-section">
            <div class="weekday-tabs">
              {#each calendarItems as day (day.weekday)}
                <button class="weekday-tab"
                  class:active={animeStore.calendarDay === day.weekday}
                  class:today={day.weekday === (new Date().getDay() || 7)}
                  onclick={() => { animeStore.calendarDay = day.weekday; }}>
                  {day.weekday_cn}
                  <span class="weekday-count">
                    {day.items.length}
                  </span>
                  {#if day.weekday === (new Date().getDay() || 7)}
                    <span class="today-dot"></span>
                  {/if}
                </button>
              {/each}
            </div>
            {#each calendarItems.filter(d => d.weekday === animeStore.calendarDay) as currentDay (currentDay.weekday)}
              <div class="cover-grid">
                {#each currentDay.items as sub (sub.id)}
                  <Card padding="none" hoverable={false} class="cover-card" onclick={() => searchBangumi(sub)}>
                    <div class="cover-img-wrap">
                      {#if animeStore.getImg(sub.image)}
                        <img src={animeStore.getImg(sub.image)} alt={sub.name_cn || sub.name} class="cover-img" />
                      {:else if sub.image}
                        <div class="cover-img-loading"><div class="spinner sm"></div></div>
                      {:else}
                        <div class="cover-img-placeholder"><Icon name="film" size={28} /></div>
                      {/if}
                      {#if sub.rating > 0}
                        <span class="cover-rating">{sub.rating.toFixed(1)}</span>
                      {/if}
                    </div>
                    <div class="cover-meta">
                      <span class="cover-title">{sub.name_cn || sub.name}</span>
                      {#if sub.name_cn && sub.name !== sub.name_cn}
                        <span class="cover-sub">{sub.name}</span>
                      {/if}
                      {#if sub.eps_count > 0}
                        <span class="cover-eps">{sub.eps_count} 话</span>
                      {/if}
                    </div>
                  </Card>
                {/each}
              </div>
            {/each}
          </div>
        {:else if animeStore.calendarError}
          <EmptyState
            icon="x"
            title="加载失败"
            description={animeStore.calendarError}
            action={{ label: '重试', onclick: () => animeStore.loadCalendar() }}
            class="content-empty"
          />
        {:else}
          <EmptyState icon="film" title="暂无时间表数据" class="content-empty" />
        {/if}

      <!-- ═══════════════════════════════════════════════════════════
           我的 — 收藏 + 历史 + 统计 (Kazumi 数据页)
           ═══════════════════════════════════════════════════════════ -->
      {:else if animeStore.activeTab === "my"}
        <!-- 统计卡片 -->
        <div class="my-stats-bar">
          <StatBlock label="收藏" value={animeStore.stats.total} class="stat-card" />
          <StatBlock label="在看" value={animeStore.stats.watching} class="stat-card" />
          <StatBlock label="想看" value={animeStore.stats.planned} class="stat-card" />
          <StatBlock label="看过" value={animeStore.stats.watched} class="stat-card" />
          <StatBlock label="历史" value={animeStore.stats.historyCount} class="stat-card" />
        </div>

        <section class="following-center" aria-labelledby="following-center-title" data-testid="following-center">
          <div class="following-heading">
            <div>
              <h2 id="following-center-title">追番更新中心</h2>
            </div>
            <div class="following-heading-actions">
              <span class="following-notice-count">{followingStore.pendingCount} 条待处理</span>
              <Button variant="ghost" size="sm" press={() => void followingStore.checkAll()} disabled={followingItems.some((item) => item.status === "checking")}>
                检查更新
              </Button>
            </div>
          </div>
          {#if followingItems.length === 0}
            <div class="following-empty">将番剧设为“在看”后，这里会按实际播放源检查新集。</div>
          {:else}
            <div class="following-list">
              {#each followingItems as item (item.key)}
                {@const unwatched = followingUnwatched(item)}
                <article class="following-row" data-status={item.status}>
                  <button type="button" class="following-main" onclick={() => openFollowing(item)} aria-label={`打开 ${item.title} 追番`}>
                    <span class="following-cover">
                      {#if item.image}<img src={animeStore.getImg(item.image) || item.image} alt="" loading="lazy" />{:else}<Icon name="film" size={18} />{/if}
                    </span>
                    <span class="following-info">
                      <strong>{item.title}</strong>
                      <small>{item.knownEpisodes.length ? `${unwatched} 集未看 · ${item.sourceId}` : "尚未建立来源剧集基线"}</small>
                      {#if item.status === "unknown"}<em>来源暂不可用，保留上次数据</em>{/if}
                    </span>
                  </button>
                  <span class="following-state" data-state={item.status}>
                    {item.status === "checking" ? "检查中" : item.status === "unknown" ? "待检查" : item.baselineReady ? (item.pendingNoticeIds.length ? `新增 ${item.pendingNoticeIds.length} 集` : "已是最新") : "待建立基线"}
                  </span>
                  <div class="following-actions">
                    <Button variant="quiet" size="sm" press={() => void checkFollowing(item)} disabled={item.status === "checking" || item.sourceId === "unknown" || !item.sourceUrl} ariaLabel={`检查 ${item.title}`}>
                      ↻
                    </Button>
                    <Button variant="quiet" size="sm" press={() => followingStore.setAutoCheck(item.key, !item.autoCheck)} ariaLabel={`${item.autoCheck ? "关闭" : "开启"} ${item.title}自动检查`}>
                      {item.autoCheck ? "自动" : "手动"}
                    </Button>
                    {#if unwatched > 0}
                      <Button variant="quiet" size="sm" press={() => followingStore.markNextUnwatched(item.key)} ariaLabel={`手动标记 ${item.title} 下一集已看`}>
                        标记
                      </Button>
                    {/if}
                    <Button variant="quiet" size="sm" press={() => { followingStore.consumeNotices(item.key); openFollowing(item); }} ariaLabel={`继续 ${item.title}`}>
                      {unwatched ? "继续" : "打开"}
                    </Button>
                  </div>
                </article>
              {/each}
            </div>
          {/if}
        </section>

        <!-- 子 Tab -->
        <SegmentControl
          class="my-sub-tabs"
          options={[
            { value: "collection", label: "收藏" },
            { value: "history", label: "历史记录" },
            { value: "stats", label: "数据统计" },
          ]}
          value={animeStore.mySubTab}
          onChange={(v) => { animeStore.mySubTab = v as any; }}
        />

        <!-- 收藏子页 -->
        {#if animeStore.mySubTab === "collection"}
          <!-- 分类筛选 -->
          <div class="collect-filters">
            {#each [
              { type: 0, label: "全部", count: animeStore.stats.total },
              { type: 1, label: "在看", count: animeStore.stats.watching },
              { type: 2, label: "想看", count: animeStore.stats.planned },
              { type: 3, label: "搁置", count: animeStore.stats.onHold },
              { type: 4, label: "看过", count: animeStore.stats.watched },
              { type: 5, label: "抛弃", count: animeStore.stats.dropped },
            ] as f (f.type)}
              <Tag
                active={animeStore.collectFilter === f.type}
                onclick={() => { animeStore.collectFilter = f.type; }}
                class="filter-chip"
              >
                {f.label}
                {#if f.count > 0}
                  <span class="filter-count">{f.count}</span>
                {/if}
              </Tag>
            {/each}
          </div>

          {#if animeStore.filteredCollection.length === 0}
            <EmptyState
              icon="heart"
              title={animeStore.collectFilter === 0 ? "还没有收藏" : `没有${COLLECT_TYPES[animeStore.collectFilter]}的番剧`}
              description="在番剧详情页中点击收藏按钮添加"
              class="content-empty"
            />
          {:else}
            <div class="collect-grid">
              {#each animeStore.filteredCollection as item (item.key)}
                <Card padding="none" hoverable={false} class="collect-card" ariaLabel={`打开 ${item.name} 详情`} onclick={() => {
                  if (item.ruleSource && item.sourceUrl) {
                    animeStore.openDetail(item.ruleSource, { name: item.name, url: item.sourceUrl }, item.image);
                  }
                }}>
                  <div class="collect-card-img">
                    {#if item.image}
                      <img src={animeStore.getImg(item.image) || item.image} alt=""
                        onerror={(e) => { (e.currentTarget as HTMLImageElement).style.display = "none"; }} />
                    {:else}
                      <div class="collect-card-placeholder"><Icon name="film" size={24} /></div>
                    {/if}
                    <span class="collect-card-type" data-type={item.collectType}>{COLLECT_TYPES[item.collectType]}</span>
                  </div>
                  <div class="collect-card-meta">
                    <span class="collect-card-name">{item.name}</span>
                    {#if item.ruleSource}
                      <span class="collect-card-source">{item.ruleSource}</span>
                    {/if}
                  </div>
                </Card>
              {/each}
            </div>
          {/if}

        <!-- 历史子页 -->
        {:else if animeStore.mySubTab === "history"}
          {#if animeStore.history.length === 0}
            <EmptyState icon="eye" title="暂无观看记录" description="开始观看番剧后将自动记录" class="content-empty" />
          {:else}
            <div class="history-toolbar">
              <span class="history-count">{animeStore.history.length} 条记录</span>
              <Button variant="ghost" size="sm" press={() => animeStore.clearHistory()} class="clear-btn">
                <Icon name="trash" size={13} />
                清空
              </Button>
            </div>
            <div class="history-list">
              {#each animeStore.history as item (item.key)}
                <div class="history-row" role="button" tabindex="0" data-gamepad-group data-gamepad-label={`继续观看 ${item.name}`} data-gamepad-activate="打开番剧详情" onclick={() => {
                  animeStore.openDetail(item.ruleName, { name: item.name, url: item.sourceUrl }, item.image);
                }} onkeydown={(e) => { if (e.key === "Enter") animeStore.openDetail(item.ruleName, { name: item.name, url: item.sourceUrl }, item.image); }}>
                  <div class="history-thumb">
                    {#if item.image}
                      <img src={animeStore.getImg(item.image) || item.image} alt=""
                        onerror={(e) => { (e.currentTarget as HTMLImageElement).style.display = "none"; }} />
                    {:else}
                      <div class="history-thumb-placeholder"><Icon name="film" size={18} /></div>
                    {/if}
                  </div>
                  <div class="history-info">
                    <span class="history-name">{item.name}</span>
                    <span class="history-meta">
                      看到 {item.lastEpisodeName || `第${item.lastEpisode + 1}集`}
                    </span>
                    <span class="history-sub">
                      {item.ruleName} · {fmtRelativeTime(item.updatedAt)}
                    </span>
                  </div>
                  <Button variant="quiet" size="sm" press={(e) => { e.stopPropagation(); animeStore.removeHistory(item.key); }} ariaLabel="删除观看记录" gamepadActivate="删除记录" gamepadSecondaryAction class="remove-btn">
                    <Icon name="x" size={12} />
                  </Button>
                </div>
              {/each}
            </div>
          {/if}

        <!-- 统计子页 -->
        {:else if animeStore.mySubTab === "stats"}
          <div class="stats-page">
            <div class="stats-grid">
              <Card padding="md" class="stats-block">
                <div class="stats-block-title">收藏概览</div>
                <div class="stats-items">
                  <div class="stats-row">
                    <span class="stats-label">总收藏数</span>
                    <span class="stats-val">{animeStore.stats.total}</span>
                  </div>
                  <div class="stats-row">
                    <span class="stats-label">在看</span>
                    <span class="stats-val accent">{animeStore.stats.watching}</span>
                  </div>
                  <div class="stats-row">
                    <span class="stats-label">想看</span>
                    <span class="stats-val">{animeStore.stats.planned}</span>
                  </div>
                  <div class="stats-row">
                    <span class="stats-label">搁置</span>
                    <span class="stats-val">{animeStore.stats.onHold}</span>
                  </div>
                  <div class="stats-row">
                    <span class="stats-label">看过</span>
                    <span class="stats-val green">{animeStore.stats.watched}</span>
                  </div>
                  <div class="stats-row">
                    <span class="stats-label">抛弃</span>
                    <span class="stats-val muted">{animeStore.stats.dropped}</span>
                  </div>
                </div>
                {#if animeStore.stats.total > 0}
                  <div class="stats-bar-wrap">
                    {#if animeStore.stats.watching > 0}
                      <div class="stats-bar watching" style="flex:{animeStore.stats.watching}" title="在看 {animeStore.stats.watching}"></div>
                    {/if}
                    {#if animeStore.stats.planned > 0}
                      <div class="stats-bar planned" style="flex:{animeStore.stats.planned}" title="想看 {animeStore.stats.planned}"></div>
                    {/if}
                    {#if animeStore.stats.onHold > 0}
                      <div class="stats-bar onhold" style="flex:{animeStore.stats.onHold}" title="搁置 {animeStore.stats.onHold}"></div>
                    {/if}
                    {#if animeStore.stats.watched > 0}
                      <div class="stats-bar watched" style="flex:{animeStore.stats.watched}" title="看过 {animeStore.stats.watched}"></div>
                    {/if}
                    {#if animeStore.stats.dropped > 0}
                      <div class="stats-bar dropped" style="flex:{animeStore.stats.dropped}" title="抛弃 {animeStore.stats.dropped}"></div>
                    {/if}
                  </div>
                {/if}
              </Card>

              <Card padding="md" class="stats-block">
                <div class="stats-block-title">观看历史</div>
                <div class="stats-items">
                  <div class="stats-row">
                    <span class="stats-label">历史记录</span>
                    <span class="stats-val">{animeStore.stats.historyCount}</span>
                  </div>
                  <div class="stats-row">
                    <span class="stats-label">已安装规则</span>
                    <span class="stats-val">{animeStore.stats.rulesCount}</span>
                  </div>
                </div>
              </Card>
            </div>
          </div>
        {/if}

      <!-- ═══════════════════════════════════════════════════════════
           规则源
           ═══════════════════════════════════════════════════════════ -->
      {:else if animeStore.activeTab === "rules"}
        <div class="rules-section">
          <!-- GitHub 规则仓库 -->
          <div class="catalog-area">
            <div class="catalog-header">
              <div>
                <h3 class="import-title">Kazumi 规则仓库</h3>
                <p class="import-desc">从 GitHub 一键安装 / 更新社区规则，支持按协议筛选与单源测活</p>
              </div>
              <div class="catalog-actions">
                <Button variant="secondary" size="sm" press={() => void handleSyncKazumi()}
                  disabled={syncingKazumi}>
                  <Icon name="refresh" size={13} />
                  {syncingKazumi ? "同步中..." : "同步 Kazumi 规则库"}
                </Button>
                <Button variant="secondary" size="sm" press={() => animeStore.loadCatalog()}
                  disabled={animeStore.catalogLoading}>
                  <Icon name="refresh" size={13} />
                  {animeStore.catalogLoading ? "加载中..." : "刷新"}
                </Button>
                {#if updatableCount > 0}
                  <Button variant="primary" size="sm" press={() => animeStore.updateAllRules()}
                    disabled={animeStore.catalogLoading}>
                    全部更新 ({updatableCount})
                  </Button>
                {/if}
                {#if animeStore.catalog.length > 0}
                  <Button variant="primary" size="sm" press={() => animeStore.installAllRules()}
                    disabled={animeStore.catalogLoading}>
                    全部安装 ({animeStore.catalog.length})
                  </Button>
                {/if}
              </div>
            </div>

            {#if kazumiSyncMsg}
              <div class="kazumi-sync-banner" class:error={kazumiSyncError} role="status">
                <span>{kazumiSyncMsg}</span>
                <button type="button" aria-label="关闭同步提示" onclick={() => (kazumiSyncMsg = "")}><Icon name="x" size={12} /></button>
              </div>
            {/if}

            <div class="rules-filter-bar">
              <label class="rules-search-field">
                <Icon name="search" size={13} />
                <input type="search" bind:value={ruleQuery} placeholder="按名称或域名筛选规则…" aria-label="筛选规则" />
              </label>
              <div class="rules-filter-pills" role="group" aria-label="规则筛选条件">
                {#each [
                  { id: "all", label: "全部" },
                  { id: "updatable", label: `可更新 (${updatableCount})` },
                  { id: "api", label: "JSON API" },
                  { id: "webview", label: "WebView" },
                  { id: "captcha", label: "含验证码" },
                  { id: "unhealthy", label: "异常" },
                ] as pill (pill.id)}
                  <button
                    type="button"
                    class:active={ruleFilter === pill.id}
                    onclick={() => (ruleFilter = pill.id as typeof ruleFilter)}
                  >{pill.label}</button>
                {/each}
              </div>
            </div>

            {#if animeStore.catalogError}
              <div class="catalog-error">
                <Icon name="x" size={14} />
                <span>{animeStore.catalogError}</span>
              </div>
            {/if}

            {#if filteredCatalog.length > 0}
              <div class="catalog-grid">
                {#each filteredCatalog as item (item.name)}
                  {@const installed = animeStore.isRuleInstalled(item.name)}
                  {@const localVer = animeStore.getRuleVersion(item.name)}
                  {@const hasUpdate = installed && localVer !== item.version}
                  {@const installing = animeStore.isRuleInstalling(item.name)}
                  <div class="catalog-item" class:installed>
                    <div class="catalog-item-info">
                      <span class="catalog-name">{item.name}</span>
                      <span class="catalog-meta">
                        v{item.version}
                        {#if item.lastUpdate}
                          · {fmtDate(item.lastUpdate)}
                        {/if}
                        {#if item.antiCrawlerEnabled}
                          <span class="catalog-badge warn">验证码</span>
                        {/if}
                      </span>
                    </div>
                    {#if installing}
                      <span class="catalog-status installing">安装中...</span>
                    {:else if hasUpdate}
                      <Button variant="secondary" size="sm" press={() => animeStore.installRule(item.name)}>
                        更新
                      </Button>
                    {:else if installed}
                      <span class="catalog-status installed-badge">已安装</span>
                    {:else}
                      <Button variant="primary" size="sm" press={() => animeStore.installRule(item.name)}>
                        安装
                      </Button>
                    {/if}
                  </div>
                {/each}
              </div>
            {:else if !animeStore.catalogLoading}
              <EmptyState title="暂无规则数据" description="点击「刷新」从 GitHub 加载规则列表" class="catalog-empty" />
            {/if}
          </div>

          <!-- 手动导入 -->
          <details class="manual-import">
            <summary class="manual-summary">手动导入 JSON 规则</summary>
            <div class="import-area">
              <textarea
                class="import-textarea"
                bind:value={importText}
                placeholder={'[\n  {\n    "name": "规则名称",\n    "baseURL": "https://...",\n    ...\n  }\n]'}
                rows="5"
              ></textarea>
              <div class="import-actions">
                <Button variant="primary" press={handleImport} disabled={!importText.trim()}>
                  导入规则
                </Button>
                {#if importMsg}
                  <span class="import-msg" class:error={importMsg.includes("失败")}>{importMsg}</span>
                {/if}
              </div>
            </div>
          </details>

          <!-- 已安装规则列表 -->
          {#if animeStore.rules.length > 0}
            <div class="rules-list">
              <h3 class="rules-title">已安装规则 ({filteredInstalledRules.length} / {animeStore.rules.length})</h3>
              {#each filteredInstalledRules as rule (rule.name)}
                {@const health = animeStore.getSourceHealth(rule.name)}
                {@const probe = ruleTestStates[rule.name]}
                <div class="rule-row">
                  <div class="rule-info">
                    <span class="rule-name">{rule.name}</span>
                    <span class="rule-meta">
                      v{rule.version}
                      · {rule.baseUrl}
                      {#if rule.api}<span class="rule-badge rule-badge--api">API</span>{/if}
                      {#if rule.usePost}<span class="rule-badge">POST</span>{/if}
                      {#if rule.useWebview}<span class="rule-badge">WebView</span>{/if}
                      {#if rule.adBlocker}<span class="rule-badge">AdBlock</span>{/if}
                      {#if animeStore.isBuiltinRule(rule.name)}<span class="rule-badge rule-badge--builtin">内置</span>{/if}
                      {#if health.successCount + health.failureCount > 0}
                        <span class="rule-health" class:unhealthy={health.consecutiveFailures > 0}>
                          · 成功率 {Math.round(health.successCount / (health.successCount + health.failureCount) * 100)}%{#if health.consecutiveFailures > 0}&nbsp;· 连续失败 {health.consecutiveFailures}{/if}
                        </span>
                      {/if}
                    </span>
                  </div>
                  <div class="rule-row-actions">
                    {#if probe && !probe.loading && probe.status}
                      <span class={`rule-probe-badge is-${probe.status}`}>
                        {#if probe.status === "ok"}✓ {probe.count}条 · {probe.elapsedMs}ms
                        {:else if probe.status === "empty"}无结果 · {probe.elapsedMs}ms
                        {:else if probe.status === "captcha"}需验证
                        {:else if probe.status === "unsupported"}无搜索
                        {:else}失败{/if}
                      </span>
                    {/if}
                    <Button variant="secondary" size="sm" disabled={probe?.loading} press={() => void handleTestRule(rule.name)}>
                      {probe?.loading ? "测活中…" : "测活"}
                    </Button>
                    {#if health.consecutiveFailures > 0}
                      <Button variant="quiet" size="sm" press={() => handleResetRuleHealth(rule.name)}>重置健康</Button>
                    {/if}
                    {#if !animeStore.isBuiltinRule(rule.name)}
                      <Button variant="quiet" size="sm" press={() => animeStore.removeRule(rule.name)} ariaLabel="删除规则" class="remove-rule">
                        <Icon name="trash" size={14} />
                      </Button>
                    {/if}
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
    </div>
  </div>

  <!-- Overlays -->
  {#if !providerV2Active && (animeStore.view === "detail" || animeStore.view === "player")}
    <div class="overlays">
      {#if animeStore.view === "player"}
        <!-- 播放器（含 hls.js）按需加载：进入番剧页即预取 chunk，播放时微任务级挂载 -->
        {#await import("./anime/AnimePlayer.svelte") then { default: AnimePlayer }}
          <AnimePlayer />
        {/await}
      {:else}
        <AnimeDetail returnFocus={() => detailReturnFocus} />
      {/if}
    </div>
  {/if}

  {#if providerV2Active}
    <div class="provider-v2-overlay">
      <!-- v2 工作台（含 hls.js 的播放器）按需加载 -->
      {#await import("./anime/provider-v2/ProviderV2Workspace.svelte") then { default: ProviderV2Workspace }}
        <ProviderV2Workspace onExit={closeProviderV2} />
      {/await}
    </div>
  {:else}
    <!-- Search drawer (always available in classic mode) -->
    <SearchDrawer />

    <!-- Source sheet (opened from detail page FAB) -->
    <SourceSheet />
  {/if}
  </section>
{/snippet}

{#snippet handheldAnimeOverlay()}
  {#if providerV2Active}
    <div class="provider-v2-overlay handheld-provider-overlay">
      {#await import("./anime/provider-v2/ProviderV2Workspace.svelte") then { default: ProviderV2Workspace }}
        <ProviderV2Workspace onExit={closeProviderV2} />
      {/await}
    </div>
  {:else if animeStore.view === "player"}
    {#await import("./anime/AnimePlayer.svelte") then { default: AnimePlayer }}
      <AnimePlayer />
    {/await}
  {:else if animeStore.view === "detail"}
    <AnimeDetail returnFocus={() => detailReturnFocus} />
  {/if}
  <SourceSheet />
{/snippet}

<PageShell as="div" ariaLabel="番剧主内容" width="full" class="anime-page">
  {#if platformStore.isAndroid}
    <HandheldMediaShell
      kind="anime"
      title={animeStore.view === "player" ? "正在播放" : animeStore.view === "detail" ? "番剧详情" : "番剧媒体中心"}
      subtitle="横屏影院 · 手柄优先 · A 播放 / X 选集 / Y 设置"
      chromeMode={animeStore.view === "player" ? "auto" : "persistent"}
      artwork={{ role: "anime" }}
      onback={closeAnimeSurface}
      overlay={handheldAnimeOverlay}
    >
      {#snippet children()}
        <HandheldAnimeHub
          onSearch={searchFromHandheld}
          onOpenResult={openResult}
          onOpenSubject={searchBangumi}
          onResumeHistory={(item, trigger) => { detailReturnFocus = trigger ?? null; void animeStore.resumeHistory(item); }}
          onOpenRules={() => animeStore.setTab("rules")}
          onOpenProvider={openProviderV2}
          onBack={closeAnimeSurface}
        />
      {/snippet}
    </HandheldMediaShell>
  {:else}
    {@render animePageContent()}
  {/if}
</PageShell>

<style>
  :global(.v2-page-shell.anime-page) { height: 100%; padding: 0; }
  :global(.v2-page-shell.anime-page > .v2-page-shell__inner) { height: 100%; max-width: none; padding: 0; }
  .anime-page-frame { height: 100%; min-height: 0; }
  :global(.anime-filter-bar) { margin: 0 20px 8px; }
  .rule-filter { display: contents; }
  .sr-only { position: absolute; width: 1px; height: 1px; padding: 0; margin: -1px; overflow: hidden; clip: rect(0,0,0,0); white-space: nowrap; border: 0; }
  .search-clear { width: 1.8rem; height: 1.8rem; display: grid; place-items: center; border: 0; border-radius: 2px; background: transparent; color: var(--text-muted); cursor: pointer; }
  .search-clear:hover { color: var(--text-primary); background: var(--bg-elev); }

  .anime-page-frame {
    height: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    position: relative;
    color: var(--text-primary);
    background: var(--bg-deep, var(--bg-base));
  }
  .anime-page-frame :global(.ui-button) {
    border-radius: 2px;
    box-shadow: none;
  }
  .anime-page-frame :global(.ui-button--primary) {
    background: var(--text-primary);
    color: var(--bg-deep, var(--bg-base));
    border: 1px solid var(--text-primary);
    font-weight: 550;
  }
  .anime-page-frame :global(.ui-button--primary:hover:not(:disabled)) {
    opacity: 0.88;
    background: var(--text-primary);
    color: var(--bg-deep, var(--bg-base));
  }
  .anime-page-frame :global(.ui-button--secondary) {
    background: transparent;
    color: var(--text-primary);
    border: 1px solid var(--border);
  }
  .anime-page-frame :global(.ui-button--secondary:hover:not(:disabled)) {
    border-color: var(--border-hover);
    background: var(--bg-elev);
  }

  .anime-shell {
    height: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--bg-deep, var(--bg-base));
  }
  .anime-shell.hidden-by-overlay {
    visibility: hidden;
    pointer-events: none;
  }

  .editorial-chrome {
    flex: 0 0 auto;
    display: grid;
    grid-template-columns: minmax(10rem, .6fr) minmax(20rem, 1.45fr) auto;
    align-items: center;
    gap: clamp(1rem, 3vw, 2.5rem);
    min-height: 4.5rem;
    padding: 0.85rem clamp(1.25rem, 3vw, 2.5rem);
    border-bottom: 1px solid var(--border);
    background: var(--bg-deep, var(--bg-base));
  }
  .editorial-identity { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .editorial-kicker {
    color: var(--accent, #e8557f);
    font: 700 9.5px/1 var(--font-mono, monospace);
    letter-spacing: 0.16em;
  }
  .search-history-strip {
    flex: 0 0 auto;
    display: flex; align-items: center; gap: 10px; flex-wrap: wrap;
    padding: 8px clamp(1.25rem, 3vw, 2.5rem);
    border-bottom: 1px solid var(--border);
    background: var(--bg-elev);
  }
  .history-strip-label { color: var(--text-muted); font-size: 11.5px; }
  .history-strip-chips { display: flex; flex-wrap: wrap; gap: 6px; flex: 1; min-width: 0; }
  .history-chip {
    padding: 3px 10px; border: 1px solid var(--border); border-radius: 999px;
    background: transparent; color: var(--text-secondary); font-size: 12px; cursor: pointer;
  }
  .history-chip:hover { border-color: var(--accent); color: var(--text-primary); }
  .history-strip-clear { border: 0; background: transparent; color: var(--text-muted); font-size: 11.5px; cursor: pointer; }
  .history-strip-clear:hover { color: var(--text-primary); }
  .editorial-identity strong {
    color: var(--text-primary);
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: clamp(1.25rem, 1.8vw, 1.6rem);
    font-weight: 500;
    line-height: 1.15;
    letter-spacing: 0.01em;
    white-space: nowrap;
  }
  .provider-v2-entry {
    min-height: 2.25rem;
    display: inline-flex;
    align-items: center;
    gap: .45rem;
    padding: 0 .85rem;
    border: 1px solid var(--border);
    border-radius: 2px;
    background: transparent;
    color: var(--text-secondary);
    font: 500 0.8125rem/1 var(--v2-font-body, var(--font-ui));
    cursor: pointer;
    transition: border-color 140ms ease, color 140ms ease, background 140ms ease;
  }
  .provider-v2-entry:hover, .provider-v2-entry:focus-visible {
    color: var(--text-primary);
    border-color: var(--border-hover);
    background: var(--bg-elev);
    outline: none;
  }
  .search-form { min-width: 0; display: flex; align-items: center; gap: 0.75rem; background: transparent; }
  .search-wrap {
    min-width: 0;
    flex: 1;
    display: flex;
    align-items: center;
    gap: .6rem;
    min-height: 2.4rem;
    padding: 0 0.2rem;
    border: 0;
    border-bottom: 1px solid var(--border);
    border-radius: 0;
    background: transparent;
    color: var(--text-muted);
    transition: border-color 140ms ease, color 140ms ease;
  }
  .search-wrap:focus-within { border-bottom-color: var(--text-primary); color: var(--text-primary); }
  .search-input {
    min-width: 0;
    flex: 1;
    padding: 0;
    border: 0;
    outline: 0;
    background: transparent;
    color: var(--text-primary);
    font: 400 .875rem/1.3 var(--v2-font-body, var(--font-ui));
  }
  .search-input::placeholder { color: var(--text-muted); }
  .search-clear { flex: 0 0 auto; width: 1.75rem; height: 1.75rem; border-radius: 2px; color: var(--text-muted); }
  .rule-filter { display: contents; }
  .rule-select {
    min-width: 7.5rem;
    min-height: 2.4rem;
    padding: 0 .4rem;
    border: 0;
    border-bottom: 1px solid var(--border);
    border-radius: 0;
    outline: 0;
    background: transparent;
    color: var(--text-secondary);
    font: 400 .8125rem/1 var(--v2-font-body, var(--font-ui));
    cursor: pointer;
    transition: border-color 140ms ease, color 140ms ease;
  }
  .rule-select option { background: var(--bg-elev); color: var(--text-primary); }
  .rule-select:focus { border-bottom-color: var(--text-primary); color: var(--text-primary); }
  .editorial-search-submit {
    min-width: 4.5rem;
    min-height: 2.25rem;
    padding: 0 1rem;
    border: 1px solid var(--text-primary);
    border-radius: 2px;
    background: var(--text-primary);
    color: var(--bg-deep, var(--bg-base));
    font: 550 .8125rem/1 var(--v2-font-body, var(--font-ui));
    letter-spacing: 0.02em;
    cursor: pointer;
    transition: opacity 140ms ease;
  }
  .editorial-search-submit:hover:not(:disabled) { opacity: .88; }
  .editorial-search-submit:disabled { opacity: .32; cursor: not-allowed; }
  .tab-bar {
    flex: 0 0 auto;
    display: flex;
    align-items: stretch;
    gap: 1.75rem;
    min-height: 2.9rem;
    padding: 0 clamp(1.25rem, 3vw, 2.5rem);
    border-bottom: 1px solid var(--border);
    background: var(--bg-deep, var(--bg-base));
  }
  .tab-btn {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: .45rem;
    min-width: 0;
    padding: 0 .1rem;
    border: 0;
    border-radius: 0;
    background: transparent;
    color: var(--text-muted);
    font: 500 .875rem/1 var(--v2-font-body, var(--font-ui));
    letter-spacing: .02em;
    cursor: pointer;
    transition: color 140ms ease;
  }
  .tab-btn.active { background: transparent; color: var(--text-primary); }
  .tab-btn.active::after {
    content: "";
    position: absolute;
    right: 0;
    bottom: -1px;
    left: 0;
    height: 2px;
    background: var(--accent, #e8557f);
  }
  .tab-btn:not(.active):hover, .tab-btn:focus-visible { color: var(--text-primary); outline: none; }
  .tab-btn:focus-visible { box-shadow: 0 2px 0 var(--border-hover); }
  .tab-update-badge {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 1.05rem;
    height: 1.05rem;
    padding: 0 .25rem;
    border-radius: 2px;
    background: var(--accent-lo);
    color: var(--accent);
    font: 600 .65rem/1 var(--v2-font-body, var(--font-ui));
    font-variant-numeric: tabular-nums;
  }
  .search-label { flex: 1; align-self: center; color: var(--text-secondary); font: 400 .875rem/1.3 var(--v2-font-body, var(--font-ui)); }
  .anime-content { flex: 1; min-height: 0; overflow-y: auto; padding: 0; display: flex; flex-direction: column; background: var(--bg-deep, var(--bg-base)); }
  .anime-content > :not(.rec-page) { margin: clamp(1.25rem, 3vw, 2.5rem); }
  .rec-page { display: block; min-height: 100%; outline: none; }
  :global(.ui-empty.rec-empty) { padding: 24px 0; text-align: center; color: var(--text-muted); font-size: 13px; }
  @media (max-width: 900px) {
    .editorial-chrome { grid-template-columns: 1fr auto; }
    .editorial-identity { display: none; }
    .search-form { grid-column: 1; }
    .provider-v2-entry { grid-column: 2; }
    .tab-bar { gap: 1.25rem; }
    .cover-grid { grid-template-columns: repeat(auto-fill, minmax(112px, 1fr)); }
  }
  @media (max-width: 620px) {
    .editorial-chrome { grid-template-columns: 1fr auto; gap: .6rem; padding: .75rem 1rem; }
    .rule-filter { display: none; }
    .provider-v2-entry span { display: none; }
    .provider-v2-entry { width: 2.3rem; justify-content: center; padding: 0; }
    .tab-bar { padding-inline: 1rem; gap: 1rem; overflow-x: auto; scrollbar-width: none; }
    .tab-bar::-webkit-scrollbar { display: none; }
    .tab-btn { flex: 0 0 auto; font-size: .8125rem; }
    .tab-btn :global(svg) { display: none; }
    .anime-content > :not(.rec-page) { margin: 1rem; }
    .cover-grid, .collect-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 14px 10px; }
    .weekday-tabs { flex-wrap: nowrap; overflow-x: auto; padding-bottom: 2px; scrollbar-width: none; }
    .weekday-tabs::-webkit-scrollbar { display: none; }
    .weekday-tab { flex: 0 0 auto; min-height: 40px; padding-inline: 2px; }
    .stats-grid { grid-template-columns: 1fr; }
    .catalog-header { flex-direction: column; }
    .catalog-actions { width: 100%; overflow-x: auto; }
    .history-row { min-height: 72px; padding-inline: 8px; }
  }

  @media (max-height: 520px) and (orientation: landscape) {
    .editorial-chrome { min-height: 3.4rem; padding-block: .35rem; }
    .tab-bar { min-height: 2.5rem; }
    .tab-btn { min-height: 2.5rem; }
    .anime-content > :not(.rec-page) { margin-block: .75rem; }
    .cover-grid { grid-template-columns: repeat(auto-fill, minmax(104px, 1fr)); gap: 10px; }
  }

  /* ── Cover Card Grid ─────────────────────────────────────── */
  .cover-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(144px, 1fr));
    gap: 24px 16px;
  }
  :global(.ui-card.cover-card) {
    display: flex; flex-direction: column; gap: 10px;
    border: none; border-radius: 2px; box-shadow: none;
    background: transparent; padding: 0; cursor: pointer;
    text-align: left; color: var(--text-primary);
    transition: transform 180ms ease, opacity 180ms ease;
  }
  :global(.ui-card.cover-card:hover) { transform: translateY(-2px); }
  :global(.ui-card.cover-card:active) { opacity: 0.85; }

  .cover-img-wrap {
    position: relative; width: 100%; aspect-ratio: 3/4;
    border: 0; border-radius: 2px; overflow: hidden;
    background: var(--bg-elev);
  }
  .cover-img {
    width: 100%; height: 100%; object-fit: cover;
    display: block;
  }
  .cover-img-placeholder, .cover-img-loading {
    width: 100%; height: 100%;
    display: grid; place-items: center;
    color: var(--text-muted);
    background: var(--bg-elev);
  }
  .cover-rating {
    position: absolute; top: 6px; right: 6px;
    padding: 2px 6px; border-radius: 2px;
    background: rgba(11, 11, 12, 0.78);
    color: var(--text-primary); font-size: 11px; font-weight: 550;
    font-variant-numeric: tabular-nums;
  }
  .cover-meta { padding: 0; display: flex; flex-direction: column; gap: 3px; }
  .cover-title {
    font-size: 13px; font-weight: 500; line-height: 1.4;
    overflow: hidden; text-overflow: ellipsis;
    display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical;
  }
  .cover-sub {
    font-size: 11px; color: var(--text-muted); line-height: 1.3;
    overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
  }
  .cover-eps { font-size: 11px; color: var(--text-muted); }

  /* ── Calendar ──────────────────────────────────────────────── */
  .calendar-section { display: flex; flex-direction: column; gap: 22px; }
  .weekday-tabs {
    display: flex;
    gap: 1.5rem;
    flex-wrap: wrap;
    border-bottom: 1px solid var(--border);
  }
  .weekday-tab {
    padding: 0 2px 10px;
    border: 0;
    border-bottom: 1.5px solid transparent;
    border-radius: 0;
    margin-bottom: -1px;
    background: transparent;
    color: var(--text-muted);
    font-size: 13.5px;
    font-weight: 500;
    cursor: pointer;
    transition: color 140ms ease, border-color 140ms ease;
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .weekday-tab.active {
    background: transparent;
    border-bottom-color: var(--text-primary);
    color: var(--text-primary);
    font-weight: 550;
  }
  .weekday-tab:not(.active):hover { background: transparent; color: var(--text-primary); }
  .weekday-count {
    font-size: 11px;
    font-weight: 400;
    color: var(--text-muted);
    background: transparent;
    padding: 0;
    font-variant-numeric: tabular-nums;
  }
  .weekday-tab.active .weekday-count {
    color: var(--text-secondary);
    background: transparent;
  }
  .today-dot {
    width: 4px; height: 4px; border-radius: 50%;
    background: var(--accent);
    margin-left: 1px;
  }

  /* ═══════════════════════════════════════════════════════════
     我的 — 数据页
     ═══════════════════════════════════════════════════════════ */
  .my-stats-bar {
    display: flex; gap: 16px; flex-wrap: wrap;
    padding-bottom: 18px;
    border-bottom: 1px solid var(--border);
  }
  :global(.ui-stat.stat-card) {
    flex: 1; min-width: 84px;
    border: 0; border-radius: 0; background: transparent; box-shadow: none;
  }

  .following-center {
    display: flex;
    flex-direction: column;
    gap: 14px;
    margin: 24px 0 12px;
    padding: 20px 0 16px;
    border: 0;
    border-top: 1px solid var(--border);
    border-bottom: 1px solid var(--border);
    border-radius: 0;
    background: transparent;
  }
  .following-heading { display: flex; align-items: baseline; justify-content: space-between; gap: 16px; padding-bottom: 10px; border-bottom: 1px solid var(--border); }
  .following-heading h2 {
    margin: 0;
    color: var(--text-primary);
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: 20px;
    font-weight: 500;
    letter-spacing: 0.01em;
  }
  .following-heading-actions { display: flex; align-items: center; gap: 12px; }
  .following-notice-count { color: var(--text-muted); font-size: 12px; white-space: nowrap; }
  .following-empty { padding: 18px 0 8px; color: var(--text-muted); font-size: 13px; }
  .following-list { display: flex; flex-direction: column; gap: 0; }
  .following-row { display: flex; align-items: center; gap: 12px; min-width: 0; padding: 10px 4px; border: 0; border-bottom: 1px solid var(--border); border-radius: 0; background: transparent; transition: background 140ms ease; }
  .following-row:last-child { border-bottom: 0; }
  .following-row:hover { background: var(--bg-elev); }
  .following-main { display: flex; align-items: center; flex: 1; min-width: 0; gap: 12px; padding: 0; border: 0; background: none; color: inherit; text-align: left; cursor: pointer; }
  .following-cover { display: grid; flex: 0 0 40px; place-items: center; width: 40px; height: 52px; overflow: hidden; border-radius: 2px; background: var(--bg-elev); color: var(--text-muted); }
  .following-cover img { width: 100%; height: 100%; object-fit: cover; }
  .following-info { display: flex; min-width: 0; flex-direction: column; gap: 3px; }
  .following-info strong { overflow: hidden; color: var(--text-primary); font-size: 13.5px; font-weight: 500; text-overflow: ellipsis; white-space: nowrap; }
  .following-info small { overflow: hidden; color: var(--text-muted); font-size: 11.5px; text-overflow: ellipsis; white-space: nowrap; }
  .following-info em { color: var(--v2-color-warning, #fbbf24); font-size: 11px; font-style: normal; }
  .following-state { flex: 0 0 auto; color: var(--text-muted); font: 500 11.5px/1.2 var(--v2-font-body, var(--font-ui)); }
  .following-state[data-state="ready"] { color: var(--v2-color-success, #4ade80); }
  .following-state[data-state="unknown"] { color: var(--v2-color-warning, #fbbf24); }
  .following-actions { display: flex; flex: 0 0 auto; gap: 4px; }
  @media (max-width: 620px) {
    .following-heading { align-items: start; flex-direction: column; gap: 10px; }
    .following-heading-actions { width: 100%; justify-content: space-between; }
    .following-state { display: none; }
  }

  :global(.ui-segment.my-sub-tabs) {
    padding: 0;
    margin-top: 12px;
    border: 0;
    border-bottom: 1px solid var(--border);
    border-radius: 0;
    background: transparent;
    gap: 1.5rem;
  }
  :global(.ui-segment.my-sub-tabs button) {
    border: 0;
    border-bottom: 1.5px solid transparent;
    border-radius: 0;
    margin-bottom: -1px;
    background: transparent;
    box-shadow: none;
    color: var(--text-muted);
    padding: 10px 2px;
  }
  :global(.ui-segment.my-sub-tabs button[aria-pressed="true"]),
  :global(.ui-segment.my-sub-tabs button[aria-selected="true"]),
  :global(.ui-segment.my-sub-tabs button.is-active) {
    background: transparent;
    color: var(--text-primary);
    border-bottom-color: var(--text-primary);
  }

  /* 收藏筛选 */
  .collect-filters {
    display: flex; gap: 1.25rem; flex-wrap: wrap; padding: 14px 0 8px;
    border-bottom: 1px solid var(--border);
    margin-bottom: 18px;
  }
  :global(.ui-tag.filter-chip) {
    border: 0;
    border-bottom: 1.5px solid transparent;
    border-radius: 0;
    background: transparent;
    color: var(--text-muted);
    padding: 0 2px 8px;
    margin-bottom: -9px;
    font-size: 13px;
    font-weight: 500;
  }
  :global(.ui-tag.filter-chip.is-active) {
    background: transparent;
    color: var(--text-primary);
    border-bottom-color: var(--text-primary);
  }
  .filter-count {
    font-size: 11px; font-weight: 400;
    padding: 0 0 0 4px; border-radius: 0;
    background: transparent;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }
  :global(.ui-tag.filter-chip.is-active) .filter-count {
    background: transparent;
    color: var(--text-secondary);
  }

  /* 收藏卡片网格 */
  .collect-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(144px, 1fr));
    gap: 24px 16px;
  }
  :global(.ui-card.collect-card) {
    display: flex; flex-direction: column; gap: 10px;
    border: none; border-radius: 2px; box-shadow: none;
    background: transparent; padding: 0; cursor: pointer;
    text-align: left; color: var(--text-primary);
    transition: transform 180ms ease;
  }
  :global(.ui-card.collect-card:hover) { transform: translateY(-2px); }
  :global(.ui-card.collect-card:active) { opacity: 0.85; }

  .collect-card-img {
    position: relative; width: 100%; aspect-ratio: 3/4;
    border: 0; border-radius: 2px; overflow: hidden;
    background: var(--bg-elev);
  }
  .collect-card-img img {
    width: 100%; height: 100%; object-fit: cover; display: block;
  }
  .collect-card-placeholder {
    width: 100%; height: 100%;
    display: grid; place-items: center; color: var(--text-muted);
    background: var(--bg-elev);
  }
  .collect-card-type {
    position: absolute; bottom: 6px; left: 6px;
    padding: 2px 6px; border-radius: 2px;
    background: rgba(11, 11, 12, 0.78);
    color: var(--text-primary); font-size: 10.5px; font-weight: 500;
  }
  .collect-card-type[data-type="4"] { color: var(--v2-color-success, #4ade80); }
  .collect-card-type[data-type="5"] { color: var(--text-muted); }
  .collect-card-meta { padding: 0; display: flex; flex-direction: column; gap: 3px; }
  .collect-card-name {
    font-size: 13px; font-weight: 500; line-height: 1.4;
    overflow: hidden; text-overflow: ellipsis;
    display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical;
  }
  .collect-card-source { font-size: 11px; color: var(--text-muted); }

  /* 历史 */
  .history-toolbar {
    display: flex; align-items: center; justify-content: space-between;
    padding: 12px 0 10px;
    border-bottom: 1px solid var(--border);
  }
  .history-count { font-size: 12px; color: var(--text-muted); font-weight: 400; }
  :global(.ui-button.clear-btn) {
    display: inline-flex; align-items: center; gap: 5px;
    padding: 5px 10px; border: 1px solid var(--border); border-radius: 2px;
    background: transparent; color: var(--text-secondary); font-size: 12px; cursor: pointer;
    transition: border-color 140ms ease, color 140ms ease;
  }
  :global(.ui-button.clear-btn:hover) { border-color: rgba(248,113,113,0.45); color: #f87171; background: transparent; }

  .history-list { display: flex; flex-direction: column; gap: 0; }
  .history-row {
    display: flex; align-items: center; gap: 14px;
    padding: 12px 6px; border: 0; border-bottom: 1px solid var(--border); border-radius: 0;
    background: transparent; cursor: pointer;
    transition: background 140ms ease; color: var(--text-primary);
  }
  .history-row:hover { background: var(--bg-elev); }
  .history-thumb {
    width: 44px; height: 60px; border-radius: 2px; overflow: hidden;
    flex-shrink: 0; background: var(--bg-elev);
  }
  .history-thumb img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .history-thumb-placeholder {
    width: 100%; height: 100%; display: grid; place-items: center; color: var(--text-muted);
  }
  .history-info { flex: 1; display: flex; flex-direction: column; gap: 3px; min-width: 0; }
  .history-name { font-size: 14px; font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .history-meta { font-size: 12px; color: var(--text-secondary); font-weight: 400; }
  .history-sub { font-size: 11px; color: var(--text-muted); }

  :global(.ui-button.remove-btn) {
    flex-shrink: 0; width: 28px; height: 28px;
    display: grid; place-items: center;
    border: 1px solid transparent; border-radius: 2px;
    background: transparent; color: var(--text-muted); cursor: pointer;
    transition: color 140ms ease, border-color 140ms ease;
  }
  :global(.ui-button.remove-btn:hover) { border-color: rgba(248,113,113,0.4); color: #f87171; background: transparent; }

  /* 统计页 */
  .stats-page { display: flex; flex-direction: column; gap: 24px; padding: 16px 0; }
  .stats-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 32px; }
  :global(.ui-card.stats-block) {
    display: flex; flex-direction: column; gap: 12px;
    border: 0; border-top: 1px solid var(--border); border-radius: 0;
    background: transparent; box-shadow: none; padding: 16px 0 0;
  }
  .stats-block-title {
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: 15px; font-weight: 500; color: var(--text-primary);
    padding-bottom: 8px; border-bottom: 1px solid var(--border);
  }
  .stats-items { display: flex; flex-direction: column; gap: 8px; }
  .stats-row { display: flex; align-items: center; justify-content: space-between; }
  .stats-label { font-size: 13px; color: var(--text-muted); }
  .stats-val { font-size: 14px; font-weight: 550; font-variant-numeric: tabular-nums; color: var(--text-primary); }
  .stats-val.accent { color: var(--accent); }
  .stats-val.green { color: var(--v2-color-success, #4ade80); }
  .stats-val.muted { color: var(--text-muted); }

  .stats-bar-wrap {
    display: flex; height: 4px; border-radius: 1px; overflow: hidden;
    background: var(--bg-elev);
  }
  .stats-bar { min-width: 2px; transition: flex 240ms ease; }
  .stats-bar.watching { background: var(--accent); }
  .stats-bar.planned { background: var(--v2-color-info, #60a5fa); }
  .stats-bar.onhold { background: var(--v2-color-warning, #fbbf24); }
  .stats-bar.watched { background: var(--v2-color-success, #4ade80); }
  .stats-bar.dropped { background: var(--border-hover); }

  /* ── Search results ────────────────────────────────────────── */
  .source-status-bar {
    display: flex; align-items: center; flex-wrap: wrap; gap: .6rem; margin-bottom: 1rem;
    font: 400 .78rem/1.3 var(--v2-font-body, var(--font-ui)); color: var(--text-secondary);
  }
  .source-status-ok { color: var(--v2-color-success, #4ade80); }
  .source-status-empty { color: var(--text-muted); }
  .source-status-error {
    background: none; border: 0; padding: 0; font: inherit; cursor: pointer; color: var(--v2-color-danger, #f87171);
  }
  .cover-fail-note { color: var(--v2-color-warning, #fbbf24); }
  .source-failure-list {
    margin: -.25rem 0 1rem; padding: .6rem .85rem; list-style: none;
    border: 1px solid var(--border); border-left: 2px solid var(--v2-color-danger, #f87171);
    border-radius: 2px; background: var(--bg-elev);
  }
  .source-failure-list li { display: flex; gap: .6rem; padding: .2rem 0; font: 400 .75rem/1.4 var(--v2-font-body, var(--font-ui)); }
  .failure-source { color: var(--v2-color-danger, #f87171); flex-shrink: 0; }
  .failure-reason { color: var(--text-secondary); word-break: break-all; }
  .search-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 24px 16px; }
  .search-grid :global(.v2-media-card) { border: 0; border-radius: 2px; background: transparent; box-shadow: none; padding: 0; }
  .search-grid :global(.v2-media-card__media) { border: 0; border-radius: 2px; background: var(--bg-elev); transition: transform 180ms ease; }
  .search-grid :global(.v2-media-card:hover .v2-media-card__media) { transform: translateY(-2px); }
  .search-grid :global(.v2-media-card__media img) { animation: search-cover-fade 0.4s ease-out both; }
  .search-grid :global(.v2-media-card__copy) { padding: 10px 0 0; }
  @keyframes search-cover-fade { from { opacity: 0; } to { opacity: 1; } }
  .search-more { display: flex; justify-content: center; margin-top: 24px; }
  @media (prefers-reduced-motion: reduce) {
    .search-grid :global(.v2-media-card__media),
    .search-grid :global(.v2-media-card__media img) { animation: none; transition: none; }
    .search-grid :global(.v2-media-card:hover .v2-media-card__media) { transform: none; }
  }
  :global([data-motion="reduce"]) .search-grid :global(.v2-media-card__media),
  :global([data-motion="reduce"]) .search-grid :global(.v2-media-card__media img) { animation: none; transition: none; }
  :global([data-motion="reduce"]) .search-grid :global(.v2-media-card:hover .v2-media-card__media) { transform: none; }
  :global(.ui-button.result-row) {
    display: flex; align-items: center; gap: 10px;
    padding: 10px 12px; border: 0; border-bottom: 1px solid var(--border); border-radius: 0;
    background: transparent; cursor: pointer;
    transition: background 140ms ease; text-align: left; width: 100%; color: var(--text-primary);
  }
  :global(.ui-button.result-row:hover) { background: var(--bg-elev); }

  /* ── Rules / Catalog ──────────────────────────────────────── */
  .rules-section { display: flex; flex-direction: column; gap: 32px; }

  .catalog-area { display: flex; flex-direction: column; gap: 14px; }
  .catalog-header { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; padding-bottom: 12px; border-bottom: 1px solid var(--border); }
  .catalog-actions { display: flex; gap: 8px; flex-shrink: 0; }

  .catalog-error {
    display: flex; align-items: center; gap: 8px;
    padding: 10px 12px; border-radius: 2px;
    background: var(--bg-elev); border: 1px solid var(--border); border-left: 2px solid var(--v2-color-danger, #f87171);
    color: var(--v2-color-danger, #f87171); font-size: 12.5px;
  }

  .catalog-grid { display: flex; flex-direction: column; gap: 0; }
  .catalog-item {
    display: flex; align-items: center; gap: 14px;
    padding: 12px 4px; border: 0; border-bottom: 1px solid var(--border); border-radius: 0;
    background: transparent; transition: background 140ms ease;
  }
  .catalog-item:hover { background: var(--bg-elev); }
  .catalog-item.installed { border-bottom-color: var(--border); }
  .catalog-item-info { flex: 1; display: flex; flex-direction: column; gap: 3px; min-width: 0; }
  .catalog-name { font-size: 13.5px; font-weight: 500; color: var(--text-primary); }
  .catalog-meta {
    font-size: 11.5px; color: var(--text-muted);
    display: flex; align-items: center; gap: 6px; flex-wrap: wrap;
  }
  .catalog-badge {
    font-size: 10.5px; padding: 1px 5px; border-radius: 2px;
    border: 1px solid var(--border);
    background: transparent; color: var(--text-muted);
  }
  .catalog-badge.warn { border-color: rgba(251,191,36,0.35); color: var(--v2-color-warning, #fbbf24); }

  .catalog-status {
    font-size: 12px; color: var(--text-muted); flex-shrink: 0; padding: 0 4px;
  }
  .catalog-status.installing { color: var(--accent); font-weight: 500; }
  .installed-badge { color: var(--v2-color-success, #4ade80); font-weight: 500; }
  :global(.ui-empty.catalog-empty) { text-align: center; color: var(--text-muted); font-size: 13px; padding: 24px 0; }

  .manual-import {
    border: 0; border-top: 1px solid var(--border); border-bottom: 1px solid var(--border); border-radius: 0;
    background: transparent;
  }
  .manual-summary {
    padding: 12px 0; cursor: pointer; font-size: 13.5px;
    color: var(--text-secondary); font-weight: 500;
  }
  .manual-summary:hover { color: var(--text-primary); }
  .import-area { display: flex; flex-direction: column; gap: 10px; padding: 0 0 16px; }
  .import-title {
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: 18px; font-weight: 500; margin: 0; color: var(--text-primary);
  }
  .import-desc { font-size: 13px; color: var(--text-muted); margin: 4px 0 0; }
  .import-textarea {
    width: 100%; padding: 10px 12px; border: 1px solid var(--border); border-radius: 2px;
    background: var(--bg-elev); color: var(--text-primary);
    font-family: var(--v2-font-mono, var(--font-mono)); font-size: 12px; resize: vertical;
    outline: none; line-height: 1.5;
  }
  .import-textarea:focus { border-color: var(--text-primary); }
  .import-actions { display: flex; align-items: center; gap: 12px; }
  .import-msg { font-size: 12.5px; color: var(--text-secondary); }
  .import-msg.error { color: var(--v2-color-danger, #f87171); }

  .rules-list { display: flex; flex-direction: column; gap: 0; }
  .rules-title {
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: 16px; font-weight: 500; margin: 0 0 10px; padding-bottom: 8px;
    border-bottom: 1px solid var(--border); color: var(--text-primary);
  }
  .rule-row {
    display: flex; align-items: center; gap: 12px;
    padding: 12px 4px; border: 0; border-bottom: 1px solid var(--border); border-radius: 0;
    background: transparent;
  }
  .rule-info { flex: 1; display: flex; flex-direction: column; gap: 3px; min-width: 0; }
  .rule-name { font-size: 13.5px; font-weight: 500; color: var(--text-primary); }
  .rule-meta {
    font-size: 11.5px; color: var(--text-muted);
    overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
  }
  .rule-health { color: var(--v2-color-success, #4ade80); }
  .rule-health.unhealthy { color: var(--v2-color-danger, #f87171); }
  .kazumi-sync-banner {
    display: flex; align-items: center; justify-content: space-between; gap: 10px;
    padding: 9px 12px; border: 1px solid color-mix(in srgb, var(--accent) 35%, var(--border));
    border-radius: 4px; background: color-mix(in srgb, var(--accent) 10%, var(--bg-elev));
    color: var(--text-primary); font-size: 12.5px;
  }
  .kazumi-sync-banner.error { border-color: rgba(248, 113, 113, 0.45); background: rgba(248, 113, 113, 0.1); }
  .kazumi-sync-banner button { border: 0; background: transparent; color: var(--text-muted); cursor: pointer; }
  .rules-filter-bar { display: flex; align-items: center; justify-content: space-between; gap: 12px; flex-wrap: wrap; }
  .rules-search-field {
    display: flex; align-items: center; gap: 7px; min-width: 210px; flex: 1 1 240px; max-width: 360px;
    padding: 0 10px; border: 1px solid var(--border); border-radius: 4px; background: var(--bg-elev);
    color: var(--text-muted);
  }
  .rules-search-field input { width: 100%; height: 32px; border: 0; outline: 0; background: transparent; color: var(--text-primary); font: inherit; font-size: 12.5px; }
  .rules-filter-pills { display: flex; flex-wrap: wrap; gap: 6px; }
  .rules-filter-pills button {
    padding: 4px 10px; border: 1px solid var(--border); border-radius: 999px;
    background: transparent; color: var(--text-secondary); font-size: 11.5px; cursor: pointer;
  }
  .rules-filter-pills button.active {
    border-color: var(--accent, #e8557f);
    background: color-mix(in srgb, var(--accent, #e8557f) 16%, transparent);
    color: var(--text-primary);
  }
  .rule-badge--api { border-color: color-mix(in srgb, var(--accent) 45%, transparent); color: var(--accent); }
  .rule-row-actions { display: flex; align-items: center; gap: 6px; flex-shrink: 0; flex-wrap: wrap; }
  .rule-probe-badge {
    padding: 2px 7px; border-radius: 999px; font: 600 11px/1.3 var(--font-mono, monospace);
    border: 1px solid var(--border); color: var(--text-secondary);
  }
  .rule-probe-badge.is-ok { border-color: rgba(74, 222, 128, 0.45); color: #4ade80; }
  .rule-probe-badge.is-captcha { border-color: rgba(250, 204, 21, 0.45); color: #facc15; }
  .rule-probe-badge.is-error { border-color: rgba(248, 113, 113, 0.45); color: #f87171; }
  .rule-badge {
    display: inline-block; padding: 1px 5px; border-radius: 2px;
    border: 1px solid var(--border);
    background: transparent; font-size: 10.5px; margin-left: 5px;
  }
  :global(.ui-button.remove-rule) {
    flex-shrink: 0; width: 32px; height: 32px;
    display: grid; place-items: center;
    border: 1px solid transparent; border-radius: 2px;
    background: transparent; color: var(--text-muted); cursor: pointer;
    transition: color 140ms ease, border-color 140ms ease;
  }
  :global(.ui-button.remove-rule:hover) { border-color: rgba(248,113,113,0.4); color: #f87171; background: transparent; }

  /* ── Empty & loading ──────────────────────────────────────── */
  :global(.ui-empty.content-empty) {
    flex: 1; display: flex; flex-direction: column;
    align-items: center; justify-content: center;
    gap: 10px; color: var(--text-muted); padding: 60px 0; text-align: center;
  }
  :global(.ui-empty.content-empty) h3 { margin: 0; font-size: 16px; font-weight: 500; color: var(--text-primary); }
  :global(.ui-empty.content-empty) p { margin: 0; font-size: 13px; max-width: 400px; }
  .content-loading {
    flex: 1; display: flex; flex-direction: column;
    align-items: center; justify-content: center;
    gap: 12px; color: var(--text-muted); padding: 60px 0;
  }
  .spinner {
    width: 24px; height: 24px;
    border: 1.5px solid var(--border);
    border-top-color: var(--text-primary);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin { to { transform: rotate(360deg); } }

  .overlays { position: absolute; inset: 0; z-index: 20; pointer-events: all; }
  .provider-v2-overlay { position: absolute; inset: 0; z-index: 40; }

  @media (prefers-reduced-motion: reduce) {
    .tab-btn, .provider-v2-entry, .search-wrap, .rule-select, .editorial-search-submit,
    .weekday-tab, .following-row, .history-row, .stats-bar, .catalog-item { transition: none; }
    .spinner { animation: none; }
    :global(.ui-card.cover-card), :global(.ui-card.collect-card),
    :global(.ui-button.clear-btn), :global(.ui-button.remove-btn),
    :global(.ui-button.result-row), :global(.ui-button.remove-rule) { transition: none; }
    :global(.ui-card.cover-card:hover), :global(.ui-card.collect-card:hover) { transform: none; }
  }
  :global([data-motion="reduce"]) .tab-btn,
  :global([data-motion="reduce"]) .provider-v2-entry,
  :global([data-motion="reduce"]) .search-wrap,
  :global([data-motion="reduce"]) .rule-select,
  :global([data-motion="reduce"]) .editorial-search-submit,
  :global([data-motion="reduce"]) .weekday-tab,
  :global([data-motion="reduce"]) .following-row,
  :global([data-motion="reduce"]) .history-row,
  :global([data-motion="reduce"]) .stats-bar,
  :global([data-motion="reduce"]) .catalog-item,
  :global([data-motion="reduce"] .ui-card.cover-card),
  :global([data-motion="reduce"] .ui-card.collect-card),
  :global([data-motion="reduce"] .ui-button.clear-btn),
  :global([data-motion="reduce"] .ui-button.remove-btn),
  :global([data-motion="reduce"] .ui-button.result-row),
  :global([data-motion="reduce"] .ui-button.remove-rule) { transition: none; }
  :global([data-motion="reduce"] .ui-card.cover-card:hover),
  :global([data-motion="reduce"] .ui-card.collect-card:hover) { transform: none; }
  :global([data-motion="reduce"]) .spinner { animation: none; }

  .recommendation-notice {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    margin: 1rem clamp(1.25rem, 3vw, 2.5rem) 0;
    padding: .75rem 1rem;
    border: 1px solid var(--border);
    border-radius: 2px;
    background: var(--bg-elev);
    color: var(--text-secondary);
    font-size: .8125rem;
  }
  .recommendation-notice button {
    flex: 0 0 auto;
    min-height: 2rem;
    padding: 0 .85rem;
    border: 1px solid var(--border-hover);
    border-radius: 2px;
    background: transparent;
    color: var(--text-primary);
    cursor: pointer;
  }
</style>
