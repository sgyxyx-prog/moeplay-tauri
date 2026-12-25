<script lang="ts">
  import { onMount } from "svelte";
  import {
    breezeCatalog,
    breezeDetail,
    breezeErrorMessage,
    breezeImportLocal,
    breezeInstalled,
    breezeInstall,
    breezeRead,
    breezeSearch,
    breezeUninstall,
    clearBreezeImageCache,
    mergeBreezePlugins,
    type BreezeChapter,
    type BreezeComic,
    type BreezeDetail,
    type BreezePaging,
    type BreezePlugin,
    type BreezeReadResult,
  } from "../../api/breeze";
  import { buildHistoryId, queryHistory, upsertHistory } from "../../history/historyApi";
  import type { HistoryItem } from "../../history/types";
  import {
    isBreezeFavorite,
    loadBreezeFavorites,
    toggleBreezeFavorite,
    type BreezeFavorite,
  } from "../../features/comic/breezeShelf";
  import Icon from "../Icon.svelte";
  import { Button } from "../ui";
  import { PageHeader, PageShell } from "../ui-v2";
  import BreezeCover from "./BreezeCover.svelte";
  import BreezeReader from "./BreezeReader.svelte";

  const ALL_SOURCES = "__all__";
  const HOT_KEYWORDS = ["海贼王", "葬送的芙莉莲", "辉夜大小姐", "电锯人"] as const;

  let { onclose }: { onclose: () => void } = $props();

  type MultiSourceSection = {
    plugin: BreezePlugin;
    items: BreezeComic[];
    status: "pending" | "ok" | "empty" | "error";
    error: string;
  };

  let catalog = $state<BreezePlugin[]>([]);
  let installed = $state<BreezePlugin[]>([]);
  let allPlugins = $state<BreezePlugin[]>([]);
  let catalogLoading = $state(false);
  let catalogError = $state("");
  let actionError = $state("");
  let actionNotice = $state("");
  let managerOpen = $state(false);
  let selectedUuid = $state("");
  let catalogQuery = $state("");
  let catalogFilter = $state<"all" | "installed" | "updatable">("all");

  let installBusy = $state("");
  let uninstallBusy = $state("");
  let uninstallCandidate = $state("");
  let batchUpdating = $state(false);
  let importBusy = $state(false);
  let localImportInput: HTMLInputElement | undefined = $state();
  let recentHistory = $state<HistoryItem[]>([]);
  let favorites = $state<BreezeFavorite[]>([]);

  let query = $state("");
  let searchedKeyword = $state("");
  let searchResults = $state<BreezeComic[]>([]);
  let multiSections = $state<MultiSourceSection[]>([]);
  let paging = $state<BreezePaging>({ page: 1, pages: 0, total: 0, hasReachedMax: false });
  let searching = $state(false);
  let loadingMore = $state(false);
  let searchError = $state("");
  let searchToken = 0;

  let selectedComic = $state<BreezeComic | null>(null);
  let detailPluginUuid = $state("");
  let detail = $state<BreezeDetail | null>(null);
  let detailLoading = $state(false);
  let detailError = $state("");
  let chapterQuery = $state("");
  let chapterReversed = $state(false);
  let detailToken = 0;

  let reader = $state<{
    uuid: string;
    comicId: string;
    comicTitle: string;
    chapter: BreezeChapter;
    snapshot: BreezeReadResult;
    initialPageIndex: number;
  } | null>(null);
  let readerBusy = $state("");
  let readError = $state("");
  let readerToken = 0;

  const installedPlugins = $derived(allPlugins.filter((plugin) => plugin.installed));
  const updatablePlugins = $derived(installedPlugins.filter((plugin) => plugin.hasUpdate));
  const isAllMode = $derived(installedPlugins.length >= 2 && selectedUuid === ALL_SOURCES);
  const activePlugin = $derived(
    isAllMode
      ? installedPlugins[0]
      : (installedPlugins.find((plugin) => plugin.uuid === selectedUuid) ?? installedPlugins[0]),
  );
  const detailPlugin = $derived(
    installedPlugins.find((plugin) => plugin.uuid === detailPluginUuid) ?? activePlugin,
  );
  const showManager = $derived(managerOpen || installedPlugins.length === 0);

  const filteredCatalog = $derived.by(() => {
    const q = catalogQuery.trim().toLowerCase();
    return allPlugins.filter((plugin) => {
      if (catalogFilter === "installed" && !plugin.installed) return false;
      if (catalogFilter === "updatable" && !plugin.hasUpdate) return false;
      if (!q) return true;
      return (
        plugin.name.toLowerCase().includes(q) ||
        plugin.creator.toLowerCase().includes(q) ||
        plugin.description.toLowerCase().includes(q)
      );
    });
  });

  const currentFavorite = $derived(
    detail && detailPlugin ? isBreezeFavorite(favorites, detailPlugin.uuid, detail.id) : false,
  );

  const detailHistory = $derived.by(() => {
    if (!selectedComic || !detailPlugin) return null;
    const contentId = `breeze:${detailPlugin.uuid}:${selectedComic.id}`;
    const matches = recentHistory.filter((item) => item.contentId === contentId);
    if (matches.length === 0) return null;
    return matches.sort((a, b) => b.updatedAt - a.updatedAt)[0];
  });

  const detailLastChapter = $derived.by(() => {
    if (!detail || !detailHistory?.chapterId) return undefined;
    return detail.chapters.find((c) => c.id === detailHistory.chapterId);
  });

  const visibleChapters = $derived.by(() => {
    const list = detail?.chapters ?? [];
    const ordered = chapterReversed ? [...list].reverse() : [...list];
    const q = chapterQuery.trim().toLowerCase();
    if (!q) return ordered;
    return ordered.filter((chapter) => chapter.name.toLowerCase().includes(q));
  });

  const multiTotalResults = $derived(multiSections.reduce((sum, sec) => sum + sec.items.length, 0));

  function emptyPaging(): BreezePaging {
    return { page: 1, pages: 0, total: 0, hasReachedMax: false };
  }

  function resetSearch() {
    searchToken += 1;
    query = "";
    searchedKeyword = "";
    searchResults = [];
    multiSections = [];
    paging = emptyPaging();
    searching = false;
    loadingMore = false;
    searchError = "";
  }

  function closeReader() {
    readerToken += 1;
    reader = null;
    readerBusy = "";
    readError = "";
  }

  function closeDetail() {
    detailToken += 1;
    closeReader();
    selectedComic = null;
    detailPluginUuid = "";
    detail = null;
    detailError = "";
    detailLoading = false;
    chapterQuery = "";
    chapterReversed = false;
  }

  async function refresh(manual = false) {
    catalogLoading = true;
    actionError = "";
    if (manual) catalogError = "";
    let nextInstalled = installed;
    let nextCatalog = catalog;
    try {
      nextInstalled = await breezeInstalled();
    } catch (cause) {
      actionError = `读取已安装漫画源失败：${breezeErrorMessage(cause)}`;
    }
    try {
      nextCatalog = await breezeCatalog(manual);
    } catch (cause) {
      catalogError = breezeErrorMessage(cause);
    }
    installed = nextInstalled;
    catalog = nextCatalog;
    allPlugins = mergeBreezePlugins(catalog, installed);
    const available = allPlugins.filter((plugin) => plugin.installed);
    if (selectedUuid === ALL_SOURCES && available.length < 2) {
      selectedUuid = available[0]?.uuid ?? "";
      resetSearch();
      closeDetail();
    } else if (selectedUuid !== ALL_SOURCES && !available.some((plugin) => plugin.uuid === selectedUuid)) {
      const nextUuid = available[0]?.uuid ?? "";
      if (nextUuid !== selectedUuid) {
        selectedUuid = nextUuid;
        resetSearch();
        closeDetail();
      }
    }
    catalogLoading = false;
  }

  function selectPlugin(uuid: string) {
    if (uuid === selectedUuid) return;
    selectedUuid = uuid;
    uninstallCandidate = "";
    actionError = "";
    actionNotice = "";
    resetSearch();
    closeDetail();
  }

  async function loadRecentHistory() {
    try {
      const page = await queryHistory({ contentType: "manga", limit: 30 });
      recentHistory = page.items.filter((item) => item.sourceId.startsWith("breeze:")).slice(0, 12);
    } catch {
      recentHistory = [];
    }
  }

  function recordBreezeHistory(
    plugin: BreezePlugin,
    comic: BreezeComic,
    chapter: BreezeChapter,
    pageIndex = 0,
    totalPages = 0,
  ) {
    const contentId = `breeze:${plugin.uuid}:${comic.id}`;
    const sourceId = `breeze:${plugin.uuid}`;
    const progress = totalPages > 0 ? Math.min(1, Math.max(0, (pageIndex + 1) / totalPages)) : 0;
    const item: HistoryItem = {
      id: buildHistoryId(contentId, sourceId, chapter.id),
      contentId,
      contentType: "manga",
      title: detail?.title || comic.title,
      cover: detail?.coverUrl || comic.coverUrl || null,
      sourceId,
      chapterId: chapter.id,
      chapterTitle: chapter.name,
      pageIndex: Math.max(0, Math.floor(pageIndex)),
      positionSec: 0,
      scrollPct: Math.round(progress * 100),
      progress,
      updatedAt: Date.now(),
      deviceId: "local",
      deleted: false,
    };
    void upsertHistory(item)
      .then(() => loadRecentHistory())
      .catch(() => {});
  }

  function handleReaderPageChange(pageIndex: number, totalPages: number) {
    if (!reader || !selectedComic || !detailPlugin) return;
    recordBreezeHistory(detailPlugin, selectedComic, reader.chapter, pageIndex, totalPages);
  }

  function handleToggleFavorite() {
    if (!detail || !detailPlugin) return;
    const result = toggleBreezeFavorite({
      uuid: detailPlugin.uuid,
      pluginName: detailPlugin.name,
      comicId: detail.id,
      title: detail.title,
      coverUrl: detail.coverUrl || selectedComic?.coverUrl || "",
      creator: detail.creator || undefined,
      extern: detail.extern ?? selectedComic?.extern ?? {},
    });
    favorites = result.items;
    actionNotice = result.added ? `已将《${detail.title}》加入书架` : `已从书架移除《${detail.title}》`;
  }

  function removeFavoriteItem(item: BreezeFavorite) {
    const result = toggleBreezeFavorite(item);
    favorites = result.items;
  }

  async function openFavorite(item: BreezeFavorite) {
    if (!installedPlugins.some((p) => p.uuid === item.uuid)) {
      actionError = `插件「${item.pluginName || item.uuid}」尚未安装，无法打开。`;
      return;
    }
    selectedUuid = item.uuid;
    const comic: BreezeComic = {
      id: item.comicId,
      title: item.title,
      subtitle: item.creator ?? "",
      coverUrl: item.coverUrl,
      extern: item.extern ?? {},
      metadata: [],
      raw: {},
    };
    await openComic(comic, item.uuid);
  }

  async function resumeRecent(item: HistoryItem) {
    const uuid = item.sourceId.replace(/^breeze:/, "");
    const prefix = `breeze:${uuid}:`;
    const comicId = item.contentId.startsWith(prefix) ? item.contentId.slice(prefix.length) : "";
    if (!uuid || !comicId) return;
    if (!installedPlugins.some((p) => p.uuid === uuid)) {
      actionError = "对应 Breeze 插件尚未安装，无法继续阅读。";
      return;
    }
    selectedUuid = uuid;
    const comic: BreezeComic = {
      id: comicId,
      title: item.title,
      subtitle: "",
      coverUrl: item.cover ?? "",
      extern: {},
      metadata: [],
      raw: {},
    };
    await openComic(comic, uuid);
    if (item.chapterId && detail) {
      const target = detail.chapters.find((c) => c.id === item.chapterId);
      if (target) await openChapter(target, false, item.pageIndex ?? 0);
    }
  }

  function pluginNameByUuid(uuid: string): string {
    return installedPlugins.find((p) => p.uuid === uuid)?.name ?? uuid;
  }

  async function handleLocalImport(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file || importBusy) return;
    importBusy = true;
    actionError = "";
    actionNotice = "";
    try {
      const text = await file.text();
      const imported = await breezeImportLocal(text, file.name);
      await refresh(false);
      if (imported?.uuid) {
        selectedUuid = imported.uuid;
        clearBreezeImageCache();
        resetSearch();
        closeDetail();
        managerOpen = false;
        actionNotice = `已导入本地插件「${imported.name}」`;
      }
    } catch (cause) {
      actionError = `导入本地插件失败：${breezeErrorMessage(cause)}`;
    } finally {
      importBusy = false;
    }
  }

  async function installPlugin(plugin: BreezePlugin) {
    if (installBusy || uninstallBusy) return;
    installBusy = plugin.uuid;
    actionError = "";
    actionNotice = "";
    try {
      await breezeInstall(plugin.uuid);
      clearBreezeImageCache();
      await refresh(false);
      selectedUuid = plugin.uuid;
      resetSearch();
      closeDetail();
      managerOpen = false;
      actionNotice = plugin.hasUpdate ? `已更新「${plugin.name}」` : `已安装「${plugin.name}」`;
    } catch (cause) {
      actionError = `安装「${plugin.name}」失败：${breezeErrorMessage(cause)}`;
    } finally {
      installBusy = "";
    }
  }

  async function updateAllPlugins() {
    if (batchUpdating || updatablePlugins.length === 0) return;
    batchUpdating = true;
    actionError = "";
    let ok = 0;
    let failed = 0;
    for (const plugin of updatablePlugins) {
      try {
        await breezeInstall(plugin.uuid);
        ok += 1;
      } catch {
        failed += 1;
      }
    }
    clearBreezeImageCache();
    await refresh(false);
    batchUpdating = false;
    actionNotice = `批量更新完成：成功 ${ok} 个${failed > 0 ? `，失败 ${failed} 个` : ""}`;
  }

  async function uninstallPlugin(plugin: BreezePlugin) {
    if (installBusy || uninstallBusy) return;
    if (uninstallCandidate !== plugin.uuid) {
      uninstallCandidate = plugin.uuid;
      return;
    }
    uninstallBusy = plugin.uuid;
    actionError = "";
    actionNotice = "";
    try {
      await breezeUninstall(plugin.uuid);
      uninstallCandidate = "";
      if (selectedUuid === plugin.uuid) {
        selectedUuid = "";
        resetSearch();
        closeDetail();
      }
      await refresh(false);
      actionNotice = `已卸载「${plugin.name}」`;
    } catch (cause) {
      actionError = `卸载「${plugin.name}」失败：${breezeErrorMessage(cause)}`;
    } finally {
      uninstallBusy = "";
    }
  }

  async function runMultiSearch(keyword: string, token: number) {
    const targets = [...installedPlugins];
    multiSections = targets.map((plugin) => ({ plugin, items: [], status: "pending", error: "" }));
    let cursor = 0;
    const concurrency = Math.min(4, targets.length);
    const worker = async () => {
      while (cursor < targets.length) {
        const idx = cursor++;
        const plugin = targets[idx];
        try {
          const result = await breezeSearch(plugin.uuid, keyword, 1, {}, plugin.home);
          if (token !== searchToken) return;
          multiSections = multiSections.map((sec, i) =>
            i === idx
              ? {
                  ...sec,
                  items: result.items,
                  status: result.items.length > 0 ? "ok" : "empty",
                  error: "",
                }
              : sec,
          );
        } catch (cause) {
          if (token !== searchToken) return;
          multiSections = multiSections.map((sec, i) =>
            i === idx ? { ...sec, status: "error", error: breezeErrorMessage(cause) } : sec,
          );
        }
      }
    };
    await Promise.all(Array.from({ length: concurrency }, () => worker()));
  }

  async function retryMultiSource(uuid: string) {
    const keyword = searchedKeyword.trim();
    if (!keyword) return;
    const idx = multiSections.findIndex((sec) => sec.plugin.uuid === uuid);
    if (idx < 0) return;
    const plugin = multiSections[idx].plugin;
    const token = searchToken;
    multiSections = multiSections.map((sec, i) =>
      i === idx ? { ...sec, status: "pending", error: "" } : sec,
    );
    try {
      const result = await breezeSearch(plugin.uuid, keyword, 1, {}, plugin.home);
      if (token !== searchToken) return;
      multiSections = multiSections.map((sec, i) =>
        i === idx
          ? { ...sec, items: result.items, status: result.items.length > 0 ? "ok" : "empty", error: "" }
          : sec,
      );
    } catch (cause) {
      if (token !== searchToken) return;
      multiSections = multiSections.map((sec, i) =>
        i === idx ? { ...sec, status: "error", error: breezeErrorMessage(cause) } : sec,
      );
    }
  }

  async function runSearch(reset = true) {
    if (installedPlugins.length === 0) {
      searchError = "请先安装并选择一个 Breeze 漫画源。";
      return;
    }
    const keyword = reset ? query.trim() : searchedKeyword.trim();
    if (!keyword) {
      searchError = "输入漫画名、作者或关键词再搜索。";
      return;
    }
    if (isAllMode) {
      const current = ++searchToken;
      searching = true;
      searchError = "";
      searchedKeyword = keyword;
      searchResults = [];
      paging = emptyPaging();
      await runMultiSearch(keyword, current);
      if (current === searchToken) searching = false;
      return;
    }
    const plugin = activePlugin;
    if (!plugin) {
      searchError = "请先安装并选择一个 Breeze 漫画源。";
      return;
    }
    const current = ++searchToken;
    if (reset) {
      searching = true;
      loadingMore = false;
      searchError = "";
      searchResults = [];
      multiSections = [];
      searchedKeyword = keyword;
      paging = emptyPaging();
    } else {
      if (loadingMore || searching || paging.hasReachedMax) return;
      loadingMore = true;
    }
    try {
      const result = await breezeSearch(plugin.uuid, keyword, reset ? 1 : paging.page + 1, {}, plugin.home);
      if (current !== searchToken) return;
      if (reset) {
        searchResults = result.items;
      } else {
        const seen = new Set(searchResults.map((comic) => comic.id));
        searchResults = [...searchResults, ...result.items.filter((comic) => !seen.has(comic.id))];
      }
      paging = result.paging;
    } catch (cause) {
      if (current !== searchToken) return;
      if (reset) searchError = breezeErrorMessage(cause);
      else actionError = `加载更多失败：${breezeErrorMessage(cause)}`;
    } finally {
      if (current === searchToken) {
        searching = false;
        loadingMore = false;
      }
    }
  }

  function quickSearch(keyword: string) {
    query = keyword;
    void runSearch(true);
  }

  async function openComic(comic: BreezeComic, sourceUuid?: string) {
    const targetUuid = sourceUuid ?? (isAllMode ? activePlugin?.uuid : selectedUuid);
    const plugin = installedPlugins.find((p) => p.uuid === targetUuid) ?? activePlugin;
    if (!plugin) return;
    if (sourceUuid && !isAllMode) selectedUuid = sourceUuid;
    const current = ++detailToken;
    closeReader();
    selectedComic = comic;
    detailPluginUuid = plugin.uuid;
    detail = null;
    detailError = "";
    detailLoading = true;
    chapterQuery = "";
    chapterReversed = false;
    try {
      const result = await breezeDetail(plugin.uuid, comic.id, comic.extern, plugin.home);
      if (current !== detailToken) return;
      detail = result;
    } catch (cause) {
      if (current === detailToken) detailError = breezeErrorMessage(cause);
    } finally {
      if (current === detailToken) detailLoading = false;
    }
  }

  async function openChapter(chapter: BreezeChapter, replace = false, initialPageIndex = 0) {
    const plugin = detailPlugin;
    const comic = selectedComic;
    if (!plugin || !comic) return;
    const current = ++readerToken;
    readerBusy = chapter.id;
    readError = "";
    try {
      const result = await breezeRead(plugin.uuid, comic.id, chapter.id, chapter.extern, plugin.home);
      if (current !== readerToken) return;
      if (result.pages.length === 0) {
        readError = `章节「${chapter.name}」没有返回可阅读的页面。`;
        return;
      }
      const wasOpen = Boolean(reader);
      if (!replace && wasOpen) return;
      reader = {
        uuid: plugin.uuid,
        comicId: comic.id,
        comicTitle: detail?.title ?? comic.title,
        chapter,
        snapshot: result,
        initialPageIndex: Math.max(0, Math.min(result.pages.length - 1, initialPageIndex)),
      };
      recordBreezeHistory(plugin, comic, chapter, initialPageIndex, result.pages.length);
    } catch (cause) {
      if (current === readerToken) readError = `章节「${chapter.name}」加载失败：${breezeErrorMessage(cause)}`;
    } finally {
      if (current === readerToken) readerBusy = "";
    }
  }

  function startOrResumeDetail() {
    if (!detail || detail.chapters.length === 0) return;
    if (detailLastChapter) {
      void openChapter(detailLastChapter, false, detailHistory?.pageIndex ?? 0);
    } else {
      void openChapter(detail.chapters[0]);
    }
  }

  /** 供外层页面 / Android 返回键处理层级：先关阅读器，再关详情。 */
  export function handleBack(): boolean {
    if (reader) {
      closeReader();
      return true;
    }
    if (selectedComic) {
      closeDetail();
      return true;
    }
    return false;
  }

  function handleWindowKeydown(event: KeyboardEvent) {
    if (reader) return; // 由 BreezeReader 自己处理键盘快捷键与 Esc
    if (event.key === "Escape" && !installBusy && !uninstallBusy && selectedComic) {
      event.preventDefault();
      closeDetail();
    }
  }

  onMount(() => {
    favorites = loadBreezeFavorites();
    void refresh(false);
    void loadRecentHistory();
  });
</script>

<svelte:window onkeydown={handleWindowKeydown} />

{#snippet headerActions()}
  <Button variant="secondary" size="sm" press={onclose}><Icon name="arrowLeft" size={15} />返回漫画</Button>
  <Button variant="secondary" size="sm" press={() => void refresh(true)} loading={catalogLoading}>
    <Icon name="refresh" size={15} />刷新源索引
  </Button>
  <Button variant={managerOpen ? "primary" : "secondary"} size="sm" press={() => (managerOpen = !managerOpen)}>
    <Icon name="layers" size={15} />插件源{installedPlugins.length > 0 ? ` · ${installedPlugins.length}` : ""}
  </Button>
{/snippet}

<PageShell as="div" width="full" ariaLabel="Breeze 漫画源" class="bz-page-shell" labelledBy="bz-page-title">
  <div class="bz-masthead">
    <PageHeader
      id="bz-page-title"
      eyebrow="BREEZE // MANGA ENGINE"
      title="漫画插件源"
      description="跨源并行检索、暗房沉浸阅读器与本地书架，一切插件与图片都在本机安全运行。"
      actions={headerActions}
    />
  </div>

  {#if actionNotice || actionError}
    <div class="bz-flash-row">
      {#if actionNotice}
        <div class="bz-notice" role="status">
          <Icon name="check" size={15} />
          <span>{actionNotice}</span>
          <button type="button" aria-label="关闭提示" onclick={() => (actionNotice = "")}><Icon name="x" size={13} /></button>
        </div>
      {/if}
      {#if actionError}
        <div class="bz-error" role="alert">
          <Icon name="info" size={15} />
          <span>{actionError}</span>
          <button type="button" aria-label="关闭错误提示" onclick={() => (actionError = "")}><Icon name="x" size={13} /></button>
        </div>
      {/if}
    </div>
  {/if}

  {#if showManager}
    <section class="bz-manager" aria-labelledby="bz-manager-title">
      <div class="bz-section-head">
        <div>
          <p class="bz-eyebrow">Community Index</p>
          <h2 id="bz-manager-title">社区漫画源</h2>
          <p class="bz-section-desc">从 Breeze 官方社区索引安装或更新；也支持导入本地 `.cjs` 插件脚本。</p>
        </div>
        <div class="bz-manager-actions">
          {#if updatablePlugins.length > 0}
            <Button variant="primary" size="sm" loading={batchUpdating} press={() => void updateAllPlugins()}>
              全部更新 ({updatablePlugins.length})
            </Button>
          {/if}
          <input
            bind:this={localImportInput}
            type="file"
            accept=".cjs,.js,.mjs"
            hidden
            onchange={handleLocalImport}
          />
          <Button variant="secondary" size="sm" loading={importBusy} press={() => localImportInput?.click()}>
            <Icon name="folder" size={14} />导入本地插件
          </Button>
          <Button variant="quiet" size="sm" press={() => void refresh(true)} loading={catalogLoading}>
            <Icon name="refresh" size={14} />刷新
          </Button>
        </div>
      </div>

      {#if allPlugins.length > 0}
        <div class="bz-catalog-toolbar">
          <label class="bz-catalog-search">
            <Icon name="search" size={14} />
            <input type="search" bind:value={catalogQuery} placeholder="筛选插件名、作者或简介…" aria-label="筛选插件" />
          </label>
          <div class="bz-filter-pills" role="group" aria-label="插件筛选">
            {#each [
              { id: "all", label: `全部 (${allPlugins.length})` },
              { id: "installed", label: `已安装 (${installedPlugins.length})` },
              { id: "updatable", label: `可更新 (${updatablePlugins.length})` },
            ] as pill (pill.id)}
              <button
                type="button"
                class:is-active={catalogFilter === pill.id}
                onclick={() => (catalogFilter = pill.id as "all" | "installed" | "updatable")}
              >{pill.label}</button>
            {/each}
          </div>
        </div>
      {/if}

      {#if catalogError}
        <div class="bz-inline-error" role="alert">社区索引暂时不可用：{catalogError}。已安装的源不受影响，可稍后点「刷新」重试。</div>
      {/if}
      {#if catalogLoading && allPlugins.length === 0}
        <div class="bz-manager-loading" aria-busy="true"><span class="spinner"></span><span>正在拉取社区插件索引…</span></div>
      {:else if allPlugins.length === 0}
        <div class="bz-empty bz-empty-manager">
          <Icon name="layers" size={26} />
          <h3>还没有可用的插件源</h3>
          <p>检查网络后刷新索引；索引通常从 GitHub 缓存或上游仓库获取。</p>
          <Button variant="secondary" press={() => void refresh(true)} loading={catalogLoading}>重新拉取索引</Button>
        </div>
      {:else if filteredCatalog.length === 0}
        <div class="bz-empty bz-empty-inline">
          <p>没有匹配的插件，试试调整筛选条件。</p>
        </div>
      {:else}
        <div class="bz-plugin-grid">
          {#each filteredCatalog as plugin (plugin.uuid)}
            <article class="bz-plugin-card" class:is-installed={plugin.installed}>
              <div class="bz-plugin-avatar" aria-hidden="true">{plugin.name.slice(0, 1).toUpperCase()}</div>
              <div class="bz-plugin-info">
                <div class="bz-plugin-title-row">
                  <h3>{plugin.name}</h3>
                  {#if plugin.version}<span class="bz-version">v{plugin.version}</span>{/if}
                  {#if plugin.installed}<span class="bz-badge">已安装</span>{/if}
                  {#if plugin.hasUpdate}<span class="bz-badge bz-badge-update">可更新</span>{/if}
                </div>
                <p>{plugin.description || "这个插件还没有写简介。"}</p>
                <div class="bz-plugin-meta">
                  {#if plugin.creator}<span>作者 {plugin.creator}</span>{/if}
                  {#if plugin.installed && !isAllMode && activePlugin?.uuid === plugin.uuid}<span class="bz-active-label">当前使用中</span>{/if}
                </div>
              </div>
              <div class="bz-plugin-action">
                {#if plugin.installed}
                  {#if plugin.hasUpdate}
                    <Button
                      variant="primary"
                      size="sm"
                      loading={installBusy === plugin.uuid}
                      disabled={Boolean(installBusy || uninstallBusy)}
                      press={() => void installPlugin(plugin)}
                    >
                      更新{plugin.latestVersion ? ` v${plugin.latestVersion}` : ""}
                    </Button>
                  {/if}
                  <Button
                    variant={uninstallCandidate === plugin.uuid ? "primary" : "quiet"}
                    size="sm"
                    loading={uninstallBusy === plugin.uuid}
                    disabled={Boolean(installBusy)}
                    press={() => void uninstallPlugin(plugin)}
                  >
                    {uninstallCandidate === plugin.uuid ? "确认卸载" : "卸载"}
                  </Button>
                {:else}
                  <Button
                    variant="primary"
                    size="sm"
                    loading={installBusy === plugin.uuid}
                    disabled={Boolean(installBusy || uninstallBusy)}
                    press={() => void installPlugin(plugin)}
                  >
                    <Icon name="download" size={14} />安装
                  </Button>
                {/if}
              </div>
            </article>
          {/each}
        </div>
      {/if}
    </section>
  {/if}

  {#if installedPlugins.length > 0}
    <section class="bz-source-bar" aria-label="已安装的 Breeze 漫画源与搜索">
      <div class="bz-source-tabs" role="group" aria-label="切换漫画源">
        {#if installedPlugins.length >= 2}
          <button
            type="button"
            class="bz-source-tab bz-source-tab-all"
            class:is-active={isAllMode}
            aria-pressed={isAllMode}
            onclick={() => selectPlugin(ALL_SOURCES)}
          >
            <span class="bz-tab-avatar" aria-hidden="true">全</span>
            <span class="bz-tab-name">全部已装源</span>
          </button>
        {/if}
        {#each installedPlugins as plugin (plugin.uuid)}
          <button
            type="button"
            class="bz-source-tab"
            class:is-active={!isAllMode && activePlugin?.uuid === plugin.uuid}
            aria-pressed={!isAllMode && activePlugin?.uuid === plugin.uuid}
            onclick={() => selectPlugin(plugin.uuid)}
          >
            <span class="bz-tab-avatar" aria-hidden="true">{plugin.name.slice(0, 1).toUpperCase()}</span>
            <span class="bz-tab-name">{plugin.name}</span>
          </button>
        {/each}
      </div>
      <form
        class="bz-search"
        aria-label="搜索 Breeze 漫画"
        onsubmit={(event) => {
          event.preventDefault();
          void runSearch(true);
        }}
      >
        <label class="bz-search-field">
          <Icon name="search" size={16} />
          <input
            type="search"
            bind:value={query}
            placeholder={isAllMode ? `在全部 ${installedPlugins.length} 个已装源中并行搜索…` : `在 ${activePlugin?.name ?? "当前源"} 中搜索…`}
            aria-label="搜索漫画"
            autocomplete="off"
            spellcheck="false"
          />
        </label>
        <Button type="submit" variant="primary" disabled={!query.trim() || searching} loading={searching}>搜索</Button>
      </form>
    </section>

    <div class="bz-content">
      {#if selectedComic}
        <article class="bz-detail">
          <button type="button" class="bz-back" onclick={closeDetail}>
            <Icon name="arrowLeft" size={15} />返回列表
          </button>

          {#if detailLoading}
            <div class="bz-status" aria-busy="true"><span class="spinner"></span><span>正在通过 {detailPlugin?.name ?? "漫画源"} 获取详情…</span></div>
          {:else if detailError}
            <div class="bz-empty" role="alert">
              <Icon name="info" size={28} />
              <h2>漫画详情加载失败</h2>
              <p>{detailError}</p>
              <div class="bz-empty-actions">
                <Button variant="primary" press={() => selectedComic && void openComic(selectedComic, detailPluginUuid)}>重试</Button>
                <Button variant="secondary" press={closeDetail}>返回列表</Button>
              </div>
            </div>
          {:else if detail && detailPlugin}
            <header class="bz-detail-hero">
              <div class="bz-detail-backdrop" aria-hidden="true">
                {#key detailPlugin.uuid + detail.id + detail.coverUrl}
                  <BreezeCover
                    uuid={detailPlugin.uuid}
                    src={detail.coverUrl || selectedComic.coverUrl}
                    extern={detail.extern}
                    alt=""
                  />
                {/key}
              </div>
              <div class="bz-detail-scrim" aria-hidden="true"></div>
              <i class="bz-corner tl" aria-hidden="true"></i>
              <i class="bz-corner tr" aria-hidden="true"></i>
              <i class="bz-corner bl" aria-hidden="true"></i>
              <i class="bz-corner br" aria-hidden="true"></i>

              <div class="bz-detail-cover">
                {#key detailPlugin.uuid + detail.id + detail.coverUrl + selectedComic.id}
                  <BreezeCover
                    uuid={detailPlugin.uuid}
                    src={detail.coverUrl || selectedComic.coverUrl}
                    extern={detail.extern}
                    alt={`《${detail.title}》封面`}
                  />
                {/key}
              </div>
              <div class="bz-detail-info">
                <p class="bz-eyebrow">{detailPlugin.name} // COMIC DETAIL</p>
                <h2>{detail.title}</h2>
                {#if detail.creator}<p class="bz-detail-creator">作者 · {detail.creator}</p>{/if}
                {#if detail.description}
                  <p class="bz-detail-desc">{detail.description}</p>
                {:else}
                  <p class="bz-detail-desc is-muted">这个漫画源没有提供简介。</p>
                {/if}
                {#if detail.metadata.length > 0}
                  <dl class="bz-detail-meta">
                    {#each detail.metadata as group}
                      <div>
                        <dt>{group.name}</dt>
                        <dd>{group.values.slice(0, 6).join(" · ")}</dd>
                      </div>
                    {/each}
                  </dl>
                {/if}
                <div class="bz-detail-actions">
                  {#if detail.chapters.length > 0}
                    <Button variant="primary" press={startOrResumeDetail} disabled={Boolean(readerBusy)}>
                      <Icon name="play" size={15} />
                      {detailLastChapter ? `继续阅读 · ${detailLastChapter.name}` : "开始阅读"}
                    </Button>
                  {/if}
                  <Button variant={currentFavorite ? "secondary" : "quiet"} press={handleToggleFavorite}>
                    <Icon name={currentFavorite ? "heartFill" : "heart"} size={15} />
                    {currentFavorite ? "已收藏" : "收藏"}
                  </Button>
                </div>
              </div>
            </header>

            <section class="bz-chapters" aria-labelledby="bz-chapters-title">
              <div class="bz-section-head bz-chapters-head">
                <div>
                  <p class="bz-eyebrow">Chapters</p>
                  <h3 id="bz-chapters-title">章节 <span>{detail.chapters.length}</span></h3>
                </div>
                <div class="bz-chapter-tools">
                  {#if detail.chapters.length > 10}
                    <label class="bz-chapter-search">
                      <Icon name="search" size={13} />
                      <input type="search" bind:value={chapterQuery} placeholder="筛选章节…" aria-label="筛选详情章节" />
                    </label>
                  {/if}
                  {#if detail.chapters.length > 1}
                    <button
                      type="button"
                      class="bz-order-btn"
                      onclick={() => (chapterReversed = !chapterReversed)}
                    >{chapterReversed ? "倒序" : "正序"}</button>
                  {/if}
                  {#if readerBusy}<span class="bz-chapter-loading" role="status"><span class="spinner small"></span>正在打开章节…</span>{/if}
                </div>
              </div>
              {#if readError && !reader}
                <div class="bz-inline-error" role="alert">{readError}</div>
              {/if}
              {#if detail.chapters.length === 0}
                <div class="bz-empty bz-empty-inline">
                  <Icon name="book" size={24} />
                  <h4>暂无可阅读章节</h4>
                  <p>此源返回了空的章节列表，可以稍后再试或换一个漫画源。</p>
                </div>
              {:else if visibleChapters.length === 0}
                <div class="bz-empty bz-empty-inline">
                  <p>没有匹配“{chapterQuery}”的章节。</p>
                </div>
              {:else}
                <div class="bz-chapter-grid">
                  {#each visibleChapters as chapter (chapter.id)}
                    {@const isLast = detailLastChapter?.id === chapter.id}
                    <button
                      type="button"
                      class="bz-chapter"
                      class:is-last={isLast}
                      data-breeze-chapter={chapter.id}
                      disabled={Boolean(readerBusy)}
                      onclick={() => void openChapter(chapter, false, isLast ? (detailHistory?.pageIndex ?? 0) : 0)}
                    >
                      <span class="bz-chapter-name">{chapter.name}</span>
                      {#if readerBusy === chapter.id}
                        <span class="chapter-busy"><span class="spinner small"></span>加载中</span>
                      {:else if isLast}
                        <span class="bz-last-badge">上次</span>
                      {:else}
                        <Icon name="chevronRight" size={14} />
                      {/if}
                    </button>
                  {/each}
                </div>
              {/if}
            </section>
          {/if}
        </article>
      {:else if isAllMode && searchedKeyword}
        <div class="bz-results-head">
          <div>
            <p class="bz-eyebrow">Cross-Source Search</p>
            <h2>“{searchedKeyword}”的跨源搜索</h2>
          </div>
          <span class="bz-count">共命中 {multiTotalResults} 部</span>
        </div>
        <div class="bz-multi-sections">
          {#each multiSections as section (section.plugin.uuid)}
            <section class="bz-multi-section">
              <header class="bz-multi-head">
                <div class="bz-multi-title">
                  <h3>{section.plugin.name}</h3>
                  <span class={`bz-status-pill is-${section.status}`}>
                    {#if section.status === "pending"}检索中…
                    {:else if section.status === "ok"}{section.items.length} 条结果
                    {:else if section.status === "empty"}无结果
                    {:else}失败{/if}
                  </span>
                </div>
                {#if section.status === "error"}
                  <Button variant="quiet" size="sm" press={() => void retryMultiSource(section.plugin.uuid)}>重试</Button>
                {/if}
              </header>
              {#if section.status === "error"}
                <div class="bz-inline-error">{section.error}</div>
              {:else if section.items.length > 0}
                <div class="bz-results-grid">
                  {#each section.items as comic (section.plugin.uuid + comic.id)}
                    <button
                      type="button"
                      class="bz-card"
                      aria-label={`查看《${comic.title}》的详情`}
                      onclick={() => void openComic(comic, section.plugin.uuid)}
                    >
                      <span class="bz-card-cover">
                        {#key section.plugin.uuid + comic.id + comic.coverUrl}
                          <BreezeCover
                            uuid={section.plugin.uuid}
                            src={comic.coverUrl}
                            extern={comic.extern}
                            alt={`《${comic.title}》封面`}
                          />
                        {/key}
                        <span class="bz-card-source-pill">{section.plugin.name}</span>
                      </span>
                      <span class="bz-card-body">
                        <span class="bz-card-title">{comic.title}</span>
                        {#if comic.subtitle}<span class="bz-card-subtitle">{comic.subtitle}</span>{/if}
                      </span>
                    </button>
                  {/each}
                </div>
              {/if}
            </section>
          {/each}
        </div>
      {:else if searching}
        <div class="bz-status" aria-busy="true"><span class="spinner"></span><span>正在通过 {activePlugin?.name ?? "漫画源"} 搜索…</span></div>
      {:else if searchError && !searchedKeyword}
        <div class="bz-empty" role="alert">
          <Icon name="info" size={28} />
          <h2>搜索没有发起</h2>
          <p>{searchError}</p>
        </div>
      {:else if searchedKeyword}
        <div class="bz-results-head">
          <div>
            <p class="bz-eyebrow">Search Results</p>
            <h2>“{searchedKeyword}”的搜索结果</h2>
          </div>
          <span class="bz-count">
            已显示 {searchResults.length}{#if paging.total > searchResults.length} / 共 {paging.total}{/if} 部
          </span>
        </div>
        {#if searchError}
          <div class="bz-empty" role="alert">
            <Icon name="info" size={28} />
            <h2>搜索失败</h2>
            <p>{searchError}</p>
            <div class="bz-empty-actions">
              <Button variant="primary" press={() => void runSearch(true)}>重试</Button>
              <Button variant="secondary" press={() => (managerOpen = true)}>查看其他漫画源</Button>
            </div>
          </div>
        {:else if searchResults.length === 0}
          <div class="bz-empty">
            <Icon name="search" size={28} />
            <h2>没有找到匹配的漫画</h2>
            <p>换一个关键词试试，或者在「插件源」里安装、切换其他漫画源。</p>
            <Button variant="secondary" press={() => (managerOpen = true)}>查看其他漫画源</Button>
          </div>
        {:else}
          <div class="bz-results-grid">
            {#each searchResults as comic (comic.id)}
              <button
                type="button"
                class="bz-card"
                aria-label={`查看《${comic.title}》的详情`}
                onclick={() => void openComic(comic)}
              >
                <span class="bz-card-cover">
                  {#key (activePlugin?.uuid ?? "") + comic.id + comic.coverUrl}
                    <BreezeCover
                      uuid={activePlugin?.uuid ?? ""}
                      src={comic.coverUrl}
                      extern={comic.extern}
                      alt={`《${comic.title}》封面`}
                    />
                  {/key}
                </span>
                <span class="bz-card-body">
                  <span class="bz-card-title">{comic.title}</span>
                  {#if comic.subtitle}<span class="bz-card-subtitle">{comic.subtitle}</span>{/if}
                  {#if comic.metadata.length > 0}
                    <span class="bz-card-tags">
                      {#each comic.metadata.slice(0, 2) as group}
                        <span>{group.values.slice(0, 2).join(" · ")}</span>
                      {/each}
                    </span>
                  {/if}
                </span>
              </button>
            {/each}
          </div>
          {#if !paging.hasReachedMax}
            <div class="bz-more">
              <Button variant="secondary" loading={loadingMore} disabled={searching} press={() => void runSearch(false)}>
                加载更多
              </Button>
            </div>
          {/if}
        {/if}
      {:else}
        <div class="bz-welcome">
          <div class="bz-welcome-glow" aria-hidden="true"></div>
          <div class="bz-welcome-mark" aria-hidden="true"><Icon name="book" size={34} /></div>
          <div class="bz-welcome-copy">
            <p class="bz-eyebrow">INSTALLED // {installedPlugins.length} {installedPlugins.length > 1 ? "SOURCES" : "SOURCE"}</p>
            <h2>{isAllMode ? "跨源并行检索，一键直达沉浸阅读" : `用 ${activePlugin?.name ?? "Breeze 插件"} 找一本漫画`}</h2>
            <p>支持条漫 / 单页 / 双页三种暗房阅读模式、RTL 翻页、章节抽屉与精确页码续读。</p>
            {#if !isAllMode && activePlugin?.description}<p class="bz-welcome-desc">{activePlugin.description}</p>{/if}
            <div class="bz-hot-pills" aria-label="热门搜索">
              {#each HOT_KEYWORDS as kw (kw)}
                <button type="button" class="bz-hot-pill" onclick={() => quickSearch(kw)}>{kw}</button>
              {/each}
            </div>
            <div class="bz-welcome-actions">
              <Button variant="secondary" press={() => (managerOpen = true)}><Icon name="layers" size={15} />管理漫画源</Button>
            </div>
          </div>
        </div>

        {#if recentHistory.length > 0}
          <section class="bz-shelf-section" aria-label="继续阅读">
            <div class="bz-shelf-head">
              <div>
                <p class="bz-eyebrow">CONTINUE READING</p>
                <h3>继续阅读</h3>
              </div>
              <span class="bz-count">{recentHistory.length} 本最近</span>
            </div>
            <div class="bz-continue-rail">
              {#each recentHistory as item (item.id)}
                {@const srcUuid = item.sourceId.replace(/^breeze:/, "")}
                <button type="button" class="bz-continue-card" onclick={() => void resumeRecent(item)}>
                  <span class="bz-continue-cover">
                    {#if item.cover}
                      <BreezeCover uuid={srcUuid} src={item.cover} extern={{}} alt={item.title} />
                    {:else}
                      <span class="bz-continue-placeholder">{item.title.slice(0, 1)}</span>
                    {/if}
                    <span class="bz-continue-source">{pluginNameByUuid(srcUuid)}</span>
                    {#if item.pageIndex > 0}
                      <span class="bz-continue-progress">P.{item.pageIndex + 1}</span>
                    {/if}
                  </span>
                  <span class="bz-continue-meta">
                    <strong>{item.title}</strong>
                    <small>{item.chapterTitle || "继续阅读"}</small>
                  </span>
                </button>
              {/each}
            </div>
          </section>
        {/if}

        {#if favorites.length > 0}
          <section class="bz-shelf-section" aria-label="我的书架">
            <div class="bz-shelf-head">
              <div>
                <p class="bz-eyebrow">BOOKSHELF</p>
                <h3>我的书架</h3>
              </div>
              <span class="bz-count">{favorites.length} 部收藏</span>
            </div>
            <div class="bz-results-grid">
              {#each favorites as item (item.key)}
                <div class="bz-fav-wrap">
                  <button type="button" class="bz-card" onclick={() => void openFavorite(item)}>
                    <span class="bz-card-cover">
                      <BreezeCover uuid={item.uuid} src={item.coverUrl} extern={item.extern} alt={`《${item.title}》封面`} />
                      <span class="bz-card-source-pill">{item.pluginName || pluginNameByUuid(item.uuid)}</span>
                    </span>
                    <span class="bz-card-body">
                      <span class="bz-card-title">{item.title}</span>
                      {#if item.creator}<span class="bz-card-subtitle">{item.creator}</span>{/if}
                    </span>
                  </button>
                  <button
                    type="button"
                    class="bz-fav-remove"
                    aria-label={`取消收藏《${item.title}》`}
                    onclick={() => removeFavoriteItem(item)}
                  ><Icon name="x" size={12} /></button>
                </div>
              {/each}
            </div>
          </section>
        {/if}
      {/if}
    </div>
  {/if}
</PageShell>

{#if reader}
  <BreezeReader
    uuid={reader.uuid}
    comicId={reader.comicId}
    comicTitle={reader.comicTitle}
    chapter={reader.chapter}
    chapters={detail?.chapters ?? []}
    pages={reader.snapshot.pages}
    initialPageIndex={reader.initialPageIndex}
    busy={Boolean(readerBusy)}
    errorMessage={readError}
    onClose={closeReader}
    onSelectChapter={(target) => void openChapter(target, true, 0)}
    onPageChange={handleReaderPageChange}
    onDismissError={() => (readError = "")}
  />
{/if}

<style>
  :global(.bz-page-shell) {
    --bz-card: var(--v2-color-surface-raised, #161a26);
    --bz-line: var(--v2-color-border, rgba(240, 237, 230, 0.12));
    --bz-soft: var(--v2-color-surface-subtle, rgba(240, 237, 230, 0.06));
  }
  :global(.bz-page-shell .v2-page-shell__inner) { max-width: 1420px; padding: 28px clamp(16px, 3.2vw, 44px) 80px; }
  .bz-masthead {
    padding-bottom: 18px;
    border-bottom: 1px solid var(--bz-line);
    position: relative;
  }
  .bz-masthead::after {
    content: "";
    position: absolute;
    left: 0;
    bottom: -1px;
    width: 120px;
    height: 2px;
    background: var(--accent, #e8557f);
  }
  .bz-eyebrow {
    margin: 0 0 4px;
    color: var(--accent, #e8557f);
    font: 700 10.5px/1 var(--font-mono, monospace);
    letter-spacing: 0.14em;
    text-transform: uppercase;
  }
  h2, h3, h4, p { margin: 0; }
  button { font-family: inherit; }

  .bz-flash-row { display: flex; flex-direction: column; gap: 8px; margin-top: 16px; }
  .bz-notice, .bz-error {
    display: flex; align-items: flex-start; gap: 9px; padding: 10px 12px;
    border: 1px solid var(--bz-line); border-radius: 8px; font-size: 13px; line-height: 1.5;
  }
  .bz-notice { background: color-mix(in srgb, var(--accent, #e8557f) 10%, transparent); color: var(--v2-color-text); }
  .bz-error { background: color-mix(in srgb, #e87c7c 10%, transparent); border-color: color-mix(in srgb, #e87c7c 34%, transparent); color: var(--v2-color-text); }
  .bz-notice > span, .bz-error > span { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .bz-notice > button, .bz-error > button { flex: 0 0 auto; display: inline-grid; place-items: center; padding: 2px; border: 0; background: transparent; color: var(--v2-color-text-muted); cursor: pointer; }

  .bz-manager {
    margin-top: 22px; padding: 22px; border: 1px solid var(--bz-line);
    border-radius: 14px; background: var(--bz-card);
  }
  .bz-section-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; flex-wrap: wrap; }
  .bz-section-head h2 { font-size: 20px; font-weight: 700; letter-spacing: -0.02em; color: var(--v2-color-text); }
  .bz-section-head h3 { font-size: 17px; font-weight: 650; color: var(--v2-color-text); }
  .bz-section-head h3 span { margin-left: 5px; color: var(--v2-color-text-muted); font-size: 13px; font-weight: 500; }
  .bz-section-desc { margin-top: 4px; color: var(--v2-color-text-secondary); font-size: 13px; line-height: 1.55; }
  .bz-manager-actions { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }

  .bz-catalog-toolbar {
    display: flex; align-items: center; justify-content: space-between; gap: 12px; flex-wrap: wrap;
    margin-top: 16px; padding-top: 14px; border-top: 1px solid var(--bz-line);
  }
  .bz-catalog-search {
    display: flex; align-items: center; gap: 8px; min-width: 220px; flex: 1 1 260px; max-width: 400px;
    padding: 0 11px; border: 1px solid var(--bz-line); border-radius: 8px; background: rgba(0, 0, 0, 0.2);
    color: var(--v2-color-text-muted);
  }
  .bz-catalog-search input { width: 100%; height: 34px; border: 0; outline: 0; background: transparent; color: var(--v2-color-text); font: inherit; font-size: 12.5px; }
  .bz-filter-pills { display: flex; flex-wrap: wrap; gap: 6px; }
  .bz-filter-pills button {
    padding: 5px 11px; border: 1px solid var(--bz-line); border-radius: 999px;
    background: transparent; color: var(--v2-color-text-secondary); font-size: 12px; cursor: pointer;
    transition: border-color 140ms ease, background 140ms ease, color 140ms ease;
  }
  .bz-filter-pills button.is-active {
    border-color: var(--accent, #e8557f);
    background: color-mix(in srgb, var(--accent, #e8557f) 14%, transparent);
    color: var(--v2-color-text);
  }

  .bz-inline-error { margin-top: 12px; padding: 9px 11px; border: 1px solid color-mix(in srgb, #e87c7c 30%, transparent); border-radius: 6px; background: color-mix(in srgb, #e87c7c 8%, transparent); color: var(--v2-color-text-secondary); font-size: 12px; line-height: 1.55; overflow-wrap: anywhere; }
  .bz-manager-loading, .bz-status { display: flex; align-items: center; justify-content: center; gap: 10px; min-height: 220px; padding: 28px; color: var(--v2-color-text-secondary); font-size: 13px; }
  .bz-plugin-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(310px, 1fr)); gap: 12px; margin-top: 16px; }
  .bz-plugin-card {
    display: flex; align-items: flex-start; gap: 12px; padding: 14px;
    border: 1px solid var(--bz-line); border-radius: 10px;
    background: color-mix(in srgb, var(--v2-color-surface) 74%, transparent);
    transition: border-color 140ms ease;
  }
  .bz-plugin-card.is-installed { border-color: color-mix(in srgb, var(--accent, #e8557f) 44%, var(--bz-line)); }
  .bz-plugin-avatar, .bz-tab-avatar {
    flex: 0 0 auto; display: grid; place-items: center; width: 38px; height: 38px; border-radius: 9px;
    background: color-mix(in srgb, var(--accent, #e8557f) 20%, var(--v2-color-surface));
    color: var(--accent, #e8557f); font-size: 15px; font-weight: 700;
  }
  .bz-tab-avatar { width: 22px; height: 22px; border-radius: 5px; font-size: 11px; }
  .bz-plugin-info { flex: 1; min-width: 0; }
  .bz-plugin-title-row { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .bz-plugin-title-row h3 { font-size: 14px; font-weight: 650; color: var(--v2-color-text); }
  .bz-version { padding: 1px 6px; border: 1px solid var(--bz-line); border-radius: 999px; color: var(--v2-color-text-muted); font-size: 10px; line-height: 1.5; font-variant-numeric: tabular-nums; }
  .bz-badge { padding: 1px 6px; border-radius: 999px; background: color-mix(in srgb, var(--accent, #e8557f) 18%, transparent); color: var(--accent, #e8557f); font-size: 10px; line-height: 1.5; }
  .bz-badge-update { background: rgba(74, 222, 128, 0.16); color: #4ade80; }
  .bz-plugin-info p { margin-top: 5px; color: var(--v2-color-text-secondary); font-size: 12px; line-height: 1.55; display: -webkit-box; -webkit-line-clamp: 3; line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden; }
  .bz-plugin-meta { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 6px; color: var(--v2-color-text-muted); font-size: 11px; }
  .bz-active-label { color: var(--accent, #e8557f); }
  .bz-plugin-action { flex: 0 0 auto; align-self: center; display: flex; align-items: center; gap: 6px; }
  .bz-empty-manager { min-height: 170px; padding-block: 22px; }

  .bz-source-bar { display: flex; flex-direction: column; gap: 14px; margin-top: 22px; }
  .bz-source-tabs { display: flex; gap: 8px; flex-wrap: wrap; }
  .bz-source-tab {
    display: inline-flex; align-items: center; gap: 7px; padding: 5px 13px 5px 6px;
    border: 1px solid var(--bz-line); border-radius: 999px; background: transparent;
    color: var(--v2-color-text-secondary); font-size: 12px; cursor: pointer;
    transition: border-color 140ms ease, background 140ms ease, color 140ms ease;
  }
  .bz-source-tab:hover { border-color: var(--border-hover, rgba(255, 255, 255, 0.24)); color: var(--v2-color-text); }
  .bz-source-tab.is-active {
    border-color: color-mix(in srgb, var(--accent, #e8557f) 60%, var(--bz-line));
    background: color-mix(in srgb, var(--accent, #e8557f) 14%, transparent);
    color: var(--v2-color-text);
  }
  .bz-tab-name { max-width: 170px; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .bz-search { display: flex; align-items: stretch; gap: 8px; max-width: 780px; }
  .bz-search-field {
    flex: 1; min-width: 0; display: flex; align-items: center; gap: 10px;
    padding: 0 15px; border: 1px solid var(--bz-line); border-radius: 10px;
    background: var(--v2-color-surface, #11151f); color: var(--v2-color-text-muted);
    transition: border-color 140ms ease, box-shadow 140ms ease;
  }
  .bz-search-field:focus-within {
    border-color: var(--accent, #e8557f);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent, #e8557f) 20%, transparent);
  }
  .bz-search-field input { min-width: 0; width: 100%; height: 44px; border: 0; outline: 0; background: transparent; color: var(--v2-color-text); font: inherit; font-size: 14px; }

  .bz-content { margin-top: 24px; }
  .bz-results-head, .bz-shelf-head { display: flex; align-items: flex-end; justify-content: space-between; gap: 12px; flex-wrap: wrap; margin-bottom: 14px; }
  .bz-results-head h2 { font-size: clamp(18px, 2vw, 24px); font-weight: 700; letter-spacing: -0.02em; color: var(--v2-color-text); overflow-wrap: anywhere; }
  .bz-shelf-head h3 { font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", Georgia, serif); font-size: 20px; font-weight: 600; color: var(--v2-color-text); }
  .bz-count { color: var(--v2-color-text-muted); font-size: 12px; font-variant-numeric: tabular-nums; }

  .bz-multi-sections { display: grid; gap: 26px; }
  .bz-multi-head { display: flex; align-items: center; justify-content: space-between; gap: 10px; margin-bottom: 12px; padding-bottom: 8px; border-bottom: 1px solid var(--bz-line); }
  .bz-multi-title { display: flex; align-items: center; gap: 10px; }
  .bz-multi-title h3 { font-size: 16px; font-weight: 650; }
  .bz-status-pill { padding: 2px 8px; border-radius: 999px; font-size: 11px; border: 1px solid var(--bz-line); color: var(--v2-color-text-muted); }
  .bz-status-pill.is-ok { border-color: rgba(74, 222, 128, 0.45); color: #4ade80; }
  .bz-status-pill.is-error { border-color: rgba(248, 113, 113, 0.45); color: #fca5a5; }

  .bz-results-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(172px, 1fr)); gap: 18px 16px; }
  .bz-card {
    position: relative; display: flex; flex-direction: column; width: 100%; padding: 0;
    border: 1px solid var(--bz-line); border-radius: 10px; overflow: hidden;
    background: var(--bz-card); color: inherit; text-align: left; cursor: pointer;
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.06);
    transition: transform 180ms ease, border-color 180ms ease, box-shadow 180ms ease;
  }
  .bz-card:hover {
    transform: translateY(-3px);
    border-color: color-mix(in srgb, var(--accent, #e8557f) 60%, var(--bz-line));
    box-shadow: 0 14px 32px rgba(0, 0, 0, 0.35);
  }
  .bz-card:hover :global(.bz-cover img) { transform: scale(1.04); }
  .bz-card-cover { position: relative; display: block; width: 100%; aspect-ratio: 5 / 7; overflow: hidden; }
  .bz-card-source-pill {
    position: absolute; top: 8px; left: 8px; padding: 2px 7px; border-radius: 999px;
    background: rgba(7, 9, 15, 0.78); border: 1px solid rgba(255, 255, 255, 0.14);
    backdrop-filter: blur(8px); color: #f2f4f8; font-size: 10px; font-weight: 600;
  }
  .bz-card-body { display: flex; flex-direction: column; gap: 4px; padding: 10px 11px 12px; min-width: 0; }
  .bz-card-title { color: var(--v2-color-text); font-size: 13px; font-weight: 650; line-height: 1.4; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; overflow-wrap: anywhere; }
  .bz-card-subtitle { color: var(--v2-color-text-secondary); font-size: 11px; line-height: 1.4; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .bz-card-tags { display: flex; gap: 5px; flex-wrap: wrap; margin-top: 3px; }
  .bz-card-tags span { max-width: 100%; padding: 1px 5px; border-radius: 4px; background: var(--bz-soft); color: var(--v2-color-text-muted); font-size: 10px; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .bz-fav-wrap { position: relative; }
  .bz-fav-remove {
    position: absolute; top: 8px; right: 8px; z-index: 2;
    display: grid; place-items: center; width: 24px; height: 24px;
    border: 1px solid rgba(255, 255, 255, 0.2); border-radius: 50%;
    background: rgba(7, 9, 15, 0.8); color: #f2f4f8; cursor: pointer;
    opacity: 0; transition: opacity 140ms ease, background 140ms ease;
  }
  .bz-fav-wrap:hover .bz-fav-remove, .bz-fav-remove:focus-visible { opacity: 1; }
  .bz-fav-remove:hover { background: var(--accent, #e8557f); border-color: var(--accent, #e8557f); }

  .bz-more { display: flex; justify-content: center; padding: 24px 0 4px; }
  .bz-empty { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 10px; min-height: 240px; padding: 32px 20px; border: 1px dashed var(--bz-line); border-radius: 12px; color: var(--v2-color-text-secondary); text-align: center; }
  .bz-empty h2, .bz-empty h3, .bz-empty h4 { color: var(--v2-color-text); font-weight: 650; }
  .bz-empty p { max-width: 56ch; font-size: 13px; line-height: 1.65; }
  .bz-empty-actions { display: flex; gap: 8px; flex-wrap: wrap; justify-content: center; }
  .bz-empty-inline { min-height: 130px; padding: 20px 16px; }

  .bz-welcome {
    position: relative; overflow: hidden; display: flex; align-items: flex-start; gap: 22px;
    padding: clamp(24px, 4vw, 38px); border: 1px solid var(--bz-line); border-radius: 16px;
    background: linear-gradient(135deg, color-mix(in srgb, var(--accent, #e8557f) 14%, var(--bz-card)), var(--bz-card) 58%);
  }
  .bz-welcome-glow {
    position: absolute; top: -60px; right: -60px; width: 280px; height: 280px; border-radius: 50%;
    background: radial-gradient(circle, color-mix(in srgb, var(--accent, #e8557f) 26%, transparent), transparent 70%);
    pointer-events: none;
  }
  .bz-welcome-mark {
    position: relative; z-index: 1; flex: 0 0 auto; display: grid; place-items: center; width: 68px; height: 68px;
    border: 1px solid color-mix(in srgb, var(--accent, #e8557f) 45%, var(--bz-line));
    border-radius: 18px; color: var(--accent, #e8557f);
    background: color-mix(in srgb, var(--accent, #e8557f) 10%, transparent);
  }
  .bz-welcome-copy { position: relative; z-index: 1; min-width: 0; }
  .bz-welcome-copy h2 {
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", Georgia, serif);
    color: var(--v2-color-text); font-size: clamp(22px, 2.8vw, 32px); font-weight: 600; letter-spacing: -0.02em;
  }
  .bz-welcome-copy > p:not(.bz-eyebrow) { max-width: 66ch; margin-top: 9px; color: var(--v2-color-text-secondary); font-size: 13.5px; line-height: 1.7; }
  .bz-welcome-copy .bz-welcome-desc { color: var(--v2-color-text-muted) !important; font-size: 12px !important; }
  .bz-hot-pills { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 16px; }
  .bz-hot-pill {
    padding: 5px 12px; border: 1px solid color-mix(in srgb, var(--accent, #e8557f) 32%, var(--bz-line));
    border-radius: 999px; background: rgba(7, 9, 15, 0.35); color: var(--v2-color-text);
    font-size: 12px; cursor: pointer; transition: border-color 140ms ease, background 140ms ease;
  }
  .bz-hot-pill:hover { border-color: var(--accent, #e8557f); background: color-mix(in srgb, var(--accent, #e8557f) 18%, transparent); }
  .bz-welcome-actions { display: flex; gap: 8px; flex-wrap: wrap; margin-top: 16px; }

  .bz-shelf-section { margin-top: 28px; }
  .bz-continue-rail {
    display: grid; grid-template-columns: repeat(auto-fill, minmax(156px, 1fr)); gap: 14px;
  }
  .bz-continue-card {
    display: flex; flex-direction: column; padding: 0; border: 1px solid var(--bz-line); border-radius: 10px;
    overflow: hidden; background: var(--bz-card); color: inherit; text-align: left; cursor: pointer;
    transition: transform 160ms ease, border-color 160ms ease;
  }
  .bz-continue-card:hover { transform: translateY(-2px); border-color: var(--accent, #e8557f); }
  .bz-continue-cover { position: relative; display: block; width: 100%; aspect-ratio: 5 / 7; overflow: hidden; background: var(--bz-soft); }
  .bz-continue-placeholder { display: grid; place-items: center; height: 100%; font-size: 28px; font-weight: 700; color: var(--v2-color-text-muted); }
  .bz-continue-source {
    position: absolute; top: 7px; left: 7px; padding: 2px 6px; border-radius: 4px;
    background: rgba(7, 9, 15, 0.78); color: #f2f4f8; font-size: 10px;
  }
  .bz-continue-progress {
    position: absolute; right: 7px; bottom: 7px; padding: 2px 6px; border-radius: 4px;
    background: var(--accent, #e8557f); color: #fff; font: 700 10px/1.2 var(--font-mono, monospace);
  }
  .bz-continue-meta { display: flex; flex-direction: column; gap: 3px; padding: 9px 10px 11px; }
  .bz-continue-meta strong { font-size: 12.5px; color: var(--v2-color-text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .bz-continue-meta small { font-size: 11px; color: var(--v2-color-text-muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

  .bz-detail .bz-back { display: inline-flex; align-items: center; gap: 6px; padding: 4px 0; border: 0; background: transparent; color: var(--v2-color-text-secondary); font-size: 12.5px; cursor: pointer; }
  .bz-detail .bz-back:hover { color: var(--v2-color-text); }
  .bz-detail-hero {
    position: relative; overflow: hidden; display: flex; align-items: flex-start;
    gap: clamp(18px, 3vw, 38px); margin-top: 14px; padding: clamp(22px, 3vw, 34px);
    border: 1px solid var(--bz-line); border-radius: 16px; background: var(--bz-card);
  }
  .bz-detail-backdrop {
    position: absolute; inset: -30px; z-index: 0; opacity: 0.32;
    filter: blur(28px) saturate(1.2); transform: scale(1.1); pointer-events: none;
  }
  .bz-detail-backdrop :global(.bz-cover), .bz-detail-backdrop :global(img) { width: 100%; height: 100%; object-fit: cover; }
  .bz-detail-scrim {
    position: absolute; inset: 0; z-index: 1; pointer-events: none;
    background: linear-gradient(90deg, rgba(11, 14, 20, 0.9) 0%, rgba(11, 14, 20, 0.72) 55%, rgba(11, 14, 20, 0.88) 100%);
  }
  .bz-corner { position: absolute; z-index: 2; width: 14px; height: 14px; pointer-events: none; }
  .bz-corner.tl { top: 10px; left: 10px; border-top: 1.5px solid var(--accent, #e8557f); border-left: 1.5px solid var(--accent, #e8557f); }
  .bz-corner.tr { top: 10px; right: 10px; border-top: 1.5px solid var(--accent, #e8557f); border-right: 1.5px solid var(--accent, #e8557f); }
  .bz-corner.bl { bottom: 10px; left: 10px; border-bottom: 1.5px solid var(--accent, #e8557f); border-left: 1.5px solid var(--accent, #e8557f); }
  .bz-corner.br { bottom: 10px; right: 10px; border-bottom: 1.5px solid var(--accent, #e8557f); border-right: 1.5px solid var(--accent, #e8557f); }

  .bz-detail-cover {
    position: relative; z-index: 2; flex: 0 0 auto; width: min(30vw, 224px); aspect-ratio: 5 / 7;
    border-radius: 10px; overflow: hidden; box-shadow: 0 18px 42px rgba(0, 0, 0, 0.52);
    border: 1px solid rgba(255, 255, 255, 0.14);
  }
  .bz-detail-info { position: relative; z-index: 2; flex: 1; min-width: 0; }
  .bz-detail-info h2 {
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", Georgia, serif);
    font-size: clamp(26px, 3.4vw, 44px); font-weight: 600; letter-spacing: -0.025em; line-height: 1.16;
    color: var(--v2-color-text); overflow-wrap: anywhere;
  }
  .bz-detail-creator { margin-top: 8px; color: var(--accent, #e8557f); font-size: 13.5px; font-weight: 550; }
  .bz-detail-desc { margin-top: 14px; max-width: 72ch; color: var(--v2-color-text-secondary); font-size: 13px; line-height: 1.8; white-space: pre-line; overflow-wrap: anywhere; }
  .bz-detail-desc.is-muted { color: var(--v2-color-text-muted); }
  .bz-detail-meta { display: flex; flex-wrap: wrap; gap: 8px; margin: 16px 0 0; }
  .bz-detail-meta > div { padding: 6px 10px; border: 1px solid var(--bz-line); border-radius: 6px; background: rgba(7, 9, 15, 0.45); backdrop-filter: blur(8px); }
  .bz-detail-meta dt { display: inline; margin-right: 6px; color: var(--v2-color-text-muted); font-size: 10px; text-transform: uppercase; letter-spacing: 0.06em; }
  .bz-detail-meta dd { display: inline; margin: 0; color: var(--v2-color-text-secondary); font-size: 11px; }
  .bz-detail-actions { display: flex; flex-wrap: wrap; gap: 10px; margin-top: 20px; }

  .bz-chapters { margin-top: 26px; }
  .bz-chapters-head { margin-bottom: 12px; align-items: center; }
  .bz-chapter-tools { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .bz-chapter-search {
    display: flex; align-items: center; gap: 6px; padding: 0 9px;
    border: 1px solid var(--bz-line); border-radius: 7px; background: var(--bz-card);
    color: var(--v2-color-text-muted);
  }
  .bz-chapter-search input { width: 150px; height: 30px; border: 0; outline: 0; background: transparent; color: var(--v2-color-text); font: inherit; font-size: 12px; }
  .bz-order-btn {
    min-height: 30px; padding: 0 11px; border: 1px solid var(--bz-line); border-radius: 7px;
    background: var(--bz-card); color: var(--v2-color-text-secondary); font-size: 12px; cursor: pointer;
  }
  .bz-order-btn:hover { border-color: var(--accent, #e8557f); color: var(--v2-color-text); }
  .bz-chapter-loading { display: inline-flex; align-items: center; gap: 7px; color: var(--v2-color-text-secondary); font-size: 12px; }
  .bz-chapter-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); gap: 8px; margin-top: 12px; }
  .bz-chapter {
    display: flex; align-items: center; justify-content: space-between; gap: 10px; min-height: 44px; padding: 9px 12px;
    border: 1px solid var(--bz-line); border-radius: 8px; background: var(--bz-card);
    color: var(--v2-color-text-secondary); font-size: 13px; text-align: left; cursor: pointer;
    transition: border-color 140ms ease, color 140ms ease, background 140ms ease;
  }
  .bz-chapter:hover:not(:disabled) {
    border-color: color-mix(in srgb, var(--accent, #e8557f) 55%, var(--bz-line));
    background: color-mix(in srgb, var(--accent, #e8557f) 9%, var(--bz-card));
    color: var(--v2-color-text);
  }
  .bz-chapter.is-last {
    border-color: color-mix(in srgb, var(--accent, #e8557f) 65%, var(--bz-line));
    background: color-mix(in srgb, var(--accent, #e8557f) 12%, var(--bz-card));
    color: var(--v2-color-text);
  }
  .bz-last-badge {
    flex: 0 0 auto; padding: 2px 6px; border-radius: 4px;
    background: var(--accent, #e8557f); color: #fff; font-size: 10px; font-weight: 700;
  }
  .bz-chapter:disabled { opacity: 0.62; cursor: wait; }
  .bz-chapter-name { min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .chapter-busy { flex: 0 0 auto; display: inline-flex; align-items: center; gap: 5px; font-size: 11px; }

  .spinner { flex: 0 0 auto; width: 18px; height: 18px; border: 2px solid color-mix(in srgb, var(--v2-color-text) 16%, transparent); border-top-color: var(--accent, #e8557f); border-radius: 999px; animation: bz-spin 700ms linear infinite; }
  .spinner.small { width: 12px; height: 12px; border-width: 1.5px; }
  @keyframes bz-spin { to { transform: rotate(360deg); } }

  @media (max-width: 760px) {
    .bz-results-grid { grid-template-columns: repeat(auto-fill, minmax(142px, 1fr)); gap: 14px 10px; }
    .bz-plugin-grid { grid-template-columns: 1fr; }
    .bz-detail-hero { padding: 18px; gap: 16px; }
    .bz-detail-cover { width: min(34vw, 150px); }
    .bz-welcome { padding: 20px; gap: 14px; }
    .bz-welcome-mark { width: 46px; height: 46px; border-radius: 11px; }
  }
  @media (max-width: 480px) {
    .bz-search { flex-direction: column; }
    .bz-search > :global(.ui-button) { align-self: flex-end; }
    .bz-detail-hero { flex-direction: column; align-items: center; text-align: center; }
    .bz-detail-info { text-align: center; }
    .bz-detail-meta, .bz-detail-actions { justify-content: center; }
    .bz-detail-cover { width: min(56vw, 190px); }
  }
  @media (prefers-reduced-motion: reduce) {
    .spinner { animation: none; }
    .bz-card, .bz-card-cover :global(img), .bz-source-tab, .bz-chapter, .bz-continue-card { transition: none; }
    .bz-card:hover, .bz-continue-card:hover { transform: none; }
  }
  :global([data-motion="reduce"]) .spinner { animation: none; }
  :global([data-motion="reduce"]) .bz-card,
  :global([data-motion="reduce"]) .bz-card-cover :global(img),
  :global([data-motion="reduce"]) .bz-source-tab,
  :global([data-motion="reduce"]) .bz-chapter,
  :global([data-motion="reduce"]) .bz-continue-card { transition: none; }
  :global([data-motion="reduce"]) .bz-card:hover,
  :global([data-motion="reduce"]) .bz-continue-card:hover { transform: none; }
</style>
