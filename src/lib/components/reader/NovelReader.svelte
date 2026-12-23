<script lang="ts">
  // 小说阅读器（Japanese Bunkobon editorial reader + FR-11 history contract）
  //
  // 职责：章节文本渲染 + 滚动/双栏翻页进度（0~1）debounce 500ms 上报 `history_upsert`；
  // `initialScrollPct` 进入后在内容渲染完成后（tick + 两帧 rAF）恢复位置；
  // `onDestroy` 立即 flush 一次。
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import '../../styles/bunkobon-reader.css';
  import { buildHistoryId, upsertHistory } from '../../history/historyApi';
  import type { HistoryItem } from '../../history/types';
  import {
    DEFAULT_READER_PREFERENCES,
    clampReaderPreferences,
    getReaderFontStack,
    getReaderPaperTokens,
    readReaderPreferences,
    saveReaderPreferences,
    type ReaderPreferences,
  } from '../../stores/readerSettings';
  import Icon from '../Icon.svelte';
  import ReaderChapterDrawer, { type ReaderChapterItem } from './ReaderChapterDrawer.svelte';
  import ReaderTypographySheet from './ReaderTypographySheet.svelte';

  let {
    contentId,
    sourceId,
    chapterId,
    chapterTitle,
    title = '',
    cover = null,
    content,
    initialScrollPct = 0,
    onclose,
    chapters = [],
    onSelectChapter,
    initialPreferences,
  }: {
    contentId: string;
    sourceId: string;
    chapterId: string;
    chapterTitle: string;
    title?: string;
    cover?: string | null;
    /** 章节全文（纯文本，按段落渲染） */
    content: string;
    /** 从历史进入时传入的滚动百分比（0~1）；默认 0 = 顶部 */
    initialScrollPct?: number;
    onclose?: () => void;
    /** 可选章节目录（提供时显示目次抽屉入口） */
    chapters?: ReaderChapterItem[];
    /** 可选章节切换回调 */
    onSelectChapter?: (chapterId: string) => void;
    /** 可选初始排版覆盖（便于调用方或测试注入） */
    initialPreferences?: Partial<ReaderPreferences>;
  } = $props();

  let prefs = $state<ReaderPreferences>(
    untrack(() => clampReaderPreferences({ ...readReaderPreferences(), ...initialPreferences })),
  );

  let containerEl = $state<HTMLElement | null>(null);
  let reportTimer: ReturnType<typeof setTimeout> | null = null;
  let lastReported = -1;
  let lastScrollPos = 0;

  let chromeVisible = $state(true);
  let typographyOpen = $state(false);
  let chapterDrawerOpen = $state(false);

  let scrollPct = $state(untrack(() => Math.min(1, Math.max(0, initialScrollPct || 0))));
  let currentSpreadPage = $state(1);
  let totalSpreadPages = $state(1);

  const paperTokens = $derived(getReaderPaperTokens(prefs.paper));
  const fontStack = $derived(getReaderFontStack(prefs.fontFamily));
  const isPaged = $derived(prefs.layoutMode === 'paged-two-column');
  const hasChapters = $derived(chapters.length > 0);
  const progressPercentLabel = $derived(`${Math.round(scrollPct * 100)}%`);
  const folioPageLabel = $derived(
    isPaged ? `${currentSpreadPage} / ${totalSpreadPages} · ${progressPercentLabel}` : progressPercentLabel,
  );
  const paragraphs = $derived(content ? content.split(/\n+/) : []);

  const readerInlineStyle = $derived(
    [
      `--bunko-bg: ${paperTokens.bg}`,
      `--bunko-text: ${paperTokens.text}`,
      `--bunko-muted: ${paperTokens.muted}`,
      `--bunko-surface: ${paperTokens.surface}`,
      `--bunko-chrome-bg: ${paperTokens.chromeBg}`,
      `--bunko-border: ${paperTokens.border}`,
      `--bunko-hairline: ${paperTokens.hairline}`,
      `--bunko-accent: ${paperTokens.accent}`,
      `--bunko-accent-soft: ${paperTokens.accentSoft}`,
      `--bunko-grain-opacity: ${paperTokens.grainOpacity}`,
      `--bunko-font-family: ${fontStack}`,
      `--bunko-font-size: ${prefs.fontSizePx}px`,
      `--bunko-line-height: ${prefs.lineHeight}`,
      `--bunko-measure: ${prefs.maxMeasureCh}ch`,
      `--bunko-para-gap: ${prefs.paragraphSpacingEm}em`,
      `--bunko-indent: ${prefs.firstLineIndent ? '2em' : '0'}`,
    ].join('; '),
  );

  function computeScrollPct(): number {
    if (!containerEl) return 0;
    if (isPaged) {
      const denominator = containerEl.scrollWidth - containerEl.clientWidth;
      if (denominator <= 0) return 0;
      return Math.min(1, Math.max(0, containerEl.scrollLeft / denominator));
    }
    const { scrollTop, scrollHeight, clientHeight } = containerEl;
    const denominator = scrollHeight - clientHeight;
    if (denominator <= 0) return 0; // 除零保护：内容不足一屏时记 0
    return Math.min(1, Math.max(0, scrollTop / denominator));
  }

  function updatePagedMetrics(overrideLeft?: number) {
    if (!containerEl || !isPaged) {
      currentSpreadPage = 1;
      totalSpreadPages = 1;
      return;
    }
    const width = Math.max(1, containerEl.clientWidth);
    const total = Math.max(1, Math.ceil((containerEl.scrollWidth - 1) / width));
    const left = overrideLeft ?? containerEl.scrollLeft;
    const page = Math.min(total, Math.max(1, Math.round(left / width) + 1));
    totalSpreadPages = total;
    currentSpreadPage = page;
  }

  function reportScroll(pct: number) {
    if (Math.abs(pct - lastReported) < 0.002) return; // 1 万条级防抖：微小位移不重复写
    lastReported = pct;
    const item: HistoryItem = {
      id: buildHistoryId(contentId, sourceId, chapterId),
      contentId,
      contentType: 'novel',
      title: title || chapterTitle || '小说',
      cover,
      sourceId,
      chapterId,
      chapterTitle,
      pageIndex: 0,
      positionSec: 0,
      scrollPct: pct,
      progress: pct,
      updatedAt: Date.now(),
      deviceId: '',
      deleted: false,
    };
    void upsertHistory(item).catch(() => {});
  }

  function scheduleReport(pct: number) {
    if (reportTimer) clearTimeout(reportTimer);
    reportTimer = setTimeout(() => reportScroll(pct), 500);
  }

  function syncChromeFromScroll(pos: number) {
    if (!prefs.autoHideChrome) {
      chromeVisible = true;
      lastScrollPos = pos;
      return;
    }
    if (pos <= 8) {
      chromeVisible = true;
    } else if (pos - lastScrollPos > 10) {
      chromeVisible = false;
    } else if (lastScrollPos - pos > 6) {
      chromeVisible = true;
    }
    lastScrollPos = pos;
  }

  function onScroll() {
    if (!containerEl) return;
    const pct = computeScrollPct();
    scrollPct = pct;
    const pos = isPaged ? containerEl.scrollLeft : containerEl.scrollTop;
    syncChromeFromScroll(pos);
    if (isPaged) updatePagedMetrics(pos);
    scheduleReport(pct);
  }

  function pageBy(delta: 1 | -1) {
    if (!containerEl || !isPaged) return;
    const step = Math.max(1, containerEl.clientWidth);
    const maxLeft = Math.max(0, containerEl.scrollWidth - containerEl.clientWidth);
    const nextLeft = Math.min(maxLeft, Math.max(0, containerEl.scrollLeft + delta * step));
    if (typeof containerEl.scrollTo === 'function') {
      containerEl.scrollTo({ left: nextLeft, behavior: 'auto' });
    }
    if (containerEl.scrollLeft !== nextLeft) {
      try {
        containerEl.scrollLeft = nextLeft;
      } catch {
        // Ignore read-only mocked scrollLeft in unit tests.
      }
    }
    const pct = maxLeft <= 0 ? 0 : Math.min(1, Math.max(0, nextLeft / maxLeft));
    scrollPct = pct;
    updatePagedMetrics(nextLeft);
    syncChromeFromScroll(nextLeft);
    scheduleReport(pct);
  }

  function handleWindowKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      if (typographyOpen) {
        typographyOpen = false;
        event.preventDefault();
        return;
      }
      if (chapterDrawerOpen) {
        chapterDrawerOpen = false;
        event.preventDefault();
        return;
      }
      if (!chromeVisible) {
        chromeVisible = true;
        event.preventDefault();
      }
      return;
    }

    if (!isPaged || typographyOpen || chapterDrawerOpen) return;
    const target = event.target as HTMLElement | null;
    if (target && ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName)) return;

    if (event.key === 'ArrowRight') {
      event.preventDefault();
      pageBy(1);
    } else if (event.key === 'ArrowLeft') {
      event.preventDefault();
      pageBy(-1);
    } else if (event.key === ' ') {
      event.preventDefault();
      pageBy(event.shiftKey ? -1 : 1);
    }
  }

  function handleReaderClick(event: MouseEvent) {
    if (typographyOpen || chapterDrawerOpen) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest('button, a, input, select, textarea, label')) return;
    const selection = typeof window !== 'undefined' ? window.getSelection?.()?.toString() : '';
    if (selection) return;
    if (prefs.autoHideChrome) {
      chromeVisible = !chromeVisible;
    }
  }

  function revealChrome() {
    chromeVisible = true;
  }

  function updatePreferences(patch: Partial<ReaderPreferences>) {
    prefs = saveReaderPreferences({ ...prefs, ...patch });
    if (!prefs.autoHideChrome) chromeVisible = true;
    void tick().then(() => {
      updatePagedMetrics();
      scrollPct = computeScrollPct();
    });
  }

  function resetPreferences() {
    prefs = saveReaderPreferences(DEFAULT_READER_PREFERENCES);
    chromeVisible = true;
    void tick().then(() => {
      updatePagedMetrics();
      scrollPct = computeScrollPct();
    });
  }

  function toggleTypography() {
    typographyOpen = !typographyOpen;
    if (typographyOpen) {
      chapterDrawerOpen = false;
      chromeVisible = true;
    }
  }

  function toggleChapterDrawer() {
    chapterDrawerOpen = !chapterDrawerOpen;
    if (chapterDrawerOpen) {
      typographyOpen = false;
      chromeVisible = true;
    }
  }

  async function restorePosition() {
    if (!containerEl) return;
    await tick();
    if (initialScrollPct <= 0) {
      updatePagedMetrics();
      return;
    }
    // 等两帧 rAF：让字体/图片加载后真实滚动尺寸稳定下来，再恢复位置。
    await new Promise<void>((resolve) => {
      if (typeof window === 'undefined' || typeof requestAnimationFrame !== 'function') {
        resolve();
        return;
      }
      requestAnimationFrame(() =>
        requestAnimationFrame(() => {
          if (!containerEl) {
            resolve();
            return;
          }
          if (isPaged) {
            const denominator = containerEl.scrollWidth - containerEl.clientWidth;
            const left = initialScrollPct * Math.max(0, denominator);
            containerEl.scrollTo({ left });
            lastScrollPos = left;
            updatePagedMetrics(left);
          } else {
            const denominator = containerEl.scrollHeight - containerEl.clientHeight;
            const top = initialScrollPct * Math.max(0, denominator);
            containerEl.scrollTo({ top });
            lastScrollPos = top;
          }
          scrollPct = Math.min(1, Math.max(0, initialScrollPct));
          resolve();
        }),
      );
    });
  }

  function handleResize() {
    if (isPaged) updatePagedMetrics();
  }

  onMount(() => {
    void restorePosition();
  });

  onDestroy(() => {
    if (reportTimer) clearTimeout(reportTimer);
    reportScroll(computeScrollPct());
  });
</script>

<svelte:window onkeydown={handleWindowKeydown} onresize={handleResize} />

<div
  class="novel-reader bunko-reader"
  style={readerInlineStyle}
  data-testid="novel-reader"
  data-paper={prefs.paper}
  data-layout-mode={prefs.layoutMode}
  data-chrome-hidden={!chromeVisible ? 'true' : 'false'}
>
  <div class="bunko-paper-grain" aria-hidden="true"></div>

  <div
    class="bunko-chrome-hover-zone"
    data-testid="novel-chrome-hover-zone"
    aria-hidden="true"
    onmouseenter={revealChrome}
  ></div>

  <header
    class="novel-toolbar bunko-toolbar"
    class:is-hidden={!chromeVisible}
    data-testid="novel-toolbar"
  >
    <div class="bunko-toolbar-left">
      {#if onclose}
        <button
          type="button"
          class="bunko-icon-btn"
          onclick={onclose}
          aria-label="关闭阅读器"
          data-testid="novel-close"
        >
          <Icon name="x" size={16} />
        </button>
      {/if}
      {#if hasChapters}
        <button
          type="button"
          class="bunko-tool-btn"
          onclick={toggleChapterDrawer}
          aria-expanded={chapterDrawerOpen}
          aria-label="打开章节目录"
          data-testid="novel-chapters-toggle"
        >
          <Icon name="list" size={14} />
          <span>目录</span>
        </button>
      {/if}
    </div>

    <div class="bunko-toolbar-center">
      <strong class="bunko-toolbar-title" data-testid="novel-chapter-title">{chapterTitle}</strong>
      {#if title && title !== chapterTitle}
        <span class="bunko-toolbar-subtitle">{title}</span>
      {/if}
    </div>

    <div class="bunko-toolbar-actions">
      <button
        type="button"
        class="bunko-tool-btn"
        onclick={toggleTypography}
        aria-expanded={typographyOpen}
        aria-label="排版设置"
        data-testid="novel-typography-toggle"
      >
        <Icon name="book" size={14} />
        <span>排版</span>
      </button>
    </div>
  </header>

  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    bind:this={containerEl}
    class="novel-scroll bunko-scroll"
    class:is-paged-two-column={isPaged}
    data-testid="novel-scroll"
    onscroll={onScroll}
    onclick={handleReaderClick}
    role="region"
    aria-label="小说正文"
  >
    {#if !content}
      <div class="novel-empty" data-testid="novel-empty">
        <Icon name="collection" size={28} />
        <span>暂无章节内容</span>
      </div>
    {:else}
      <article
        class="novel-article bunko-article"
        class:bunko-article--paged={isPaged}
      >
        <div class="bunko-frontispiece" data-testid="novel-frontispiece">
          <span class="bunko-frontispiece-label">{title || 'CHAPTER'}</span>
          <h2 class="bunko-frontispiece-title">{chapterTitle}</h2>
          <div class="bunko-frontispiece-rule" aria-hidden="true"></div>
        </div>

        {#each paragraphs as paragraph, index (index)}
          <p>{paragraph}</p>
        {/each}
      </article>
    {/if}
  </div>

  {#if isPaged && content}
    <button
      type="button"
      class="bunko-page-nav bunko-page-nav--prev"
      onclick={() => pageBy(-1)}
      aria-label="上一页"
      data-testid="novel-page-prev"
    >
      <Icon name="chevronLeft" size={18} />
    </button>
    <button
      type="button"
      class="bunko-page-nav bunko-page-nav--next"
      onclick={() => pageBy(1)}
      aria-label="下一页"
      data-testid="novel-page-next"
    >
      <Icon name="chevronRight" size={18} />
    </button>
  {/if}

  <div class="bunko-folio" data-testid="novel-folio" aria-hidden="true">
    <span class="bunko-folio-chapter">{chapterTitle}</span>
    <span class="bunko-folio-page">{folioPageLabel}</span>
  </div>

  <div
    class="bunko-progress-track"
    data-testid="novel-progress-filament"
    aria-hidden="true"
  >
    <div class="bunko-progress-fill" style="width: {(scrollPct * 100).toFixed(2)}%;"></div>
  </div>

  <ReaderChapterDrawer
    open={chapterDrawerOpen}
    {chapters}
    activeChapterId={chapterId}
    {onSelectChapter}
    onClose={() => (chapterDrawerOpen = false)}
  />

  <ReaderTypographySheet
    open={typographyOpen}
    preferences={prefs}
    onChange={updatePreferences}
    onReset={resetPreferences}
    onClose={() => (typographyOpen = false)}
  />
</div>

<style>
  .novel-empty {
    display: grid;
    min-height: 60vh;
    place-content: center;
    justify-items: center;
    gap: 0.5rem;
    color: var(--bunko-muted);
  }
</style>
