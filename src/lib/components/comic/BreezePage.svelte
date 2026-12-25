<script lang="ts">
  import { onMount, tick } from "svelte";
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
    prefetchBreezeImage,
    type BreezeChapter,
    type BreezeComic,
    type BreezeDetail,
    type BreezePaging,
    type BreezePlugin,
    type BreezeReadResult,
  } from "../../api/breeze";
  import { buildHistoryId, queryHistory, upsertHistory } from "../../history/historyApi";
  import type { HistoryItem } from "../../history/types";
  import Icon from "../Icon.svelte";
  import { Button } from "../ui";
  import { PageHeader, PageShell } from "../ui-v2";
  import BreezeCover from "./BreezeCover.svelte";
  import BreezePageImage from "./BreezePageImage.svelte";

  let { onclose }: { onclose: () => void } = $props();

  let catalog = $state<BreezePlugin[]>([]);
  let installed = $state<BreezePlugin[]>([]);
  let allPlugins = $state<BreezePlugin[]>([]);
  let catalogLoading = $state(false);
  let catalogError = $state("");
  let actionError = $state("");
  let actionNotice = $state("");
  let managerOpen = $state(false);
  let selectedUuid = $state("");

  let installBusy = $state("");
  let uninstallBusy = $state("");
  let uninstallCandidate = $state("");
  let importBusy = $state(false);
  let localImportInput: HTMLInputElement | undefined = $state();
  let recentHistory = $state<HistoryItem[]>([]);

  let query = $state("");
  let searchedKeyword = $state("");
  let searchResults = $state<BreezeComic[]>([]);
  let paging = $state<BreezePaging>({ page: 1, pages: 0, total: 0, hasReachedMax: false });
  let searching = $state(false);
  let loadingMore = $state(false);
  let searchError = $state("");
  let searchToken = 0;

  let selectedComic = $state<BreezeComic | null>(null);
  let detail = $state<BreezeDetail | null>(null);
  let detailLoading = $state(false);
  let detailError = $state("");
  let detailToken = 0;

  let reader = $state<{
    uuid: string;
    comicId: string;
    comicTitle: string;
    chapter: BreezeChapter;
    snapshot: BreezeReadResult;
  } | null>(null);
  let readerBusy = $state("");
  let readError = $state("");
  let readerToken = 0;
  let readerScroll: HTMLDivElement | undefined = $state();

  const installedPlugins = $derived(allPlugins.filter((plugin) => plugin.installed));
  const activePlugin = $derived(installedPlugins.find((plugin) => plugin.uuid === selectedUuid) ?? installedPlugins[0]);
  const showManager = $derived(managerOpen || installedPlugins.length === 0);
  const readerChapterIndex = $derived.by(() => {
    if (!reader) return -1;
    return (detail?.chapters ?? []).findIndex((chapter) => chapter.id === reader?.chapter.id);
  });
  const prevChapter = $derived(readerChapterIndex > 0 ? detail?.chapters[readerChapterIndex - 1] : undefined);
  const nextChapter = $derived(
    readerChapterIndex >= 0 && detail && readerChapterIndex < detail.chapters.length - 1
      ? detail.chapters[readerChapterIndex + 1]
      : undefined,
  );

  function emptyPaging(): BreezePaging {
    return { page: 1, pages: 0, total: 0, hasReachedMax: false };
  }

  function resetSearch() {
    searchToken += 1;
    query = "";
    searchedKeyword = "";
    searchResults = [];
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
    detail = null;
    detailError = "";
    detailLoading = false;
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
    if (!available.some((plugin) => plugin.uuid === selectedUuid)) {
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
    if (uuid === activePlugin?.uuid) return;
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
      recentHistory = page.items.filter((item) => item.sourceId.startsWith("breeze:")).slice(0, 6);
    } catch {
      recentHistory = [];
    }
  }

  function recordBreezeHistory(plugin: BreezePlugin, comic: BreezeComic, chapter: BreezeChapter) {
    const contentId = `breeze:${plugin.uuid}:${comic.id}`;
    const sourceId = `breeze:${plugin.uuid}`;
    const item: HistoryItem = {
      id: buildHistoryId(contentId, sourceId, chapter.id),
      contentId,
      contentType: "manga",
      title: detail?.title || comic.title,
      cover: detail?.coverUrl || comic.coverUrl || null,
      sourceId,
      chapterId: chapter.id,
      chapterTitle: chapter.name,
      pageIndex: 0,
      positionSec: 0,
      scrollPct: 0,
      progress: 0,
      updatedAt: Date.now(),
      deviceId: "local",
      deleted: false,
    };
    void upsertHistory(item)
      .then(() => loadRecentHistory())
      .catch(() => {});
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
    await openComic(comic);
    if (item.chapterId && detail) {
      const target = detail.chapters.find((c) => c.id === item.chapterId);
      if (target) await openChapter(target);
    }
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

  async function runSearch(reset = true) {
    const plugin = activePlugin;
    if (!plugin) {
      searchError = "请先安装并选择一个 Breeze 漫画源。";
      return;
    }
    const keyword = reset ? query.trim() : searchedKeyword.trim();
    if (!keyword) {
      searchError = "输入漫画名、作者或关键词再搜索。";
      return;
    }
    const current = ++searchToken;
    if (reset) {
      searching = true;
      loadingMore = false;
      searchError = "";
      searchResults = [];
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

  async function openComic(comic: BreezeComic) {
    const plugin = activePlugin;
    if (!plugin) return;
    const current = ++detailToken;
    closeReader();
    selectedComic = comic;
    detail = null;
    detailError = "";
    detailLoading = true;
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

  async function openChapter(chapter: BreezeChapter, replace = false) {
    const plugin = activePlugin;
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
      };
      recordBreezeHistory(plugin, comic, chapter);
      await tick();
      if (current === readerToken) readerScroll?.scrollTo({ top: 0, behavior: "auto" });
    } catch (cause) {
      if (current === readerToken) readError = `章节「${chapter.name}」加载失败：${breezeErrorMessage(cause)}`;
    } finally {
      if (current === readerToken) readerBusy = "";
    }
  }

  function moveChapter(offset: number) {
    const chapters = detail?.chapters ?? [];
    const index = readerChapterIndex + offset;
    if (readerBusy || index < 0 || index >= chapters.length) return;
    void openChapter(chapters[index], true);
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

  function handlePageLoaded(index: number) {
    if (!reader) return;
    const pages = reader.snapshot.pages;
    for (const nextIndex of [index + 1, index + 2]) {
      const target = pages[nextIndex];
      if (target) prefetchBreezeImage(reader.uuid, target.url, target.extern);
    }
  }

  function handleWindowKeydown(event: KeyboardEvent) {
    const target = event.target as HTMLElement | null;
    const inField = target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.isContentEditable);
    if (event.key === "Escape" && !installBusy && !uninstallBusy) {
      if (reader) {
        event.preventDefault();
        closeReader();
      } else if (selectedComic) {
        event.preventDefault();
        closeDetail();
      }
      return;
    }
    if (!reader || inField) return;
    if (event.key === "[") {
      event.preventDefault();
      moveChapter(-1);
    } else if (event.key === "]") {
      event.preventDefault();
      moveChapter(1);
    } else if (event.key === "ArrowRight" || event.key === "PageDown") {
      if (readerScroll) {
        const atBottom = readerScroll.scrollTop + readerScroll.clientHeight >= readerScroll.scrollHeight - 24;
        if (atBottom && nextChapter) {
          event.preventDefault();
          moveChapter(1);
        } else {
          event.preventDefault();
          readerScroll.scrollBy({ top: Math.max(240, readerScroll.clientHeight * 0.85), behavior: "smooth" });
        }
      } else if (nextChapter) {
        event.preventDefault();
        moveChapter(1);
      }
    } else if (event.key === "ArrowLeft" || event.key === "PageUp") {
      if (readerScroll) {
        const atTop = readerScroll.scrollTop <= 24;
        if (atTop && prevChapter) {
          event.preventDefault();
          moveChapter(-1);
        } else {
          event.preventDefault();
          readerScroll.scrollBy({ top: -Math.max(240, readerScroll.clientHeight * 0.85), behavior: "smooth" });
        }
      } else if (prevChapter) {
        event.preventDefault();
        moveChapter(-1);
      }
    }
  }

  onMount(() => {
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


  <PageHeader
    id="bz-page-title"
    eyebrow="Breeze · Manga Plugins"
    title="漫画插件源"
    description="安装 Breeze 社区漫画源，搜索并连续阅读每一话；插件与图片都在本机运行。"
    actions={headerActions}
  />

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
          <p class="bz-section-desc">从 Breeze 官方社区索引安装；也可以只保留你真正会用的源。</p>
        </div>
        <div class="bz-manager-actions">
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
      {:else}
        <div class="bz-plugin-grid">
          {#each allPlugins as plugin (plugin.uuid)}
            <article class="bz-plugin-card" class:is-installed={plugin.installed}>
              <div class="bz-plugin-avatar" aria-hidden="true">{plugin.name.slice(0, 1).toUpperCase()}</div>
              <div class="bz-plugin-info">
                <div class="bz-plugin-title-row">
                  <h3>{plugin.name}</h3>
                  {#if plugin.version}<span class="bz-version">v{plugin.version}</span>{/if}
                  {#if plugin.installed}<span class="bz-badge">已安装</span>{/if}
                </div>
                <p>{plugin.description || "这个插件还没有写简介。"}</p>
                <div class="bz-plugin-meta">
                  {#if plugin.creator}<span>作者 {plugin.creator}</span>{/if}
                  {#if plugin.installed && activePlugin?.uuid === plugin.uuid}<span class="bz-active-label">当前使用中</span>{/if}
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
        {#each installedPlugins as plugin (plugin.uuid)}
          <button
            type="button"
            class="bz-source-tab"
            class:is-active={activePlugin?.uuid === plugin.uuid}
            aria-pressed={activePlugin?.uuid === plugin.uuid}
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
            placeholder={`在 ${activePlugin?.name ?? "当前源"} 中搜索…`}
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
            <Icon name="arrowLeft" size={15} />返回搜索结果
          </button>

          {#if detailLoading}
            <div class="bz-status" aria-busy="true"><span class="spinner"></span><span>正在通过 {activePlugin?.name ?? "漫画源"} 获取详情…</span></div>
          {:else if detailError}
            <div class="bz-empty" role="alert">
              <Icon name="info" size={28} />
              <h2>漫画详情加载失败</h2>
              <p>{detailError}</p>
              <div class="bz-empty-actions">
                <Button variant="primary" press={() => selectedComic && void openComic(selectedComic)}>重试</Button>
                <Button variant="secondary" press={closeDetail}>返回列表</Button>
              </div>
            </div>
          {:else if detail && activePlugin}
            <header class="bz-detail-hero">
              <div class="bz-detail-cover">
                {#key activePlugin.uuid + detail.id + detail.coverUrl + selectedComic.id}
                  <BreezeCover
                    uuid={activePlugin.uuid}
                    src={detail.coverUrl || selectedComic.coverUrl}
                    extern={detail.extern}
                    alt={`《${detail.title}》封面`}
                  />
                {/key}
              </div>
              <div class="bz-detail-info">
                <p class="bz-eyebrow">Comic Detail</p>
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
              </div>
            </header>

            <section class="bz-chapters" aria-labelledby="bz-chapters-title">
              <div class="bz-section-head bz-chapters-head">
                <div>
                  <p class="bz-eyebrow">Chapters</p>
                  <h3 id="bz-chapters-title">章节 <span>{detail.chapters.length}</span></h3>
                </div>
                {#if readerBusy}<span class="bz-chapter-loading" role="status"><span class="spinner small"></span>正在打开章节…</span>{/if}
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
              {:else}
                <div class="bz-chapter-grid">
                  {#each detail.chapters as chapter (chapter.id)}
                    <button
                      type="button"
                      class="bz-chapter"
                      data-breeze-chapter={chapter.id}
                      disabled={Boolean(readerBusy)}
                      onclick={() => void openChapter(chapter)}
                    >
                      <span class="bz-chapter-name">{chapter.name}</span>
                      {#if readerBusy === chapter.id}
                        <span class="chapter-busy"><span class="spinner small"></span>加载中</span>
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
          <div class="bz-welcome-mark" aria-hidden="true"><Icon name="book" size={34} /></div>
          <div class="bz-welcome-copy">
            <p class="bz-eyebrow">Installed Plugin</p>
            <h2>用 {activePlugin?.name ?? "Breeze 插件"} 找一本漫画</h2>
            <p>在上方输入漫画名、作者或关键词开始搜索。章节打开后可以连续下拉阅读，并用上一章 / 下一章切换。</p>
            {#if activePlugin?.description}<p class="bz-welcome-desc">{activePlugin.description}</p>{/if}
            <div class="bz-welcome-actions">
              <Button variant="secondary" press={() => (managerOpen = true)}><Icon name="layers" size={15} />管理漫画源</Button>
            </div>
          </div>
        </div>
        {#if recentHistory.length > 0}
          <section class="bz-recent" aria-label="继续阅读">
            <h3>继续阅读</h3>
            <div class="bz-recent-grid">
              {#each recentHistory as item (item.id)}
                <button type="button" class="bz-recent-item" onclick={() => void resumeRecent(item)}>
                  <strong>{item.title}</strong>
                  <small>{item.chapterTitle || "继续阅读"}</small>
                </button>
              {/each}
            </div>
          </section>
        {/if}
      {/if}
    </div>
  {/if}
</PageShell>

{#if reader}
  <div class="bz-reader" role="dialog" aria-modal="true" aria-label={`${reader.comicTitle} · ${reader.chapter.name}`}>
    <header class="bz-reader-bar">
      <Button variant="secondary" size="sm" press={closeReader}><Icon name="arrowLeft" size={15} />返回详情</Button>
      <div class="bz-reader-title">
        <span class="bz-reader-comic">{reader.comicTitle}</span>
        <span class="bz-reader-chapter">{reader.chapter.name}</span>
      </div>
      <div class="bz-reader-nav">
        <Button variant="quiet" size="sm" disabled={!prevChapter || Boolean(readerBusy)} press={() => moveChapter(-1)}>
          <Icon name="chevronLeft" size={15} />上一章
        </Button>
        <Button variant="secondary" size="sm" disabled={!nextChapter || Boolean(readerBusy)} press={() => moveChapter(1)}>
          下一章<Icon name="chevronRight" size={15} />
        </Button>
      </div>
    </header>
    {#if readError}
      <div class="bz-reader-error" role="alert">
        <span>{readError}</span>
        <button type="button" onclick={() => (readError = "")}><Icon name="x" size={14} />关闭</button>
      </div>
    {/if}
    {#if readerBusy}
      <div class="bz-reader-loading" role="status"><span class="spinner small"></span><span>正在切换章节…</span></div>
    {/if}
    <div class="bz-reader-scroll" bind:this={readerScroll}>
      <div class="bz-reader-pages">
        {#each reader.snapshot.pages as page, index (index)}
          {#key reader.uuid + reader.comicId + reader.chapter.id + index}
            <BreezePageImage
              uuid={reader.uuid}
              url={page.url}
              extern={page.extern}
              index={index}
              comicId={reader.comicId}
              chapterId={reader.chapter.id}
              onloaded={handlePageLoaded}
            />
          {/key}
        {/each}
      </div>
      <footer class="bz-reader-end">
        <span>本话完</span>
        <span>共 {reader.snapshot.pages.length} 页</span>
        {#if nextChapter}
          <Button variant="primary" press={() => moveChapter(1)}>继续下一章<Icon name="arrowRight" size={15} /></Button>
        {:else if prevChapter}
          <Button variant="secondary" press={() => moveChapter(-1)}>回到上一章</Button>
        {/if}
      </footer>
    </div>
  </div>
{/if}

<style>
  :global(.bz-page-shell) { --bz-card: var(--v2-color-surface-raised, #18181b); --bz-line: var(--v2-color-border, rgba(240, 237, 230, 0.12)); --bz-soft: var(--v2-color-surface-subtle, rgba(240, 237, 230, 0.06)); }
  :global(.bz-page-shell .v2-page-shell__inner) { max-width: 1380px; padding: 30px clamp(16px, 3.2vw, 40px) 70px; }
  .bz-eyebrow { margin: 0 0 4px; color: var(--v2-color-accent); font-size: 11px; font-weight: 700; letter-spacing: 0.12em; text-transform: uppercase; }
  h2, h3, h4, p { margin: 0; }
  button { font-family: inherit; }
  .bz-flash-row { display: flex; flex-direction: column; gap: 8px; margin-top: 16px; }
  .bz-notice, .bz-error { display: flex; align-items: flex-start; gap: 9px; padding: 10px 12px; border: 1px solid var(--bz-line); border-radius: 6px; font-size: 13px; line-height: 1.5; }
  .bz-notice { background: color-mix(in srgb, var(--v2-color-accent) 10%, transparent); color: var(--v2-color-text); }
  .bz-error { background: color-mix(in srgb, #e87c7c 10%, transparent); border-color: color-mix(in srgb, #e87c7c 34%, transparent); color: var(--v2-color-text); }
  .bz-notice > span, .bz-error > span { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .bz-notice > button, .bz-error > button { flex: 0 0 auto; display: inline-grid; place-items: center; padding: 2px; border: 0; background: transparent; color: var(--v2-color-text-muted); cursor: pointer; }
  .bz-notice > button:hover, .bz-error > button:hover { color: var(--v2-color-text); }

  .bz-manager { margin-top: 22px; padding: 20px; border: 1px solid var(--bz-line); border-radius: 10px; background: var(--bz-card); }
  .bz-section-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; flex-wrap: wrap; }
  .bz-section-head h2 { font-size: 20px; font-weight: 650; letter-spacing: -0.02em; color: var(--v2-color-text); }
  .bz-section-head h3 { font-size: 17px; font-weight: 650; color: var(--v2-color-text); }
  .bz-section-head h3 span { margin-left: 5px; color: var(--v2-color-text-muted); font-size: 13px; font-weight: 500; }
  .bz-section-desc { margin-top: 4px; color: var(--v2-color-text-secondary); font-size: 13px; line-height: 1.55; }
  .bz-inline-error { margin-top: 12px; padding: 9px 11px; border: 1px solid color-mix(in srgb, #e87c7c 30%, transparent); border-radius: 6px; background: color-mix(in srgb, #e87c7c 8%, transparent); color: var(--v2-color-text-secondary); font-size: 12px; line-height: 1.55; overflow-wrap: anywhere; }
  .bz-manager-loading, .bz-status { display: flex; align-items: center; justify-content: center; gap: 10px; min-height: 220px; padding: 28px; color: var(--v2-color-text-secondary); font-size: 13px; }
  .bz-plugin-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(310px, 1fr)); gap: 12px; margin-top: 16px; }
  .bz-plugin-card { display: flex; align-items: flex-start; gap: 12px; padding: 14px; border: 1px solid var(--bz-line); border-radius: 8px; background: color-mix(in srgb, var(--v2-color-surface) 72%, transparent); }
  .bz-plugin-card.is-installed { border-color: color-mix(in srgb, var(--v2-color-accent) 42%, var(--bz-line)); }
  .bz-plugin-avatar, .bz-tab-avatar { flex: 0 0 auto; display: grid; place-items: center; width: 36px; height: 36px; border-radius: 8px; background: color-mix(in srgb, var(--v2-color-accent) 20%, var(--v2-color-surface)); color: var(--v2-color-accent); font-size: 15px; font-weight: 700; }
  .bz-tab-avatar { width: 22px; height: 22px; border-radius: 5px; font-size: 11px; }
  .bz-plugin-info { flex: 1; min-width: 0; }
  .bz-plugin-title-row { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .bz-plugin-title-row h3 { font-size: 14px; font-weight: 650; color: var(--v2-color-text); }
  .bz-version { padding: 1px 5px; border: 1px solid var(--bz-line); border-radius: 999px; color: var(--v2-color-text-muted); font-size: 10px; line-height: 1.5; font-variant-numeric: tabular-nums; }
  .bz-badge { padding: 1px 6px; border-radius: 999px; background: color-mix(in srgb, var(--v2-color-accent) 18%, transparent); color: var(--v2-color-accent); font-size: 10px; line-height: 1.5; }
  .bz-plugin-info p { margin-top: 5px; color: var(--v2-color-text-secondary); font-size: 12px; line-height: 1.55; display: -webkit-box; -webkit-line-clamp: 3; line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden; }
  .bz-plugin-meta { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 6px; color: var(--v2-color-text-muted); font-size: 11px; }
  .bz-active-label { color: var(--v2-color-accent); }
  .bz-plugin-action { flex: 0 0 auto; align-self: center; display: flex; align-items: center; gap: 6px; }
  .bz-manager-actions { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .bz-recent { margin-top: 18px; padding: 18px; border: 1px solid var(--bz-line); border-radius: 10px; background: var(--bz-card); }
  .bz-recent h3 { font-size: 14px; font-weight: 650; color: var(--v2-color-text); margin-bottom: 10px; }
  .bz-recent-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(190px, 1fr)); gap: 8px; }
  .bz-recent-item { display: flex; flex-direction: column; gap: 3px; padding: 10px 12px; border: 1px solid var(--bz-line); border-radius: 7px; background: var(--bz-soft); color: inherit; text-align: left; cursor: pointer; }
  .bz-recent-item:hover { border-color: var(--v2-color-accent); }
  .bz-recent-item strong { font-size: 13px; color: var(--v2-color-text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .bz-recent-item small { font-size: 11px; color: var(--v2-color-text-muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .bz-empty-manager { min-height: 170px; padding-block: 22px; }

  .bz-source-bar { display: flex; flex-direction: column; gap: 14px; margin-top: 22px; }
  .bz-source-tabs { display: flex; gap: 8px; flex-wrap: wrap; }
  .bz-source-tab { display: inline-flex; align-items: center; gap: 7px; padding: 5px 12px 5px 6px; border: 1px solid var(--bz-line); border-radius: 999px; background: transparent; color: var(--v2-color-text-secondary); font-size: 12px; cursor: pointer; transition: border-color 140ms ease, background 140ms ease, color 140ms ease; }
  .bz-source-tab:hover { border-color: var(--v2-color-border-strong, rgba(240, 237, 230, 0.26)); color: var(--v2-color-text); }
  .bz-source-tab.is-active { border-color: color-mix(in srgb, var(--v2-color-accent) 55%, var(--bz-line)); background: color-mix(in srgb, var(--v2-color-accent) 12%, transparent); color: var(--v2-color-text); }
  .bz-tab-name { max-width: 170px; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .bz-search { display: flex; align-items: stretch; gap: 8px; max-width: 720px; }
  .bz-search-field { flex: 1; min-width: 0; display: flex; align-items: center; gap: 9px; padding: 0 13px; border: 1px solid var(--bz-line); border-radius: 8px; background: var(--v2-color-surface, #121214); color: var(--v2-color-text-muted); transition: border-color 140ms ease; }
  .bz-search-field:focus-within { border-color: var(--v2-color-accent); }
  .bz-search-field input { min-width: 0; width: 100%; height: 40px; border: 0; outline: 0; background: transparent; color: var(--v2-color-text); font: inherit; font-size: 14px; }
  .bz-search-field input::placeholder { color: var(--v2-color-text-muted); }

  .bz-content { margin-top: 22px; }
  .bz-results-head { display: flex; align-items: flex-end; justify-content: space-between; gap: 12px; flex-wrap: wrap; margin-bottom: 14px; }
  .bz-results-head h2 { font-size: clamp(18px, 2vw, 23px); font-weight: 650; letter-spacing: -0.015em; color: var(--v2-color-text); overflow-wrap: anywhere; }
  .bz-count { color: var(--v2-color-text-muted); font-size: 12px; font-variant-numeric: tabular-nums; }
  .bz-results-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(168px, 1fr)); gap: 18px 16px; }
  .bz-card { display: flex; flex-direction: column; gap: 0; padding: 0; border: 1px solid var(--bz-line); border-radius: 8px; overflow: hidden; background: var(--bz-card); color: inherit; text-align: left; cursor: pointer; transition: transform 160ms ease, border-color 160ms ease, box-shadow 160ms ease; }
  .bz-card:hover { transform: translateY(-2px); border-color: color-mix(in srgb, var(--v2-color-accent) 55%, var(--bz-line)); box-shadow: 0 10px 28px rgba(0, 0, 0, 0.22); }
  .bz-card:hover :global(.bz-cover img) { transform: scale(1.035); }
  .bz-card-cover { display: block; width: 100%; aspect-ratio: 5 / 7; overflow: hidden; }
  .bz-card-body { display: flex; flex-direction: column; gap: 4px; padding: 10px 11px 12px; min-width: 0; }
  .bz-card-title { color: var(--v2-color-text); font-size: 13px; font-weight: 650; line-height: 1.4; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; overflow-wrap: anywhere; }
  .bz-card-subtitle { color: var(--v2-color-text-secondary); font-size: 11px; line-height: 1.4; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .bz-card-tags { display: flex; gap: 5px; flex-wrap: wrap; margin-top: 3px; }
  .bz-card-tags span { max-width: 100%; padding: 1px 5px; border-radius: 4px; background: var(--bz-soft); color: var(--v2-color-text-muted); font-size: 10px; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .bz-more { display: flex; justify-content: center; padding: 24px 0 4px; }
  .bz-empty { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 10px; min-height: 260px; padding: 32px 20px; border: 1px dashed var(--bz-line); border-radius: 10px; color: var(--v2-color-text-secondary); text-align: center; }
  .bz-empty h2, .bz-empty h3, .bz-empty h4 { color: var(--v2-color-text); font-weight: 650; }
  .bz-empty h2 { font-size: 18px; }
  .bz-empty h4 { font-size: 15px; }
  .bz-empty p { max-width: 56ch; font-size: 13px; line-height: 1.65; overflow-wrap: anywhere; }
  .bz-empty-actions { display: flex; gap: 8px; flex-wrap: wrap; justify-content: center; }
  .bz-empty-inline { min-height: 150px; padding: 22px 16px; }
  .bz-welcome { display: flex; align-items: flex-start; gap: 20px; padding: 28px; border: 1px solid var(--bz-line); border-radius: 10px; background: linear-gradient(135deg, color-mix(in srgb, var(--v2-color-accent) 8%, var(--bz-card)), var(--bz-card)); }
  .bz-welcome-mark { flex: 0 0 auto; display: grid; place-items: center; width: 66px; height: 66px; border: 1px solid color-mix(in srgb, var(--v2-color-accent) 38%, var(--bz-line)); border-radius: 16px; color: var(--v2-color-accent); background: color-mix(in srgb, var(--v2-color-accent) 9%, transparent); }
  .bz-welcome-copy h2 { color: var(--v2-color-text); font-size: clamp(19px, 2.2vw, 25px); font-weight: 650; letter-spacing: -0.02em; }
  .bz-welcome-copy > p:not(.bz-eyebrow) { max-width: 66ch; margin-top: 9px; color: var(--v2-color-text-secondary); font-size: 13px; line-height: 1.7; }
  .bz-welcome-copy .bz-welcome-desc { color: var(--v2-color-text-muted) !important; font-size: 12px !important; }
  .bz-welcome-actions { display: flex; gap: 8px; flex-wrap: wrap; margin-top: 16px; }

  .bz-detail .bz-back { display: inline-flex; align-items: center; gap: 6px; padding: 4px 0; border: 0; background: transparent; color: var(--v2-color-text-secondary); font-size: 12px; cursor: pointer; }
  .bz-detail .bz-back:hover { color: var(--v2-color-text); }
  .bz-detail-hero { display: flex; align-items: flex-start; gap: clamp(18px, 3vw, 34px); margin-top: 14px; padding: 22px; border: 1px solid var(--bz-line); border-radius: 12px; background: var(--bz-card); }
  .bz-detail-cover { flex: 0 0 auto; width: min(30vw, 220px); aspect-ratio: 5 / 7; border-radius: 8px; overflow: hidden; box-shadow: 0 14px 36px rgba(0, 0, 0, 0.32); }
  .bz-detail-info { flex: 1; min-width: 0; }
  .bz-detail-info h2 { font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", Georgia, serif); font-size: clamp(24px, 3.2vw, 40px); font-weight: 600; letter-spacing: -0.02em; line-height: 1.18; color: var(--v2-color-text); overflow-wrap: anywhere; }
  .bz-detail-creator { margin-top: 8px; color: var(--v2-color-accent); font-size: 13px; }
  .bz-detail-desc { margin-top: 14px; max-width: 72ch; color: var(--v2-color-text-secondary); font-size: 13px; line-height: 1.8; white-space: pre-line; overflow-wrap: anywhere; }
  .bz-detail-desc.is-muted { color: var(--v2-color-text-muted); }
  .bz-detail-meta { display: flex; flex-wrap: wrap; gap: 8px; margin: 16px 0 0; }
  .bz-detail-meta > div { padding: 6px 10px; border: 1px solid var(--bz-line); border-radius: 6px; background: var(--bz-soft); }
  .bz-detail-meta dt { display: inline; margin-right: 6px; color: var(--v2-color-text-muted); font-size: 10px; text-transform: uppercase; letter-spacing: 0.06em; }
  .bz-detail-meta dd { display: inline; margin: 0; color: var(--v2-color-text-secondary); font-size: 11px; }
  .bz-chapters { margin-top: 24px; }
  .bz-chapters-head { margin-bottom: 12px; }
  .bz-chapter-loading { display: inline-flex; align-items: center; gap: 7px; color: var(--v2-color-text-secondary); font-size: 12px; }
  .bz-chapter-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); gap: 8px; margin-top: 12px; }
  .bz-chapter { display: flex; align-items: center; justify-content: space-between; gap: 10px; min-height: 44px; padding: 9px 12px; border: 1px solid var(--bz-line); border-radius: 7px; background: var(--bz-card); color: var(--v2-color-text-secondary); font-size: 13px; text-align: left; cursor: pointer; transition: border-color 140ms ease, color 140ms ease, background 140ms ease; }
  .bz-chapter:hover:not(:disabled) { border-color: color-mix(in srgb, var(--v2-color-accent) 50%, var(--bz-line)); background: color-mix(in srgb, var(--v2-color-accent) 7%, var(--bz-card)); color: var(--v2-color-text); }
  .bz-chapter:disabled { opacity: 0.62; cursor: wait; }
  .bz-chapter-name { min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .bz-chapter > :global(svg) { flex: 0 0 auto; opacity: 0.6; }
  .chapter-busy { flex: 0 0 auto; display: inline-flex; align-items: center; gap: 5px; font-size: 11px; }

  .spinner { flex: 0 0 auto; width: 18px; height: 18px; border: 2px solid color-mix(in srgb, var(--v2-color-text) 16%, transparent); border-top-color: var(--v2-color-accent); border-radius: 999px; animation: bz-spin 700ms linear infinite; }
  .spinner.small { width: 12px; height: 12px; border-width: 1.5px; }
  @keyframes bz-spin { to { transform: rotate(360deg); } }

  .bz-reader { position: fixed; inset: 0; z-index: 60; display: flex; flex-direction: column; background: var(--v2-color-canvas, #0d0d0f); color: var(--v2-color-text, #f0ede6); }
  .bz-reader-bar { flex: 0 0 auto; display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 58px; padding: 9px 16px; padding-top: max(9px, env(safe-area-inset-top)); border-bottom: 1px solid var(--bz-line, rgba(240, 237, 230, 0.12)); background: var(--v2-color-surface, #121214); }
  .bz-reader-title { flex: 1; min-width: 0; display: flex; flex-direction: column; align-items: center; gap: 2px; text-align: center; }
  .bz-reader-comic { max-width: 100%; color: var(--v2-color-text-secondary); font-size: 11px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .bz-reader-chapter { max-width: 100%; color: var(--v2-color-text); font-size: 14px; font-weight: 650; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .bz-reader-nav { display: flex; align-items: center; gap: 6px; flex: 0 0 auto; }
  .bz-reader-error, .bz-reader-loading { display: flex; align-items: center; justify-content: center; gap: 9px; padding: 8px 14px; background: color-mix(in srgb, #e87c7c 12%, var(--v2-color-surface)); color: var(--v2-color-text); font-size: 12px; line-height: 1.5; text-align: center; }
  .bz-reader-loading { background: color-mix(in srgb, var(--v2-color-accent) 12%, var(--v2-color-surface)); color: var(--v2-color-text-secondary); }
  .bz-reader-error span { min-width: 0; overflow-wrap: anywhere; }
  .bz-reader-error button { flex: 0 0 auto; display: inline-flex; align-items: center; gap: 4px; padding: 3px 7px; border: 1px solid var(--v2-color-border, rgba(240, 237, 230, 0.12)); border-radius: 5px; background: transparent; color: inherit; font-size: 11px; cursor: pointer; }
  .bz-reader-scroll { flex: 1; min-height: 0; overflow: auto; overscroll-behavior: contain; background: #0a0a0c; }
  .bz-reader-pages { display: flex; flex-direction: column; align-items: center; gap: 4px; width: 100%; max-width: 1040px; margin: 0 auto; padding: 10px 8px 0; box-sizing: border-box; }
  .bz-reader-end { display: flex; align-items: center; justify-content: center; flex-wrap: wrap; gap: 8px 14px; max-width: 1040px; margin: 0 auto; padding: 22px 16px 34px; padding-bottom: max(34px, env(safe-area-inset-bottom)); color: var(--v2-color-text-muted, #78736a); font-size: 12px; }
  .bz-reader-end > span:first-child { color: var(--v2-color-text-secondary); letter-spacing: 0.1em; }

  @media (max-width: 760px) {
    .bz-results-grid { grid-template-columns: repeat(auto-fill, minmax(142px, 1fr)); gap: 14px 10px; }
    .bz-plugin-grid { grid-template-columns: 1fr; }
    .bz-detail-hero { padding: 15px; gap: 14px; }
    .bz-detail-cover { width: min(34vw, 150px); }
    .bz-reader-bar { flex-wrap: wrap; }
    .bz-reader-title { order: 3; flex-basis: 100%; align-items: flex-start; text-align: left; }
    .bz-welcome { padding: 20px; gap: 14px; }
    .bz-welcome-mark { width: 46px; height: 46px; border-radius: 11px; }
    .bz-section-head { align-items: center; }
  }
  @media (max-width: 480px) {
    .bz-search { flex-direction: column; }
    .bz-search > :global(.ui-button) { align-self: flex-end; }
    .bz-detail-hero { flex-direction: column; align-items: center; text-align: center; }
    .bz-detail-info { text-align: center; }
    .bz-detail-meta { justify-content: center; }
    .bz-detail-cover { width: min(56vw, 190px); }
    .bz-reader-nav { width: 100%; justify-content: space-between; }
    .bz-reader-title { align-items: center; text-align: center; }
  }
  @media (prefers-reduced-motion: reduce) {
    .spinner { animation: none; }
    .bz-card, .bz-card-cover :global(img), .bz-source-tab, .bz-chapter { transition: none; }
    .bz-card:hover { transform: none; }
  }
</style>
