<script lang="ts">
  import { onDestroy, onMount, tick } from "svelte";
  import { prefetchBreezeImage, type BreezeChapter, type BreezePage } from "../../api/breeze";
  import {
    buildBreezeDoublePages,
    clampWidthPct,
    loadBreezeReaderPrefs,
    saveBreezeReaderPrefs,
    type BreezePaperTone,
    type BreezeReaderPrefs,
    type BreezeReadDirection,
    type BreezeReadMode,
  } from "../../features/comic/breezeShelf";
  import Icon from "../Icon.svelte";
  import { Button } from "../ui";
  import BreezePageImage from "./BreezePageImage.svelte";

  let {
    uuid,
    comicId,
    comicTitle,
    chapter,
    chapters,
    pages,
    initialPageIndex = 0,
    busy = false,
    errorMessage = "",
    onClose,
    onSelectChapter,
    onPageChange,
    onDismissError,
  }: {
    uuid: string;
    comicId: string;
    comicTitle: string;
    chapter: BreezeChapter;
    chapters: readonly BreezeChapter[];
    pages: readonly BreezePage[];
    initialPageIndex?: number;
    busy?: boolean;
    errorMessage?: string;
    onClose: () => void;
    onSelectChapter: (chapter: BreezeChapter) => void;
    onPageChange?: (pageIndex: number, totalPages: number) => void;
    onDismissError?: () => void;
  } = $props();

  let prefs = $state<BreezeReaderPrefs>(loadBreezeReaderPrefs());
  let currentPage = $state(0);
  let hudVisible = $state(true);
  let drawerOpen = $state(false);
  let settingsOpen = $state(false);
  let chapterQuery = $state("");
  let chapterReversed = $state(false);
  let failedPages = $state<Set<number>>(new Set());
  let retrySignal = $state(0);
  let scrollEl: HTMLDivElement | undefined = $state();
  let reportTimer: ReturnType<typeof setTimeout> | null = null;
  let lastChapterKey = "";
  let dirtyPageReport = false;

  const chapterIndex = $derived(chapters.findIndex((item) => item.id === chapter.id));
  const prevChapter = $derived(chapterIndex > 0 ? chapters[chapterIndex - 1] : undefined);
  const nextChapter = $derived(
    chapterIndex >= 0 && chapterIndex < chapters.length - 1 ? chapters[chapterIndex + 1] : undefined,
  );

  const spreads = $derived.by(() => {
    if (prefs.mode === "double") return buildBreezeDoublePages(pages.length);
    return pages.map((_, idx) => [idx]);
  });

  const activeSpreadIndex = $derived.by(() => {
    if (spreads.length === 0) return 0;
    const found = spreads.findIndex((pair) => pair.includes(currentPage));
    return found >= 0 ? found : 0;
  });

  const activeSpread = $derived(spreads[activeSpreadIndex] ?? []);
  const displaySpread = $derived.by(() => {
    if (prefs.mode === "double" && prefs.direction === "rtl" && activeSpread.length === 2) {
      return [activeSpread[1], activeSpread[0]];
    }
    return activeSpread;
  });

  const progressPct = $derived(
    pages.length > 0 ? Math.min(100, Math.round(((currentPage + 1) / pages.length) * 100)) : 0,
  );

  const visibleChapters = $derived.by(() => {
    const q = chapterQuery.trim().toLowerCase();
    const list = chapterReversed ? [...chapters].reverse() : [...chapters];
    if (!q) return list;
    return list.filter((item) => item.name.toLowerCase().includes(q));
  });

  const paperBg = $derived(
    prefs.paper === "warm" ? "#1c1813" : prefs.paper === "dark" ? "#12141a" : "#07070a",
  );
  const paperSurface = $derived(
    prefs.paper === "warm" ? "#262018" : prefs.paper === "dark" ? "#181c26" : "#101014",
  );

  function updatePrefs(patch: Partial<BreezeReaderPrefs>) {
    prefs = saveBreezeReaderPrefs({
      ...prefs,
      ...patch,
      widthPct: patch.widthPct !== undefined ? clampWidthPct(patch.widthPct) : prefs.widthPct,
    });
  }

  function cycleMode() {
    const order: BreezeReadMode[] = ["webtoon", "single", "double"];
    const next = order[(order.indexOf(prefs.mode) + 1) % order.length];
    updatePrefs({ mode: next });
  }

  function schedulePageReport() {
    dirtyPageReport = true;
    if (reportTimer) clearTimeout(reportTimer);
    reportTimer = setTimeout(() => {
      reportTimer = null;
      flushPageReport();
    }, 600);
  }

  function flushPageReport() {
    if (reportTimer) {
      clearTimeout(reportTimer);
      reportTimer = null;
    }
    if (!dirtyPageReport || pages.length === 0) return;
    dirtyPageReport = false;
    onPageChange?.(currentPage, pages.length);
  }

  function prefetchAround(index: number) {
    for (const offset of [1, 2]) {
      const target = pages[index + offset];
      if (target) prefetchBreezeImage(uuid, target.url, target.extern);
    }
  }

  function setPage(index: number, scrollWebtoon = false) {
    if (pages.length === 0) return;
    const clamped = Math.max(0, Math.min(pages.length - 1, Math.floor(index)));
    currentPage = clamped;
    prefetchAround(clamped);
    schedulePageReport();
    if (scrollWebtoon && prefs.mode === "webtoon" && scrollEl) {
      const node = scrollEl.querySelector<HTMLElement>(`[data-page-index="${clamped}"]`);
      if (node) node.scrollIntoView({ behavior: "smooth", block: "start" });
    }
  }

  function stepSpread(delta: number) {
    if (spreads.length === 0) return;
    const nextIdx = activeSpreadIndex + delta;
    if (nextIdx < 0) {
      if (prevChapter) moveChapter(-1);
      return;
    }
    if (nextIdx >= spreads.length) {
      if (nextChapter) moveChapter(1);
      return;
    }
    const target = spreads[nextIdx][0];
    setPage(target, false);
  }

  function moveChapter(offset: number) {
    const idx = chapterIndex + offset;
    if (busy || idx < 0 || idx >= chapters.length) return;
    flushPageReport();
    onSelectChapter(chapters[idx]);
  }

  function handleClose() {
    flushPageReport();
    onClose();
  }

  function handlePageLoaded(index: number) {
    if (failedPages.has(index)) {
      const next = new Set(failedPages);
      next.delete(index);
      failedPages = next;
    }
    prefetchAround(index);
  }

  function handlePageError(index: number) {
    if (!failedPages.has(index)) {
      const next = new Set(failedPages);
      next.add(index);
      failedPages = next;
    }
  }

  function retryFailedPages() {
    retrySignal += 1;
  }

  function handleWebtoonScroll() {
    if (prefs.mode !== "webtoon" || !scrollEl || pages.length === 0) return;
    const containerRect = scrollEl.getBoundingClientRect();
    const probeY = containerRect.top + Math.min(180, containerRect.height * 0.35);
    const nodes = scrollEl.querySelectorAll<HTMLElement>("[data-page-index]");
    let bestIndex = currentPage;
    for (const node of nodes) {
      const rect = node.getBoundingClientRect();
      const idx = Number(node.dataset.pageIndex);
      if (!Number.isFinite(idx)) continue;
      if (rect.top <= probeY && rect.bottom >= probeY) {
        bestIndex = idx;
        break;
      }
      if (rect.top <= probeY) bestIndex = idx;
    }
    if (bestIndex !== currentPage) {
      currentPage = bestIndex;
      schedulePageReport();
    }
  }

  function handleCanvasClick(event: MouseEvent) {
    const target = event.target as HTMLElement | null;
    if (target?.closest("button, a, input, select, .bz-reader-bar, .bz-reader-scrubber, .bz-reader-drawer, .bz-reader-settings")) {
      return;
    }
    if (settingsOpen) {
      settingsOpen = false;
      return;
    }
    if (prefs.mode === "single" || prefs.mode === "double") {
      const stage = event.currentTarget as HTMLElement;
      const rect = stage.getBoundingClientRect();
      const ratio = rect.width > 0 ? (event.clientX - rect.left) / rect.width : 0.5;
      if (ratio < 0.3) {
        stepSpread(prefs.direction === "rtl" ? 1 : -1);
        return;
      }
      if (ratio > 0.7) {
        stepSpread(prefs.direction === "rtl" ? -1 : 1);
        return;
      }
    }
    hudVisible = !hudVisible;
  }

  function handleKeydown(event: KeyboardEvent) {
    const target = event.target as HTMLElement | null;
    const inField = target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.isContentEditable);
    if (event.key === "Escape") {
      event.preventDefault();
      if (settingsOpen) settingsOpen = false;
      else if (drawerOpen) drawerOpen = false;
      else handleClose();
      return;
    }
    if (inField) return;
    if (event.key === "[") {
      event.preventDefault();
      moveChapter(-1);
    } else if (event.key === "]") {
      event.preventDefault();
      moveChapter(1);
    } else if (event.key === "m" || event.key === "M") {
      event.preventDefault();
      cycleMode();
    } else if (event.key === "g" || event.key === "G") {
      event.preventDefault();
      drawerOpen = !drawerOpen;
    } else if (event.key === "h" || event.key === "H") {
      event.preventDefault();
      hudVisible = !hudVisible;
    } else if (event.key === "ArrowRight" || event.key === "PageDown") {
      event.preventDefault();
      if (prefs.mode === "webtoon") {
        if (scrollEl) {
          const atBottom = scrollEl.scrollTop + scrollEl.clientHeight >= scrollEl.scrollHeight - 24;
          if (atBottom && nextChapter) moveChapter(1);
          else scrollEl.scrollBy({ top: Math.max(240, scrollEl.clientHeight * 0.85), behavior: "smooth" });
        } else if (nextChapter) {
          moveChapter(1);
        }
      } else {
        stepSpread(event.key === "ArrowRight" && prefs.direction === "rtl" ? -1 : 1);
      }
    } else if (event.key === "ArrowLeft" || event.key === "PageUp") {
      event.preventDefault();
      if (prefs.mode === "webtoon") {
        if (scrollEl) {
          const atTop = scrollEl.scrollTop <= 24;
          if (atTop && prevChapter) moveChapter(-1);
          else scrollEl.scrollBy({ top: -Math.max(240, scrollEl.clientHeight * 0.85), behavior: "smooth" });
        } else if (prevChapter) {
          moveChapter(-1);
        }
      } else {
        stepSpread(event.key === "ArrowLeft" && prefs.direction === "rtl" ? 1 : -1);
      }
    }
  }

  // 章节切换时重置状态并恢复上次页码
  $effect(() => {
    const key = `${uuid}:${comicId}:${chapter.id}`;
    if (key === lastChapterKey) return;
    lastChapterKey = key;
    failedPages = new Set();
    const start = Math.max(0, Math.min(Math.max(0, pages.length - 1), Math.floor(initialPageIndex) || 0));
    currentPage = start;
    dirtyPageReport = false;
    void tick().then(() => {
      if (prefs.mode === "webtoon" && scrollEl) {
        if (start > 0) {
          const node = scrollEl.querySelector<HTMLElement>(`[data-page-index="${start}"]`);
          if (node) {
            node.scrollIntoView({ behavior: "auto", block: "start" });
            return;
          }
        }
        scrollEl.scrollTo({ top: 0, behavior: "auto" });
      }
    });
  });

  // 切到单页/双页时预取当前及后 2 页
  $effect(() => {
    if (prefs.mode !== "webtoon" && pages.length > 0) {
      prefetchAround(currentPage);
    }
  });

  onMount(() => {
    const timer = window.setTimeout(() => prefetchAround(currentPage), 50);
    return () => window.clearTimeout(timer);
  });

  onDestroy(() => {
    flushPageReport();
  });
</script>

<svelte:window onkeydown={handleKeydown} />

<div
  class="bz-reader"
  class:hud-hidden={!hudVisible}
  style={`--bz-paper-bg:${paperBg};--bz-paper-surface:${paperSurface};--bz-stage-pct:${prefs.widthPct}%;`}
  role="dialog"
  aria-modal="true"
  aria-label={`${comicTitle} · ${chapter.name}`}
>
  <header class="bz-reader-bar">
    <div class="bz-reader-bar-left">
      <Button variant="secondary" size="sm" press={handleClose}><Icon name="arrowLeft" size={15} />返回详情</Button>
      <div class="bz-reader-title">
        <span class="bz-reader-comic">{comicTitle}</span>
        <span class="bz-reader-chapter">
          {chapter.name}
          {#if pages.length > 0}
            <em class="bz-page-pill">第 {currentPage + 1} / {pages.length} 页</em>
          {/if}
        </span>
      </div>
    </div>

    <div class="bz-reader-mode-group" role="group" aria-label="阅读模式">
      {#each [
        { id: "webtoon", label: "条漫" },
        { id: "single", label: "单页" },
        { id: "double", label: "双页" },
      ] as opt (opt.id)}
        <button
          type="button"
          class="bz-mode-btn"
          class:is-active={prefs.mode === opt.id}
          aria-pressed={prefs.mode === opt.id}
          onclick={() => updatePrefs({ mode: opt.id as BreezeReadMode })}
        >{opt.label}</button>
      {/each}
    </div>

    <div class="bz-reader-nav">
      <button
        type="button"
        class="bz-hud-icon-btn"
        class:is-active={drawerOpen}
        aria-label="章节目录"
        aria-expanded={drawerOpen}
        onclick={() => { drawerOpen = !drawerOpen; settingsOpen = false; }}
      ><Icon name="list" size={15} /><span>目录</span></button>
      <button
        type="button"
        class="bz-hud-icon-btn"
        class:is-active={settingsOpen}
        aria-label="阅读设置"
        aria-expanded={settingsOpen}
        onclick={() => { settingsOpen = !settingsOpen; drawerOpen = false; }}
      ><Icon name="settings" size={15} /><span>设置</span></button>
      <Button variant="quiet" size="sm" disabled={!prevChapter || busy} press={() => moveChapter(-1)}>
        <Icon name="chevronLeft" size={15} />上一章
      </Button>
      <Button variant="secondary" size="sm" disabled={!nextChapter || busy} press={() => moveChapter(1)}>
        下一章<Icon name="chevronRight" size={15} />
      </Button>
    </div>
  </header>

  {#if settingsOpen}
    <aside class="bz-reader-settings" aria-label="阅读偏好设置">
      {#if prefs.mode !== "webtoon"}
        <div class="bz-setting-row">
          <span>翻页方向</span>
          <div class="bz-setting-chips">
            {#each [
              { id: "rtl", label: "从右向左 (RTL)" },
              { id: "ltr", label: "从左向右 (LTR)" },
            ] as dir (dir.id)}
              <button
                type="button"
                class:is-active={prefs.direction === dir.id}
                onclick={() => updatePrefs({ direction: dir.id as BreezeReadDirection })}
              >{dir.label}</button>
            {/each}
          </div>
        </div>
      {:else}
        <div class="bz-setting-row">
          <span>条漫宽度 <b>{prefs.widthPct}%</b></span>
          <input
            type="range"
            min="55"
            max="100"
            step="1"
            value={prefs.widthPct}
            aria-label="条漫宽度"
            oninput={(event) => updatePrefs({ widthPct: Number((event.currentTarget as HTMLInputElement).value) })}
          />
        </div>
      {/if}
      <div class="bz-setting-row">
        <span>纸张色调</span>
        <div class="bz-setting-chips">
          {#each [
            { id: "cinema", label: "暗房黑" },
            { id: "dark", label: "夜幕蓝" },
            { id: "warm", label: "暖棕纸" },
          ] as tone (tone.id)}
            <button
              type="button"
              class:is-active={prefs.paper === tone.id}
              onclick={() => updatePrefs({ paper: tone.id as BreezePaperTone })}
            >{tone.label}</button>
          {/each}
        </div>
      </div>
      <div class="bz-setting-keys">
        <span>快捷键：<code>M</code> 切换模式 · <code>G</code> 目录 · <code>H</code> 显隐栏 · <code>[ ]</code> 换章 · <code>Esc</code> 返回</span>
      </div>
    </aside>
  {/if}

  {#if drawerOpen}
    <aside class="bz-reader-drawer" aria-label="章节点选目录">
      <div class="bz-drawer-head">
        <div>
          <p class="bz-drawer-kicker">CHAPTERS</p>
          <h3>目录 ({chapters.length})</h3>
        </div>
        <div class="bz-drawer-actions">
          <button
            type="button"
            class="bz-mini-pill"
            onclick={() => (chapterReversed = !chapterReversed)}
          >{chapterReversed ? "倒序" : "正序"}</button>
          <button type="button" class="bz-drawer-close" aria-label="关闭目录" onclick={() => (drawerOpen = false)}>
            <Icon name="x" size={14} />
          </button>
        </div>
      </div>
      {#if chapters.length > 8}
        <label class="bz-drawer-search">
          <Icon name="search" size={13} />
          <input type="search" bind:value={chapterQuery} placeholder="筛选章节名称…" aria-label="筛选章节" />
        </label>
      {/if}
      <div class="bz-drawer-list">
        {#each visibleChapters as item (item.id)}
          <button
            type="button"
            class="bz-drawer-item"
            class:is-current={item.id === chapter.id}
            aria-current={item.id === chapter.id ? "true" : undefined}
            disabled={busy}
            onclick={() => {
              drawerOpen = false;
              if (item.id !== chapter.id) {
                flushPageReport();
                onSelectChapter(item);
              }
            }}
          >
            <span>{item.name}</span>
            {#if item.id === chapter.id}<small>当前</small>{/if}
          </button>
        {/each}
      </div>
    </aside>
  {/if}

  {#if errorMessage}
    <div class="bz-reader-error" role="alert">
      <span>{errorMessage}</span>
      <button type="button" onclick={() => onDismissError?.()}><Icon name="x" size={14} />关闭</button>
    </div>
  {/if}
  {#if busy}
    <div class="bz-reader-loading" role="status"><span class="spinner small"></span><span>正在切换章节…</span></div>
  {/if}

  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="bz-reader-scroll"
    class:is-paged={prefs.mode !== "webtoon"}
    bind:this={scrollEl}
    onscroll={handleWebtoonScroll}
    onclick={handleCanvasClick}
  >
    {#if prefs.mode === "webtoon"}
      <div class="bz-reader-pages" style={`max-width:min(1280px, ${prefs.widthPct}vw);`}>
        {#each pages as page, index (index)}
          {#key uuid + comicId + chapter.id + index}
            <BreezePageImage
              {uuid}
              url={page.url}
              extern={page.extern}
              {index}
              {comicId}
              chapterId={chapter.id}
              {retrySignal}
              onloaded={handlePageLoaded}
              onerror={handlePageError}
            />
          {/key}
        {/each}
      </div>
      <footer class="bz-reader-end">
        <span>本话完</span>
        <span>共 {pages.length} 页</span>
        {#if nextChapter}
          <Button variant="primary" press={() => moveChapter(1)}>继续下一章<Icon name="arrowRight" size={15} /></Button>
        {:else if prevChapter}
          <Button variant="secondary" press={() => moveChapter(-1)}>回到上一章</Button>
        {/if}
      </footer>
    {:else}
      <div class="bz-paged-stage" class:is-double={prefs.mode === "double" && displaySpread.length === 2}>
        {#each displaySpread as pageIndex (pageIndex)}
          {@const page = pages[pageIndex]}
          {#if page}
            {#key uuid + comicId + chapter.id + pageIndex}
              <div class="bz-paged-slot">
                <BreezePageImage
                  {uuid}
                  url={page.url}
                  extern={page.extern}
                  index={pageIndex}
                  {comicId}
                  chapterId={chapter.id}
                  eager={true}
                  fitMode="height"
                  {retrySignal}
                  onloaded={handlePageLoaded}
                  onerror={handlePageError}
                />
              </div>
            {/key}
          {/if}
        {/each}
      </div>
    {/if}
  </div>

  {#if pages.length > 0}
    <footer class="bz-reader-scrubber" aria-label="阅读进度控制栏">
      <span class="bz-scrub-label">{currentPage + 1} / {pages.length}</span>
      <input
        class="bz-scrub-range"
        type="range"
        min="1"
        max={pages.length}
        step="1"
        value={currentPage + 1}
        aria-label="页码进度"
        oninput={(event) => setPage(Number((event.currentTarget as HTMLInputElement).value) - 1, true)}
      />
      <span class="bz-scrub-pct">{progressPct}%</span>
      {#if failedPages.size > 0}
        <button type="button" class="bz-retry-failed" onclick={retryFailedPages}>
          <Icon name="refresh" size={13} />重试失败页 ({failedPages.size})
        </button>
      {/if}
      {#if prefs.mode !== "webtoon"}
        <button
          type="button"
          class="bz-dir-pill"
          onclick={() => updatePrefs({ direction: prefs.direction === "rtl" ? "ltr" : "rtl" })}
        >{prefs.direction === "rtl" ? "RTL ←" : "LTR →"}</button>
      {/if}
    </footer>
  {/if}
</div>

<style>
  .bz-reader {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: flex;
    flex-direction: column;
    background: var(--bz-paper-bg, #07070a);
    color: var(--v2-color-text, #f0ede6);
  }
  .bz-reader-bar {
    position: absolute;
    top: 0;
    right: 0;
    left: 0;
    z-index: 5;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 58px;
    padding: 8px 16px;
    padding-top: max(8px, env(safe-area-inset-top));
    border-bottom: 1px solid rgba(255, 255, 255, 0.1);
    background: color-mix(in srgb, var(--bz-paper-bg, #07070a) 78%, transparent);
    backdrop-filter: blur(18px);
    transition: opacity 180ms ease, transform 180ms ease;
  }
  .bz-reader.hud-hidden .bz-reader-bar {
    opacity: 0;
    transform: translateY(-100%);
    pointer-events: none;
  }
  .bz-reader-bar-left { display: flex; align-items: center; gap: 12px; min-width: 0; flex: 1; }
  .bz-reader-title { min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .bz-reader-comic { color: var(--text-secondary, #aeb6c6); font-size: 11px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .bz-reader-chapter { display: flex; align-items: center; gap: 8px; color: var(--text-primary, #f2f4f8); font-size: 13.5px; font-weight: 650; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .bz-page-pill {
    flex: 0 0 auto;
    padding: 1px 7px;
    border: 1px solid color-mix(in srgb, var(--accent, #e8557f) 45%, transparent);
    border-radius: 999px;
    background: color-mix(in srgb, var(--accent, #e8557f) 14%, transparent);
    color: var(--accent, #e8557f);
    font: 600 10.5px/1.5 var(--font-mono, monospace);
    font-style: normal;
  }
  .bz-reader-mode-group {
    display: inline-flex;
    align-items: center;
    padding: 3px;
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.05);
    flex: 0 0 auto;
  }
  .bz-mode-btn {
    padding: 4px 10px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--text-secondary, #aeb6c6);
    font: 600 11.5px/1 var(--font-ui, sans-serif);
    cursor: pointer;
    transition: background 140ms ease, color 140ms ease;
  }
  .bz-mode-btn.is-active {
    background: var(--accent, #e8557f);
    color: #fff;
  }
  .bz-reader-nav { display: flex; align-items: center; gap: 6px; flex: 0 0 auto; }
  .bz-hud-icon-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-height: 30px;
    padding: 0 9px;
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.04);
    color: var(--text-secondary, #aeb6c6);
    font: 550 12px/1 var(--font-ui, sans-serif);
    cursor: pointer;
    transition: border-color 140ms ease, color 140ms ease, background 140ms ease;
  }
  .bz-hud-icon-btn:hover, .bz-hud-icon-btn.is-active {
    border-color: color-mix(in srgb, var(--accent, #e8557f) 55%, transparent);
    background: color-mix(in srgb, var(--accent, #e8557f) 14%, transparent);
    color: var(--text-primary, #f2f4f8);
  }

  .bz-reader-settings {
    position: absolute;
    top: 66px;
    right: 16px;
    z-index: 7;
    width: min(320px, calc(100vw - 32px));
    padding: 14px;
    border: 1px solid rgba(255, 255, 255, 0.14);
    border-radius: 12px;
    background: color-mix(in srgb, var(--bz-paper-surface, #101014) 94%, transparent);
    backdrop-filter: blur(20px);
    box-shadow: 0 18px 42px rgba(0, 0, 0, 0.55);
    display: grid;
    gap: 12px;
  }
  .bz-setting-row { display: grid; gap: 7px; font-size: 12px; color: var(--text-secondary, #aeb6c6); }
  .bz-setting-row b { color: var(--accent, #e8557f); font-family: var(--font-mono, monospace); }
  .bz-setting-row input[type="range"] { width: 100%; accent-color: var(--accent, #e8557f); }
  .bz-setting-chips { display: flex; flex-wrap: wrap; gap: 6px; }
  .bz-setting-chips button {
    padding: 5px 10px;
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.04);
    color: var(--text-secondary, #aeb6c6);
    font: 500 11.5px/1 var(--font-ui, sans-serif);
    cursor: pointer;
  }
  .bz-setting-chips button.is-active {
    border-color: var(--accent, #e8557f);
    background: color-mix(in srgb, var(--accent, #e8557f) 18%, transparent);
    color: var(--text-primary, #f2f4f8);
  }
  .bz-setting-keys {
    padding-top: 8px;
    border-top: 1px solid rgba(255, 255, 255, 0.08);
    color: var(--text-muted, #6b7488);
    font-size: 11px;
    line-height: 1.5;
  }
  .bz-setting-keys code {
    padding: 1px 4px;
    border: 1px solid rgba(255, 255, 255, 0.14);
    border-radius: 4px;
    font-family: var(--font-mono, monospace);
    color: var(--text-primary, #f2f4f8);
  }

  .bz-reader-drawer {
    position: absolute;
    top: 58px;
    right: 0;
    bottom: 0;
    z-index: 6;
    width: min(320px, 86vw);
    display: flex;
    flex-direction: column;
    border-left: 1px solid rgba(255, 255, 255, 0.12);
    background: color-mix(in srgb, var(--bz-paper-surface, #101014) 94%, transparent);
    backdrop-filter: blur(22px);
    box-shadow: -12px 0 36px rgba(0, 0, 0, 0.5);
  }
  .bz-drawer-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
    padding: 14px 14px 10px;
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
  }
  .bz-drawer-kicker { margin: 0 0 2px; color: var(--accent, #e8557f); font: 700 9.5px/1 var(--font-mono, monospace); letter-spacing: 0.12em; }
  .bz-drawer-head h3 { margin: 0; font-size: 15px; font-weight: 650; }
  .bz-drawer-actions { display: flex; align-items: center; gap: 6px; }
  .bz-mini-pill {
    padding: 3px 8px;
    border: 1px solid rgba(255, 255, 255, 0.14);
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.05);
    color: var(--text-secondary, #aeb6c6);
    font-size: 11px;
    cursor: pointer;
  }
  .bz-drawer-close {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 6px;
    background: transparent;
    color: var(--text-secondary, #aeb6c6);
    cursor: pointer;
  }
  .bz-drawer-search {
    display: flex;
    align-items: center;
    gap: 7px;
    margin: 10px 12px 4px;
    padding: 0 10px;
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 7px;
    background: rgba(0, 0, 0, 0.25);
    color: var(--text-muted, #6b7488);
  }
  .bz-drawer-search input {
    width: 100%;
    height: 32px;
    border: 0;
    outline: 0;
    background: transparent;
    color: var(--text-primary, #f2f4f8);
    font: inherit;
    font-size: 12px;
  }
  .bz-drawer-list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 8px 10px 72px;
    display: grid;
    gap: 4px;
    align-content: start;
  }
  .bz-drawer-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 9px 10px;
    border: 1px solid transparent;
    border-radius: 7px;
    background: transparent;
    color: var(--text-secondary, #aeb6c6);
    font-size: 12.5px;
    text-align: left;
    cursor: pointer;
  }
  .bz-drawer-item span { min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .bz-drawer-item:hover { background: rgba(255, 255, 255, 0.06); color: var(--text-primary, #f2f4f8); }
  .bz-drawer-item.is-current {
    border-color: color-mix(in srgb, var(--accent, #e8557f) 55%, transparent);
    background: color-mix(in srgb, var(--accent, #e8557f) 14%, transparent);
    color: var(--text-primary, #f2f4f8);
  }
  .bz-drawer-item small { color: var(--accent, #e8557f); font-size: 10.5px; font-weight: 600; flex: 0 0 auto; }

  .bz-reader-error, .bz-reader-loading {
    position: absolute;
    top: 58px;
    right: 0;
    left: 0;
    z-index: 4;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 9px;
    padding: 8px 14px;
    background: color-mix(in srgb, #e87c7c 16%, var(--bz-paper-surface, #101014));
    color: var(--text-primary, #f2f4f8);
    font-size: 12px;
  }
  .bz-reader-loading { background: color-mix(in srgb, var(--accent, #e8557f) 16%, var(--bz-paper-surface, #101014)); }
  .bz-reader-error button {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px 8px;
    border: 1px solid rgba(255, 255, 255, 0.16);
    border-radius: 5px;
    background: transparent;
    color: inherit;
    font-size: 11px;
    cursor: pointer;
  }

  .bz-reader-scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
    overscroll-behavior: contain;
    background: var(--bz-paper-bg, #07070a);
    padding-top: 58px;
    padding-bottom: 64px;
  }
  .bz-reader-scroll.is-paged {
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    padding: 58px 16px 64px;
  }
  .bz-reader-pages {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    width: 100%;
    margin: 0 auto;
    padding: 10px 8px 0;
    box-sizing: border-box;
  }
  .bz-paged-stage {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    width: 100%;
    height: 100%;
  }
  .bz-paged-stage.is-double .bz-paged-slot {
    max-width: calc(50% - 4px);
  }
  .bz-paged-slot {
    display: flex;
    align-items: center;
    justify-content: center;
    max-width: 100%;
    max-height: 100%;
  }
  .bz-reader-end {
    display: flex;
    align-items: center;
    justify-content: center;
    flex-wrap: wrap;
    gap: 8px 14px;
    max-width: 1040px;
    margin: 0 auto;
    padding: 26px 16px 40px;
    color: var(--text-muted, #6b7488);
    font-size: 12px;
  }
  .bz-reader-end > span:first-child { color: var(--text-secondary, #aeb6c6); letter-spacing: 0.14em; }

  .bz-reader-scrubber {
    position: absolute;
    right: 50%;
    bottom: max(12px, env(safe-area-inset-bottom));
    transform: translateX(50%);
    z-index: 5;
    display: flex;
    align-items: center;
    gap: 12px;
    width: min(680px, calc(100vw - 24px));
    padding: 8px 14px;
    border: 1px solid rgba(255, 255, 255, 0.14);
    border-radius: 999px;
    background: color-mix(in srgb, var(--bz-paper-surface, #101014) 84%, transparent);
    backdrop-filter: blur(18px);
    box-shadow: 0 14px 34px rgba(0, 0, 0, 0.52);
    transition: opacity 180ms ease, transform 180ms ease;
  }
  .bz-reader.hud-hidden .bz-reader-scrubber {
    opacity: 0;
    transform: translate(50%, 130%);
    pointer-events: none;
  }
  .bz-scrub-label, .bz-scrub-pct {
    flex: 0 0 auto;
    font: 600 11.5px/1 var(--font-mono, monospace);
    font-variant-numeric: tabular-nums;
    color: var(--text-secondary, #aeb6c6);
  }
  .bz-scrub-pct { color: var(--accent, #e8557f); }
  .bz-scrub-range { flex: 1; min-width: 80px; accent-color: var(--accent, #e8557f); cursor: pointer; }
  .bz-retry-failed, .bz-dir-pill {
    flex: 0 0 auto;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 4px 9px;
    border: 1px solid rgba(255, 255, 255, 0.16);
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.06);
    color: var(--text-primary, #f2f4f8);
    font-size: 11px;
    cursor: pointer;
  }
  .bz-retry-failed {
    border-color: rgba(248, 113, 113, 0.45);
    color: #fca5a5;
  }

  .spinner.small {
    width: 12px;
    height: 12px;
    border: 1.5px solid rgba(255, 255, 255, 0.2);
    border-top-color: var(--accent, #e8557f);
    border-radius: 999px;
    animation: bz-reader-spin 700ms linear infinite;
  }
  @keyframes bz-reader-spin { to { transform: rotate(360deg); } }

  @media (max-width: 840px) {
    .bz-reader-bar { flex-wrap: wrap; padding-bottom: 8px; }
    .bz-reader-mode-group { order: 3; }
    .bz-hud-icon-btn span { display: none; }
    .bz-reader-scroll { padding-top: 96px; }
  }
  @media (prefers-reduced-motion: reduce) {
    .bz-reader-bar, .bz-reader-scrubber, .bz-mode-btn, .bz-hud-icon-btn, .spinner.small { transition: none; animation: none; }
  }
  :global([data-motion="reduce"]) .bz-reader-bar,
  :global([data-motion="reduce"]) .bz-reader-scrubber,
  :global([data-motion="reduce"]) .bz-mode-btn,
  :global([data-motion="reduce"]) .bz-hud-icon-btn,
  :global([data-motion="reduce"]) .spinner.small { transition: none; animation: none; }
</style>
