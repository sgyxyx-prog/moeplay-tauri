<script lang="ts">
  import { onMount, tick, type Component } from "svelte";
  import StorageNotice from "../features/reading-history/StorageNotice.svelte";
  import { providerResume } from "../features/reading-history/resume.svelte";
  import type { ViewState } from "./ui-v2";
  import {
    comicStore,
    ORDINARY_SOURCE_OPTIONS,
    SORT_OPTIONS,
    type ComicChapter,
    type ComicSummary,
    type OrdinaryComicSource,
    type OrdinarySourceKey,
    type ReadRecord,
  } from "../stores/comic.svelte";
  import { focusComicRovingItem, nextComicRovingIndex } from "./comic/a11y";
  import ComicCard from "./comic/ComicCard.svelte";
  import ComicDetail from "./comic/ComicDetail.svelte";
  import ProviderV2Page from "./comic/provider-v2/ProviderV2Page.svelte";
  import Icon from "./Icon.svelte";
  import { Button, Input, Tag } from "./ui";
  import { AsyncSection, ContentGrid, Drawer, FilterBar, MediaRow, PageHeader, PageShell } from "./ui-v2";
  import { platformStore } from "../platform/runtime.svelte";
  import { navigateTo } from "../stores/router.svelte";
  import HandheldMediaShell from "../features/handheld/HandheldMediaShell.svelte";

  type PageMode = "normal" | "breeze" | "provider-v2" | "picacg";
  type PicacgTab = "explore" | "ranking" | "random" | "favorites" | "history";

  let pageMode = $state<PageMode>("normal");
  // Dynamic component instance: the lazy-loaded Breeze page exposes handleBack().
  let breezePage = $state<any>();
  let BreezePageComponent = $state<Component<{ onclose: () => void }> | null>(null);
  $effect(() => { if (providerResume.request) pageMode = "provider-v2"; });
  let searchInput = $state("");
  let adultOpen = $state(false);
  let adultTrigger = $state<HTMLElement>();
  let adultEmail = $state(comicStore.savedEmail);
  let adultPassword = $state("");
  let adultLoginError = $state("");
  let adultBusy = $state(false);
  let picacgSearchInput = $state("");
  let punchingIn = $state(false);
  let detailReturnFocus = $state<HTMLElement | null>(null);
  let chapterReturnFocusKey = $state<string>();
  let comicReaderPromise = $state<Promise<typeof import("./comic/ComicReader.svelte")> | null>(null);
  $effect(() => {
    if (comicStore.view === "reader" && !comicReaderPromise) {
      comicReaderPromise = import("./comic/ComicReader.svelte");
    }
  });
  let sourceTabRefs = $state<Array<HTMLButtonElement | null>>([]);
  let picacgTabRefs = $state<Array<HTMLButtonElement | null>>([]);

  async function openBreeze() {
    pageMode = "breeze";
    if (BreezePageComponent) return;
    const module = await import("./comic/BreezePage.svelte");
    BreezePageComponent = module.default;
  }

  const sourceOptions = ORDINARY_SOURCE_OPTIONS;
  const picacgTabs: Array<{ value: PicacgTab; label: string }> = [
    { value: "explore", label: "探索" },
    { value: "ranking", label: "排行榜" },
    { value: "random", label: "随机" },
    { value: "favorites", label: "收藏" },
    { value: "history", label: "历史" },
  ];

  const activeSourceLabel = $derived(
    sourceOptions.find((source) => source.value === comicStore.ordinarySource)?.label ?? "自动",
  );

  const ordinaryResultCount = $derived(
    comicStore.ordinarySourceSections.reduce((total, section) => total + section.docs.length, 0),
  );

  const ordinaryState = $derived.by<ViewState>(() => {
    if (comicStore.mangaDexLoading && ordinaryResultCount === 0) return "loading";
    if (comicStore.mangaDexLoading && ordinaryResultCount > 0) return "refreshing";
    if (comicStore.mangaDexError && ordinaryResultCount > 0) return "partial";
    if (comicStore.mangaDexError) return "error";
    if (comicStore.ordinaryKeyword && ordinaryResultCount === 0) return "no-results";
    return "ready";
  });

  const picacgItems = $derived.by<ComicSummary[]>(() => {
    if (comicStore.searchKeyword) return comicStore.searchResults;
    if (comicStore.activeTab === "ranking") return comicStore.ranking;
    if (comicStore.activeTab === "random") return comicStore.randomList;
    if (comicStore.activeTab === "favorites") return comicStore.favorites;
    return comicStore.comicList;
  });

  const picacgState = $derived.by<ViewState>(() => {
    if (comicStore.error && picacgItems.length > 0) return "partial";
    if (comicStore.error) return "error";
    if (comicStore.loading && picacgItems.length === 0) return "loading";
    if (comicStore.loading && picacgItems.length > 0) return "refreshing";
    if (comicStore.searchKeyword && picacgItems.length === 0) return "no-results";
    if (comicStore.activeTab === "history") return comicStore.readHistory.length > 0 ? "ready" : "empty";
    return picacgItems.length > 0 ? "ready" : "empty";
  });

  async function searchOrdinary(value = searchInput) {
    const keyword = value.trim();
    if (!keyword) return;
    searchInput = keyword;
    await comicStore.searchOrdinary(keyword);
  }

  async function selectOrdinarySource(source: OrdinaryComicSource, index?: number) {
    if (comicStore.ordinarySource !== source) {
      comicStore.setOrdinarySource(source);
      if (searchInput.trim()) await searchOrdinary(searchInput);
    }
    if (index != null) focusComicRovingItem(sourceTabRefs, index);
  }

  async function loginPicacg(event: Event) {
    event.preventDefault();
    if (!adultEmail || !adultPassword) {
      adultLoginError = "请填写账号和密码";
      return;
    }
    adultLoginError = "";
    adultBusy = true;
    try {
      await comicStore.login(adultEmail, adultPassword);
      await comicStore.loadProfile();
      await comicStore.loadCategories();
      adultOpen = false;
      pageMode = "picacg";
    } catch {
      adultLoginError = comicStore.error ?? "登录失败";
    } finally {
      adultBusy = false;
    }
  }

  async function handlePicacgSearch() {
    const keyword = picacgSearchInput.trim();
    if (!keyword) return;
    await comicStore.search(keyword);
  }

  function clearPicacgSearch() {
    picacgSearchInput = "";
    comicStore.searchKeyword = "";
    comicStore.setTab("explore");
  }

  async function enterPicacg() {
    adultOpen = false;
    pageMode = "picacg";
    if (comicStore.isLoggedIn) {
      await comicStore.loadProfile();
      await comicStore.loadCategories();
    }
  }

  function leavePicacg() {
    pageMode = "normal";
    adultOpen = false;
  }

  async function handlePunchIn() {
    punchingIn = true;
    await comicStore.punchIn();
    punchingIn = false;
  }

  function fmtDate(timestamp: number) {
    const date = new Date(timestamp);
    return new Intl.DateTimeFormat("zh-CN", { month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit" }).format(date);
  }

  const recentById = $derived.by(() => new Map(comicStore.readHistory.map((record) => [record.id, record])));
  function progressOf(comicId: string): string | undefined {
    const record = recentById.get(comicId);
    return record ? `读到 第 ${record.last_order} 话` : undefined;
  }

  function rememberTrigger(event?: MouseEvent): HTMLElement | null {
    return event?.currentTarget instanceof HTMLElement
      ? event.currentTarget
      : document.activeElement instanceof HTMLElement
        ? document.activeElement
        : null;
  }

  async function openOrdinaryComic(comic: ComicSummary, event: MouseEvent) {
    detailReturnFocus = rememberTrigger(event);
    await comicStore.openOrdinaryComic(comic.id);
  }

  async function openPicacgComic(comic: ComicSummary, event: MouseEvent) {
    detailReturnFocus = rememberTrigger(event);
    await comicStore.openComic(comic.id);
  }

  async function resumeHistory(record: ReadRecord, event: MouseEvent) {
    detailReturnFocus = rememberTrigger(event);
    await comicStore.resumeHistory(record);
  }

  async function openChapter(chapter: ComicChapter, event: MouseEvent) {
    const target = event.currentTarget as HTMLElement;
    chapterReturnFocusKey = target.dataset.chapterFocusKey ?? `${comicStore.currentComic?.id ?? "comic"}:${chapter.order}`;
    await comicStore.openChapter(chapter.order, chapter.title);
  }

  function closeDetail() {
    comicStore.closeComic();
    queueMicrotask(() => detailReturnFocus?.focus({ preventScroll: true }));
  }

  async function closeReader() {
    comicStore.closeReader();
    await tick();
    if (!chapterReturnFocusKey) return;
    document.querySelector<HTMLElement>(`[data-chapter-focus-key="${CSS.escape(chapterReturnFocusKey)}"]`)?.focus({ preventScroll: true });
  }

  function closeComicSurface() {
    if (comicStore.view === "reader") void closeReader();
    else if (comicStore.view === "detail") closeDetail();
    else if (pageMode === "picacg") leavePicacg();
    else if (pageMode === "breeze") {
      if (!breezePage?.handleBack()) pageMode = "normal";
    }
    else if (pageMode === "provider-v2") pageMode = "normal";
    else navigateTo("home");
  }

  function handleSourceTabKeydown(event: KeyboardEvent, index: number) {
    const next = nextComicRovingIndex(event.key, index, sourceOptions.length);
    if (next == null) return;
    event.preventDefault();
    void selectOrdinarySource(sourceOptions[next].value, next);
  }

  function activatePicacgTab(tab: PicacgTab, index?: number) {
    comicStore.setTab(tab);
    if (index != null) focusComicRovingItem(picacgTabRefs, index);
  }

  function handlePicacgTabKeydown(event: KeyboardEvent, index: number) {
    const next = nextComicRovingIndex(event.key, index, picacgTabs.length);
    if (next == null) return;
    event.preventDefault();
    activatePicacgTab(picacgTabs[next].value, next);
  }

  function retryPicacg() {
    comicStore.clearError();
    if (comicStore.searchKeyword) void comicStore.search(comicStore.searchKeyword);
    else comicStore.setTab(comicStore.activeTab);
  }

  onMount(() => {
    void comicStore.rehydrate().then(() => {
      if (comicStore.isLoggedIn) void comicStore.loadProfile();
    });
  });
</script>
<StorageNotice />

{#snippet comicPageContent()}
<section class="comic-page" data-testid="comic-page">
  {#if pageMode === "provider-v2"}
    <ProviderV2Page onlegacy={() => pageMode = "normal"} />
  {:else if pageMode === "breeze"}
    {#if BreezePageComponent}
      <BreezePageComponent bind:this={breezePage} onclose={() => pageMode = "normal"} />
    {:else}
      <div class="breeze-loading" role="status">正在加载 Breeze 插件…</div>
    {/if}
  {:else if pageMode === "normal"}
    <PageShell as="div" width="full" ariaLabel="漫画" class="comic-v2-shell" labelledBy="comic-page-title">
      <div class="comic-page-frame">
      {#snippet normalActions()}
        <Button variant="secondary" size="sm" press={() => void openBreeze()}><Icon name="download" size={15} />Breeze 插件</Button>
        <Button variant="secondary" size="sm" press={() => (pageMode = "provider-v2")}><Icon name="layers" size={15} />Provider v2</Button>
        <button bind:this={adultTrigger} class="adult-button" type="button" aria-expanded={adultOpen} aria-controls="comic-adult-drawer" onclick={() => (adultOpen = true)}>
          <Icon name="shield" size={15} />18+
        </button>
      {/snippet}

      <PageHeader
        id="comic-page-title"
        title="漫画"
        description="聚合公开源，并支持 PicACG 与本地漫画。"
        actions={normalActions}
      />

      {#snippet ordinaryControls()}
        <form class="comic-search" aria-label="搜索普通漫画" onsubmit={(event) => { event.preventDefault(); void searchOrdinary(); }}>
          <label class="search-field">
            <Icon name="search" size={16} />
            <input type="search" bind:value={searchInput} placeholder="搜索普通漫画..." data-search-scope="comic" data-gamepad-nav-right="#comic-source-tab-auto" aria-label="搜索普通漫画" />
            {#if searchInput}<button type="button" class="search-clear" aria-label="清空普通漫画关键词" onclick={() => (searchInput = "")}><Icon name="x" size={13} /></button>{/if}
          </label>
          <Button type="submit" variant="primary" disabled={!searchInput.trim()} loading={comicStore.mangaDexLoading}>搜索</Button>
        </form>

        <div class="source-tabs" role="tablist" aria-label="普通漫画源">
          {#each sourceOptions as source, index (source.value)}
            <button
              bind:this={sourceTabRefs[index]}
              type="button"
              role="tab"
              id={`comic-source-tab-${source.value}`}
              aria-selected={comicStore.ordinarySource === source.value}
              aria-controls="comic-ordinary-results"
              tabindex={comicStore.ordinarySource === source.value ? 0 : -1}
              class:active={comicStore.ordinarySource === source.value}
              disabled={comicStore.mangaDexLoading}
              onclick={() => void selectOrdinarySource(source.value, index)}
              onkeydown={(event) => handleSourceTabKeydown(event, index)}
            >
              <strong>{source.label}</strong><span>{source.hint}</span>
            </button>
          {/each}
        </div>
      {/snippet}

      <FilterBar
        controls={ordinaryControls}
        label="普通漫画搜索和来源"
        activeCount={(searchInput.trim() ? 1 : 0) + (comicStore.ordinarySource === "auto" ? 0 : 1)}
        onClear={() => { searchInput = ""; comicStore.setOrdinarySource("auto"); }}
        busy={comicStore.mangaDexLoading}
        class="comic-filter-bar"
      />

      <div id="comic-ordinary-results" role="tabpanel" aria-labelledby={`comic-source-tab-${comicStore.ordinarySource}`} class:hidden-under-overlay={comicStore.view !== "home"}>
        <AsyncSection
          title={comicStore.ordinaryKeyword ? `搜索：“${comicStore.ordinaryKeyword}”` : "发现漫画"}
          description={`当前来源：${activeSourceLabel}。自动模式会并行搜索，单个来源失败不会隐藏其他结果。`}
          state={ordinaryState}
          preserveContent={ordinaryResultCount > 0}
          details={comicStore.mangaDexError || undefined}
          primaryAction={comicStore.mangaDexError && searchInput.trim() ? { label: "重新搜索", onSelect: () => void searchOrdinary() } : undefined}
          loadingDelayMs={0}
          class="ordinary-results-section"
        >
          {#if comicStore.ordinarySourceSections.length > 0}
            <div class="ordinary-source-results">
              {#each comicStore.ordinarySourceSections as section (section.source)}
                <AsyncSection
                  title={section.label}
                  description={`${section.docs.length} 条结果`}
                  state={section.loading && section.docs.length === 0 ? "loading" : section.loading ? "refreshing" : section.error && section.docs.length > 0 ? "partial" : section.error ? "error" : section.docs.length > 0 ? "ready" : "no-results"}
                  details={section.error || undefined}
                  preserveContent={section.docs.length > 0}
                  primaryAction={section.error ? { label: "重试此来源", onSelect: () => void comicStore.retryOrdinarySource(section.source as OrdinarySourceKey) } : undefined}
                  loadingDelayMs={0}
                  headingLevel={3}
                  compact
                  class="ordinary-source-section"
                >
                  <ContentGrid minItemWidth="9.5rem" gap="md" label={`${section.label} 搜索结果`} busy={section.loading}>
                    {#each section.docs as comic (comic.id)}
                      <ComicCard comic={comic} focusKey={`ordinary:${section.source}:${comic.id}`} progress={progressOf(comic.id)} onclick={(event) => void openOrdinaryComic(comic, event)} />
                    {/each}
                  </ContentGrid>
                </AsyncSection>
              {/each}
            </div>
          {:else if ordinaryState === "ready"}
            <div class="ordinary-home">
              {#if comicStore.readHistory.length > 0}
                <section class="ordinary-continue" aria-labelledby="ordinary-continue-title">
                  <header class="ordinary-continue-head">
                    <div><h2 id="ordinary-continue-title">继续阅读</h2></div>
                    <p>已读 {comicStore.readHistory.length} 本 · 直接从上次的章节续读</p>
                  </header>
                  <div class="ordinary-continue-track">
                    {#each comicStore.readHistory.slice(0, 8) as record (record.id)}
                      <button class="ordinary-continue-card" type="button" onclick={(event) => void resumeHistory(record, event)}>
                        <span class="ordinary-continue-art">
                          {#if record.thumb_url}<img src={record.thumb_url} alt={record.title} loading="lazy" decoding="async" />{:else}<span class="ordinary-continue-empty">{record.title.slice(0, 1)}</span>{/if}
                          <span class="ordinary-continue-badge">第 {record.last_order} 话</span>
                        </span>
                        <span class="ordinary-continue-name"><strong>{record.title}</strong><small>{record.last_title || "继续阅读"} · {fmtDate(record.ts)}</small></span>
                      </button>
                    {/each}
                  </div>
                </section>
              {/if}
              <section class="ordinary-lead">
                <div><h2>搜索漫画，直接阅读</h2><p>支持 MangaDex、包子漫画、DM5 与 1kkk，多源结果分段显示。</p></div>
                <div class="quick-searches" aria-label="热门搜索">
                  {#each ["海贼王", "葬送的芙莉莲", "迷宫饭", "电锯人"] as keyword}
                    <Button variant="ghost" size="sm" press={() => void searchOrdinary(keyword)}>{keyword}</Button>
                  {/each}
                </div>
              </section>
              <section class="ordinary-side" aria-label="漫画阅读摘要">
                <div class="source-register">
                  <strong>4 个公开来源 · 自动镜像容灾</strong>
                  <small>MangaDex API · 包子漫画多镜像 · DM5 · 1kkk 并行检索</small>
                  <div class="source-status-dots" aria-hidden="true">
                    <span class="status-pill"><i class="dot-ok"></i>MangaDex</span>
                    <span class="status-pill"><i class="dot-ok"></i>包子镜像</span>
                    <span class="status-pill"><i class="dot-ok"></i>DM5</span>
                    <span class="status-pill"><i class="dot-ok"></i>1kkk</span>
                  </div>
                </div>
                <div class="reading-count"><strong>{comicStore.readHistory.length ? `已读 ${comicStore.readHistory.length} 本` : "阅读记录尚未建立"}</strong><small>{comicStore.readHistory.length ? "最近打开的作品见上方「继续阅读」。" : "打开任意章节后自动记录。"}</small></div>
              </section>
              <section class="breeze-promo-banner" aria-label="Breeze 漫画插件源">
                <div class="breeze-promo-copy">
                  <span class="breeze-promo-kicker">BREEZE // PLUGIN ENGINE</span>
                  <strong>Breeze 插件源 · 社区漫画扩展</strong>
                  <small>支持多源并行搜索、条漫 / 单页 / 双页暗房阅读器、本地书架与精确页码续读。</small>
                </div>
                <Button variant="primary" size="sm" press={() => void openBreeze()}>
                  <Icon name="layers" size={14} />进入 Breeze 漫画源
                </Button>
              </section>
            </div>
          {/if}
        </AsyncSection>
      </div>
      </div>
    </PageShell>

    <Drawer
      id="comic-adult-drawer"
      open={adultOpen}
      title="PicACG 18+"
      description="成人内容入口与普通漫画搜索隔离。"
      side="right"
      size="sm"
      onClose={() => (adultOpen = false)}
      returnFocus={() => adultTrigger}
      initialFocus={comicStore.isLoggedIn ? ".enter-picacg" : "input"}
    >
      {#if !comicStore.isLoggedIn}
        <form class="adult-form" onsubmit={loginPicacg}>
          <label><span>邮箱 / 用户名</span><Input type="text" bind:value={adultEmail} placeholder="邮箱或用户名" autocomplete="username" disabled={adultBusy} /></label>
          <label><span>密码</span><Input type="password" bind:value={adultPassword} placeholder="••••••••" autocomplete="current-password" disabled={adultBusy} /></label>
          {#if adultLoginError}<p class="form-error" role="alert">{adultLoginError}</p>{/if}
          <Button type="submit" fullWidth loading={adultBusy}>登录 PicACG</Button>
        </form>
      {:else}
        <div class="adult-profile">
          <Tag variant="muted" size="md">Lv.{comicStore.profile?.level ?? "-"} · {comicStore.profile?.name ?? "PicACG"}</Tag>
          <p>进入后会切换到独立 PicACG 漫画视图，不影响普通漫画搜索。</p>
          <Button class="enter-picacg" variant="primary" fullWidth press={enterPicacg}>进入 PicACG</Button>
          <Button variant="quiet" fullWidth press={() => comicStore.logout()}>退出登录</Button>
        </div>
      {/if}
    </Drawer>
  {:else}
    <PageShell as="div" width="full" ariaLabel="PicACG 漫画" class="comic-v2-shell" labelledBy="picacg-page-title">
      <div class="comic-page-frame">
      {#snippet picacgActions()}
        {#if comicStore.profile}
          <Tag variant="muted" size="md">Lv.{comicStore.profile.level} · {comicStore.profile.name}</Tag>
          {#if !comicStore.profile.is_punched}
            <Button variant="ghost" size="sm" press={handlePunchIn} disabled={punchingIn} loading={punchingIn} ariaLabel="PicACG 每日打卡"><Icon name="zap" size={13} />打卡</Button>
          {:else}<Tag variant="accent" size="sm"><Icon name="check" size={13} />已打卡</Tag>{/if}
        {/if}
        <Button variant="ghost" size="sm" press={leavePicacg}>普通漫画</Button>
        <Button variant="quiet" size="sm" press={() => { comicStore.logout(); pageMode = "normal"; }} ariaLabel="退出 PicACG 登录"><Icon name="x" size={14} /></Button>
      {/snippet}

      <PageHeader
        id="picacg-page-title"
        title="哔咔漫画"
        description="探索、排行、随机、收藏与本地阅读历史使用统一漫画浏览模式。"
        actions={picacgActions}
      />

      {#if !comicStore.isLoggedIn}
        <AsyncSection title="登录 PicACG" description="登录凭据通过安全存储管理。" state="ready" class="picacg-login-section">
          <form class="login-form" onsubmit={loginPicacg}>
            <label><span>邮箱 / 用户名</span><Input type="text" bind:value={adultEmail} placeholder="邮箱或用户名" autocomplete="username" disabled={adultBusy} /></label>
            <label><span>密码</span><Input type="password" bind:value={adultPassword} placeholder="••••••••" autocomplete="current-password" disabled={adultBusy} /></label>
            {#if adultLoginError}<p class="form-error" role="alert">{adultLoginError}</p>{/if}
            <div class="login-actions"><Button type="submit" loading={adultBusy}>登录</Button><Button variant="ghost" press={leavePicacg}>返回普通漫画</Button></div>
          </form>
        </AsyncSection>
      {:else}
        {#snippet picacgControls()}
          <form class="comic-search" aria-label="搜索 PicACG 漫画" onsubmit={(event) => { event.preventDefault(); void handlePicacgSearch(); }}>
            <label class="search-field">
              <Icon name="search" size={16} />
              <input type="search" bind:value={picacgSearchInput} placeholder="搜索 PicACG..." data-search-scope="comic" aria-label="搜索 PicACG 漫画" />
              {#if picacgSearchInput}<button type="button" class="search-clear" aria-label="清空 PicACG 关键词" onclick={clearPicacgSearch}><Icon name="x" size={13} /></button>{/if}
            </label>
            <Button type="submit" variant="primary" disabled={!picacgSearchInput.trim()} loading={comicStore.loading}>搜索</Button>
          </form>

          {#if !comicStore.searchKeyword}
            <div class="picacg-tabs" role="tablist" aria-label="PicACG 内容分类">
              {#each picacgTabs as tab, index (tab.value)}
                <button
                  bind:this={picacgTabRefs[index]}
                  type="button"
                  role="tab"
                  id={`picacg-tab-${tab.value}`}
                  aria-selected={comicStore.activeTab === tab.value}
                  aria-controls="picacg-results"
                  tabindex={comicStore.activeTab === tab.value ? 0 : -1}
                  class:active={comicStore.activeTab === tab.value}
                  onclick={() => activatePicacgTab(tab.value, index)}
                  onkeydown={(event) => handlePicacgTabKeydown(event, index)}
                >{tab.label}</button>
              {/each}
            </div>
          {:else}
            <span class="search-summary" aria-live="polite">搜索：“{comicStore.searchKeyword}”</span>
          {/if}

          {#if comicStore.activeTab === "explore" || comicStore.activeTab === "favorites" || comicStore.searchKeyword}
            <label class="sort-control"><span>排序</span><select value={comicStore.sort} onchange={(event) => { comicStore.setSort((event.currentTarget as HTMLSelectElement).value as never); if (comicStore.searchKeyword) void comicStore.search(comicStore.searchKeyword); }}>{#each SORT_OPTIONS as option (option.value)}<option value={option.value}>{option.label}</option>{/each}</select></label>
          {/if}
        {/snippet}

        <FilterBar
          controls={picacgControls}
          label="PicACG 搜索和分类"
          activeCount={(comicStore.searchKeyword ? 1 : 0) + (comicStore.selectedCategory ? 1 : 0)}
          onClear={clearPicacgSearch}
          busy={comicStore.loading}
          class="comic-filter-bar"
        />

        {#if comicStore.activeTab === "explore" && !comicStore.searchKeyword && comicStore.categories.length > 0}
          <div class="category-chips" aria-label="PicACG 分类筛选">
            <Tag active={comicStore.selectedCategory === null} onclick={() => comicStore.selectCategory(null)}>全部</Tag>
            {#each comicStore.categories as category (category.id || category.title)}
              <Tag active={comicStore.selectedCategory === category.title} onclick={() => comicStore.selectCategory(category.title)}>{category.title}</Tag>
            {/each}
          </div>
        {/if}

        <div id="picacg-results" role="tabpanel" aria-labelledby={comicStore.searchKeyword ? undefined : `picacg-tab-${comicStore.activeTab}`} class:hidden-under-overlay={comicStore.view !== "home"}>
          <AsyncSection
            title={comicStore.searchKeyword ? `搜索：“${comicStore.searchKeyword}”` : picacgTabs.find((tab) => tab.value === comicStore.activeTab)?.label ?? "漫画"}
            description={comicStore.activeTab === "history" ? `${comicStore.readHistory.length} 条本地阅读记录` : `${picacgItems.length} 部漫画`}
            state={picacgState}
            preserveContent={picacgItems.length > 0 || comicStore.readHistory.length > 0}
            details={comicStore.error || undefined}
            primaryAction={comicStore.error ? { label: "重试", onSelect: retryPicacg } : picacgState === "empty" && (comicStore.activeTab === "favorites" || comicStore.activeTab === "history") ? { label: "去探索", onSelect: () => comicStore.setTab("explore") } : undefined}
            loadingDelayMs={0}
            class="picacg-results-section"
          >
            {#if comicStore.activeTab === "history" && !comicStore.searchKeyword}
              <div class="history-list" role="list" aria-label="漫画阅读历史">
                {#each comicStore.readHistory as record (record.id)}
                  <MediaRow
                    title={record.title}
                    subtitle={`${record.author || "未知作者"} · 读到 ${record.last_title || `第 ${record.last_order} 话`}`}
                    imageSrc={record.thumb_url}
                    imageAlt={`${record.title} 封面`}
                    focusKey={`history:${record.id}`}
                    ariaLabel={`继续阅读 ${record.title}`}
                    onActivate={(event) => void resumeHistory(record, event)}
                  >
                    {#snippet meta()}<time datetime={new Date(record.ts).toISOString()}>{fmtDate(record.ts)}</time>{/snippet}
                    {#snippet actions()}
                      <Button variant="quiet" size="sm" press={(event) => { event.stopPropagation(); comicStore.removeHistory(record.id); }} ariaLabel={`删除 ${record.title} 阅读记录`}><Icon name="x" size={12} /></Button>
                    {/snippet}
                  </MediaRow>
                {/each}
              </div>
              {#if comicStore.readHistory.length > 0}<Button variant="ghost" size="sm" press={() => comicStore.clearHistory()}>清空阅读历史</Button>{/if}
            {:else}
              {#if comicStore.activeTab === "ranking" && !comicStore.searchKeyword}
                <div class="ranking-periods" role="group" aria-label="排行榜周期">
                  {#each [{ value: "H24", label: "日榜" }, { value: "D7", label: "周榜" }, { value: "D30", label: "月榜" }] as period (period.value)}
                    <button type="button" class:active={comicStore.rankingType === period.value} onclick={() => void comicStore.loadRanking(period.value as never)}>{period.label}</button>
                  {/each}
                </div>
              {/if}
              {#if comicStore.activeTab === "random" && !comicStore.searchKeyword}
                <Button variant="ghost" size="sm" press={() => comicStore.loadRandom()} disabled={comicStore.loading} loading={comicStore.loading}><Icon name="refresh" size={15} />换一批</Button>
              {/if}
              <ContentGrid minItemWidth="9.5rem" gap="md" label="PicACG 漫画列表" busy={comicStore.loading}>
                {#each picacgItems as comic, index (comic.id)}
                  <ComicCard comic={comic} focusKey={`picacg:${comic.id}`} progress={progressOf(comic.id)} onclick={(event) => void openPicacgComic(comic, event)} selected={comicStore.activeTab === "ranking" && index === 0} />
                {/each}
              </ContentGrid>
            {/if}

            {#if comicStore.searchKeyword && comicStore.searchPage < comicStore.searchPages}
              <Button variant="ghost" press={() => comicStore.searchNextPage()} disabled={comicStore.loading} loading={comicStore.loading}>加载更多</Button>
            {:else if comicStore.activeTab === "explore" && comicStore.comicPage < comicStore.comicPages}
              <Button variant="ghost" press={() => comicStore.loadMoreComics()} disabled={comicStore.loading} loading={comicStore.loading}>加载更多</Button>
            {:else if comicStore.activeTab === "favorites" && comicStore.favPage < comicStore.favPages}
              <Button variant="ghost" press={() => comicStore.loadFavorites(comicStore.favPage + 1)} disabled={comicStore.loading} loading={comicStore.loading}>加载更多</Button>
            {/if}
          </AsyncSection>
        </div>
      {/if}
      </div>
    </PageShell>
  {/if}

  {#if pageMode !== "provider-v2" && pageMode !== "breeze" && (comicStore.view === "detail" || comicStore.view === "reader")}
    <div class="comic-overlays">
      {#if comicStore.view === "reader"}
        {#if comicReaderPromise}
          {#await comicReaderPromise}
            <div class="comic-reader-loading" aria-busy="true">正在打开阅读器…</div>
          {:then mod}
            {@const ComicReader = mod.default}
            <ComicReader onclose={closeReader} returnFocusKey={chapterReturnFocusKey} />
          {/await}
        {/if}
      {:else}
        <ComicDetail onclose={closeDetail} onopenchapter={openChapter} returnFocus={detailReturnFocus ?? true} />
      {/if}
    </div>
  {/if}
</section>
{/snippet}

{#if platformStore.isAndroid}
  <HandheldMediaShell
    kind="comic"
    title={comicStore.view === "reader" ? "正在阅读" : comicStore.view === "detail" ? "漫画详情" : "漫画媒体中心"}
    subtitle="横屏阅读 · 手柄优先 · LB/RB 翻页 · X 章节"
    chromeMode={comicStore.view === "reader" ? "auto" : "persistent"}
    artwork={{ role: "comic" }}
    onback={closeComicSurface}
  >
    {#snippet children()}{@render comicPageContent()}{/snippet}
  </HandheldMediaShell>
{:else}
  {@render comicPageContent()}
{/if}

<style>
  .comic-page {
    position: relative;
    isolation: isolate;
    height: 100%;
    min-height: 0;
    overflow: hidden;
    color: var(--text-primary, var(--v2-color-text));
    background-color: var(--bg-deep, var(--v2-color-canvas));
    background-image:
      radial-gradient(circle at 84% -8%, color-mix(in srgb, var(--accent, #e8557f) 14%, transparent), transparent 44%),
      radial-gradient(circle at 12% 108%, color-mix(in srgb, var(--color-info, #60a5fa) 8%, transparent), transparent 40%);
  }
  :global(.comic-v2-shell) { position: relative; z-index: 1; height: 100%; padding: 0; }
  :global(.comic-v2-shell .v2-page-shell__inner) { display: flex; min-height: 100%; max-width: none; padding: 0; flex-direction: column; }
  :global(.comic-v2-shell .v2-page-header__title) {
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: clamp(1.75rem, 2.6vw, 2.5rem);
    font-weight: 500;
    letter-spacing: -0.015em;
    line-height: 1.15;
    color: var(--text-primary, var(--v2-color-text));
  }
  :global(.comic-v2-shell .v2-page-header__description) {
    color: var(--text-muted, var(--v2-color-text-muted));
    font-size: 0.875rem;
  }
  :global(.comic-v2-shell .ui-button) {
    border-radius: 2px;
    box-shadow: none;
  }
  :global(.comic-v2-shell .ui-button--primary) {
    background: var(--text-primary, var(--v2-color-text));
    color: var(--bg-deep, var(--v2-color-canvas));
    border: 1px solid var(--text-primary, var(--v2-color-text));
    font-weight: 550;
  }
  :global(.comic-v2-shell .ui-button--primary:hover:not(:disabled)) {
    opacity: 0.88;
    background: var(--text-primary, var(--v2-color-text));
    color: var(--bg-deep, var(--v2-color-canvas));
  }
  :global(.comic-v2-shell .ui-button--secondary) {
    background: transparent;
    color: var(--text-primary, var(--v2-color-text));
    border: 1px solid var(--border, var(--v2-color-border));
  }
  :global(.comic-v2-shell .ui-button--secondary:hover:not(:disabled)) {
    border-color: var(--border-hover, var(--v2-color-border-strong));
    background: var(--bg-elev, var(--v2-color-surface-raised));
  }
  :global(.comic-v2-shell .v2-media-card) {
    border: 0;
    border-radius: 2px;
    background: transparent;
    box-shadow: none;
    padding: 0;
  }
  :global(.comic-v2-shell .v2-media-card__media) {
    border: 0;
    border-radius: 2px;
    background: var(--bg-elev, var(--v2-color-surface-raised));
    transition: transform 180ms ease;
  }
  :global(.comic-v2-shell .v2-media-card:hover .v2-media-card__media) {
    transform: translateY(-2px);
  }
  :global(.comic-v2-shell .v2-media-card__copy) {
    padding: 10px 0 0;
  }

  .comic-page-frame {
    display: flex;
    width: min(100%, 96rem);
    min-height: 100%;
    margin-inline: auto;
    padding: clamp(1.25rem, 3vw, 2.5rem);
    flex-direction: column;
    gap: 1.75rem;
    border: 0;
    border-radius: 0;
    background: transparent;
    box-shadow: none;
  }
  :global(.comic-filter-bar) {
    padding: 0 0 0.75rem;
    border: 0;
    border-bottom: 1px solid var(--border, var(--v2-color-border));
    border-radius: 0;
    background: transparent;
    gap: 1rem 1.5rem;
  }
  :global(.comic-filter-bar .v2-filter-bar__controls) { flex: 1 1 36rem; gap: 1rem 2rem; }
  .hidden-under-overlay { visibility: hidden; }

  .comic-search { display: flex; flex: 1 1 20rem; align-items: center; gap: 0.75rem; }
  .search-field {
    display: flex;
    min-width: 12rem;
    min-height: 2.5rem;
    flex: 1;
    align-items: center;
    gap: 0.55rem;
    padding: 0 0.15rem;
    border: 0;
    border-bottom: 1px solid var(--border, var(--v2-color-border));
    border-radius: 0;
    background: transparent;
    color: var(--text-muted, var(--v2-color-text-muted));
    transition: border-color 140ms ease, color 140ms ease;
  }
  .search-field:focus-within { border-bottom-color: var(--text-primary, var(--v2-color-text)); color: var(--text-primary, var(--v2-color-text)); box-shadow: none; }
  .search-field input { min-width: 0; flex: 1; border: 0; outline: 0; background: transparent; color: var(--text-primary, var(--v2-color-text)); font: 400 0.875rem/1.3 var(--v2-font-body, var(--font-ui)); }
  .search-field input::placeholder { color: var(--text-muted, var(--v2-color-text-muted)); }
  .search-clear { display: grid; width: 1.75rem; min-height: 1.75rem; place-items: center; border: 0; border-radius: 2px; background: transparent; color: var(--text-muted, var(--v2-color-text-muted)); cursor: pointer; }
  .search-clear:hover { color: var(--text-primary, var(--v2-color-text)); }
  .search-clear:focus-visible { outline: none; box-shadow: var(--v2-focus-ring); }

  .adult-button {
    display: inline-flex;
    min-height: 2.1rem;
    padding: 0 0.75rem;
    align-items: center;
    gap: 0.35rem;
    border: 1px solid var(--border, var(--v2-color-border));
    border-radius: 2px;
    background: transparent;
    color: var(--text-secondary, var(--v2-color-text-secondary));
    font: 500 0.8125rem/1 var(--v2-font-body, var(--font-ui));
    cursor: pointer;
    transition: border-color 140ms ease, color 140ms ease;
  }
  .adult-button:hover { border-color: var(--border-hover, var(--v2-color-border-strong)); color: var(--text-primary, var(--v2-color-text)); }
  .adult-button:focus-visible { outline: none; box-shadow: var(--v2-focus-ring); }

  .source-tabs, .picacg-tabs {
    display: flex;
    flex: 1 1 auto;
    flex-wrap: wrap;
    gap: 0.25rem 1.5rem;
  }
  .source-tabs button, .picacg-tabs button, .ranking-periods button {
    min-height: 2.4rem;
    padding: 0.25rem 0.1rem 0.55rem;
    border: 0;
    border-bottom: 1.5px solid transparent;
    border-radius: 0;
    background: transparent;
    color: var(--text-muted, var(--v2-color-text-muted));
    font: 500 0.875rem/1.2 var(--v2-font-body, var(--font-ui));
    cursor: pointer;
    transition: color 140ms ease, border-color 140ms ease;
  }
  .source-tabs button { display: flex; flex-direction: column; justify-content: center; text-align: left; }
  .source-tabs button strong { font-weight: 500; font-size: 0.875rem; }
  .source-tabs button span { margin-top: 0.15rem; color: var(--text-muted, var(--v2-color-text-muted)); font-size: 0.72rem; font-weight: 400; }
  .source-tabs button.active, .picacg-tabs button.active, .ranking-periods button.active {
    border-bottom-color: var(--text-primary, var(--v2-color-text));
    background: transparent;
    color: var(--text-primary, var(--v2-color-text));
  }
  .source-tabs button.active strong { font-weight: 550; }
  .source-tabs button:hover, .picacg-tabs button:hover, .ranking-periods button:hover {
    color: var(--text-primary, var(--v2-color-text));
  }
  .source-tabs button:focus-visible, .picacg-tabs button:focus-visible, .ranking-periods button:focus-visible { outline: none; box-shadow: 0 2px 0 var(--border-hover, var(--v2-color-border-strong)); }

  .ordinary-source-results { display: grid; gap: 2.5rem; }
  :global(.ordinary-source-section) {
    padding: 0 0 1.5rem;
    border: 0;
    border-bottom: 1px solid var(--border, var(--v2-color-border));
    border-radius: 0;
    background: transparent;
    box-shadow: none;
  }
  :global(.ordinary-source-section:last-child) { border-bottom: 0; }
  .quick-searches { grid-column: 1 / -1; display: flex; flex-wrap: wrap; gap: 0.5rem; }

  .adult-form, .login-form { display: flex; flex-direction: column; gap: var(--v2-space-4); }
  .adult-form label, .login-form label { display: flex; flex-direction: column; gap: var(--v2-space-2); color: var(--text-secondary, var(--v2-color-text-secondary)); font-size: var(--v2-text-sm); font-weight: 500; }
  .adult-profile { display: flex; flex-direction: column; gap: var(--v2-space-4); }
  .adult-profile p { margin: 0; color: var(--text-secondary, var(--v2-color-text-secondary)); line-height: 1.65; }
  .form-error { margin: 0; padding: 0.7rem 0.85rem; border: 1px solid var(--border, var(--v2-color-border)); border-left: 2px solid var(--v2-color-danger, #f87171); border-radius: 2px; background: var(--bg-elev, var(--v2-color-surface-raised)); color: var(--v2-color-danger, #f87171); }
  :global(.picacg-login-section) { max-width: 34rem; margin: auto; }
  .login-actions { display: flex; gap: var(--v2-space-2); }

  .sort-control { display: flex; align-items: center; gap: 0.5rem; color: var(--text-muted, var(--v2-color-text-muted)); font-size: 0.8125rem; }
  .sort-control select {
    min-height: 2.25rem;
    padding: 0 1.25rem 0 0.25rem;
    border: 0;
    border-bottom: 1px solid var(--border, var(--v2-color-border));
    border-radius: 0;
    background: transparent;
    color: var(--text-primary, var(--v2-color-text));
    outline: none;
  }
  .sort-control select option { background: var(--bg-elev, var(--v2-color-surface-raised)); color: var(--text-primary, var(--v2-color-text)); }
  .search-summary { align-self: center; color: var(--text-secondary, var(--v2-color-text-secondary)); font-size: 0.875rem; }
  .category-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem 1.25rem;
    padding-bottom: 0.5rem;
    border-bottom: 1px solid var(--border, var(--v2-color-border));
  }
  .category-chips :global(.ui-tag) {
    border: 0;
    border-bottom: 1.5px solid transparent;
    border-radius: 0;
    background: transparent;
    color: var(--text-muted, var(--v2-color-text-muted));
    padding: 0.2rem 0.1rem 0.45rem;
    margin-bottom: -0.55rem;
    font-size: 0.8125rem;
  }
  .category-chips :global(.ui-tag.is-active) {
    background: transparent;
    color: var(--text-primary, var(--v2-color-text));
    border-bottom-color: var(--text-primary, var(--v2-color-text));
  }
  .ranking-periods {
    display: flex;
    margin-bottom: 1.5rem;
    gap: 1.5rem;
    border-bottom: 1px solid var(--border, var(--v2-color-border));
  }
  .history-list { display: grid; gap: 0; }
  .comic-overlays { position: absolute; inset: 0; z-index: 40; }

  @media (max-width: 56rem) {
    .comic-search { flex-basis: 100%; }
    .source-tabs, .picacg-tabs { flex-basis: 100%; overflow-x: auto; flex-wrap: nowrap; scrollbar-width: none; }
    .source-tabs::-webkit-scrollbar, .picacg-tabs::-webkit-scrollbar { display: none; }
    .source-tabs button, .picacg-tabs button { flex: 0 0 auto; }
  }

  @media (max-width: 36rem) {
    .comic-search { align-items: stretch; flex-direction: column; }
    .search-field { width: 100%; }
    .quick-searches { grid-column: 1; }
    .login-actions { flex-direction: column; }
  }
  .ordinary-home {
    position: relative;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    grid-template-columns: minmax(0, 1.35fr) minmax(240px, 0.65fr);
    overflow: hidden;
    border: 0;
    border-top: 1px solid var(--border, var(--v2-color-border));
    border-bottom: 1px solid var(--border, var(--v2-color-border));
    border-radius: 0;
    background: transparent;
    box-shadow: none;
  }
  .ordinary-lead {
    position: relative;
    display: grid;
    align-content: center;
    justify-items: start;
    gap: 18px;
    padding: clamp(28px, 4vw, 56px) clamp(0px, 3vw, 48px) clamp(28px, 4vw, 56px) 0;
    border-right: 1px solid var(--border, var(--v2-color-border));
  }
  .ordinary-lead h2 {
    margin: 0;
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: clamp(1.85rem, 3.2vw, 3.1rem);
    font-weight: 500;
    line-height: 1.15;
    letter-spacing: -0.02em;
    color: var(--text-primary, var(--v2-color-text));
  }
  .ordinary-lead p { max-width: 54ch; margin: 10px 0 0; color: var(--text-secondary, var(--v2-color-text-secondary)); font-size: 0.875rem; line-height: 1.75; }
  .ordinary-side {
    position: relative;
    display: grid;
    grid-template-rows: auto 1fr;
    min-width: 0;
    background: transparent;
  }
  .breeze-promo-banner {
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
    margin-top: 4px;
    padding: 18px 22px;
    border: 1px solid var(--border, var(--v2-color-border));
    border-left: 3px solid var(--accent, #e8557f);
    background: linear-gradient(90deg, color-mix(in srgb, var(--accent, #e8557f) 10%, transparent), transparent 65%);
  }
  .breeze-promo-copy { display: grid; gap: 4px; min-width: 0; }
  .breeze-promo-kicker {
    color: var(--accent, #e8557f);
    font: 700 10px/1 var(--font-mono, monospace);
    letter-spacing: 0.14em;
  }
  .breeze-promo-copy strong { color: var(--text-primary, var(--v2-color-text)); font-size: 1rem; font-weight: 600; }
  .breeze-promo-copy small { color: var(--text-secondary, var(--v2-color-text-secondary)); font-size: 0.8125rem; line-height: 1.5; }
  .source-register, .reading-count {
    display: grid;
    align-content: center;
    gap: 6px;
    padding: 24px clamp(16px, 2.5vw, 32px);
    border-bottom: 1px solid var(--border, var(--v2-color-border));
    background: color-mix(in srgb, var(--bg-card, #161619) 42%, transparent);
  }
  .source-status-dots {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 8px;
  }
  .status-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 8px;
    border: 1px solid var(--border, rgba(240, 237, 230, 0.14));
    border-radius: 2px;
    background: color-mix(in srgb, var(--bg-deep, #0b0b0c) 76%, transparent);
    color: var(--text-secondary, #aba59b);
    font-size: 11px;
  }
  .dot-ok {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #4ade80;
    box-shadow: 0 0 6px rgba(74, 222, 128, 0.55);
  }
  .reading-count { border-bottom: 0; }
  .source-register strong, .reading-count strong {
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: 1.1rem;
    font-weight: 500;
    color: var(--text-primary, var(--v2-color-text));
  }
  .source-register small, .reading-count small { color: var(--text-muted, var(--v2-color-text-muted)); font-size: 0.8125rem; line-height: 1.55; }
  .ordinary-continue {
    grid-column: 1 / -1;
    display: grid;
    gap: 18px;
    padding: clamp(20px, 3vw, 32px) 0;
    border-bottom: 1px solid var(--border, var(--v2-color-border));
    background: transparent;
  }
  .ordinary-continue-head { display: flex; align-items: baseline; justify-content: space-between; gap: 14px; flex-wrap: wrap; }
  .ordinary-continue-head h2 {
    margin: 0;
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: clamp(1.35rem, 2.1vw, 1.9rem);
    font-weight: 500;
    line-height: 1.2;
    letter-spacing: -0.015em;
    color: var(--text-primary, var(--v2-color-text));
  }
  .ordinary-continue-head p { margin: 0; color: var(--text-muted, var(--v2-color-text-muted)); font-size: 0.8125rem; }
  .ordinary-continue-track { display: grid; grid-auto-flow: column; grid-auto-columns: minmax(8rem, 9.5rem); gap: 16px; overflow-x: auto; scrollbar-width: thin; padding-bottom: 6px; }
  .ordinary-continue-card {
    min-width: 0;
    display: grid;
    gap: 10px;
    padding: 0;
    border: 0;
    border-radius: 2px;
    background: transparent;
    color: var(--text-primary, var(--v2-color-text));
    text-align: left;
    cursor: pointer;
    transition: transform 180ms ease;
  }
  .ordinary-continue-card:hover { transform: translateY(-2px); }
  .ordinary-continue-art {
    position: relative;
    display: block;
    aspect-ratio: 2 / 3;
    overflow: hidden;
    border: 0;
    border-radius: 2px;
    background: var(--bg-elev, var(--v2-color-surface-raised));
  }
  .ordinary-continue-art img { width: 100%; height: 100%; object-fit: cover; transition: opacity 220ms ease; }
  .ordinary-continue-card:focus-visible { outline: none; }
  .ordinary-continue-card:focus-visible .ordinary-continue-art { box-shadow: var(--v2-focus-ring); }
  .ordinary-continue-badge {
    position: absolute;
    left: 6px;
    bottom: 6px;
    padding: 2px 6px;
    border-radius: 2px;
    background: rgba(11, 11, 12, 0.78);
    color: #f0ede6;
    font: 500 10.5px/1.2 var(--v2-font-body, var(--font-ui));
  }
  .ordinary-continue-empty { width: 100%; height: 100%; display: grid; place-items: center; color: var(--text-muted, var(--v2-color-text-muted)); font: 500 1.4rem/1 var(--v2-font-heading, Georgia, serif); }
  .ordinary-continue-name { min-width: 0; display: grid; gap: 3px; }
  .ordinary-continue-name strong, .ordinary-continue-name small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ordinary-continue-name strong { font-size: 13px; font-weight: 500; }
  .ordinary-continue-name small { color: var(--text-muted, var(--v2-color-text-muted)); font-size: 11px; }
  @media (hover: hover) { .ordinary-continue-card:hover .ordinary-continue-name strong { color: var(--accent, var(--v2-color-accent)); } }
  @media (prefers-reduced-motion: reduce) {
    .search-field, .adult-button, .source-tabs button, .picacg-tabs button, .ranking-periods button,
    .ordinary-continue-card, .ordinary-continue-art img, :global(.comic-v2-shell .v2-media-card__media) { transition: none; }
    .ordinary-continue-card:hover, :global(.comic-v2-shell .v2-media-card:hover .v2-media-card__media) { transform: none; }
  }
  :global([data-motion="reduce"]) .search-field,
  :global([data-motion="reduce"]) .adult-button,
  :global([data-motion="reduce"]) .source-tabs button,
  :global([data-motion="reduce"]) .picacg-tabs button,
  :global([data-motion="reduce"]) .ranking-periods button,
  :global([data-motion="reduce"]) .ordinary-continue-card,
  :global([data-motion="reduce"]) .ordinary-continue-art img,
  :global([data-motion="reduce"] .comic-v2-shell .v2-media-card__media) { transition: none; }
  :global([data-motion="reduce"]) .ordinary-continue-card:hover,
  :global([data-motion="reduce"] .comic-v2-shell .v2-media-card:hover .v2-media-card__media) { transform: none; }

  @media (max-width: 760px) {
    .ordinary-home { grid-template-columns: 1fr; grid-template-rows: auto auto auto; }
    .ordinary-lead { padding: 24px 0; border-right: 0; border-bottom: 1px solid var(--border, var(--v2-color-border)); }
    .source-register, .reading-count { padding: 18px 0; }
    .ordinary-continue { padding: 18px 0; }
  }
  @media (max-height: 520px) and (orientation: landscape) {
    .ordinary-home { min-height: 100%; grid-template-columns: minmax(0, 1.2fr) minmax(240px, .8fr); }
    .ordinary-lead { padding: 20px 20px 20px 0; border-right: 1px solid var(--border, var(--v2-color-border)); border-bottom: 0; }
    .ordinary-lead h2 { font-size: clamp(1.6rem, 4vw, 2.6rem); }
    .source-register, .reading-count, .ordinary-continue { padding: 14px 16px; }
  }

  @media (max-width: 48rem) {
    .comic-page-frame { padding: 1rem; }
  }

  @media (max-width: 32rem) {
    .comic-page-frame { padding: 0.85rem; }
    :global(.ordinary-source-section) { padding-bottom: 1rem; }
  }
</style>
