<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import StorageNotice from "../features/reading-history/StorageNotice.svelte";
  import { downloadStart, openUrl } from "../api";
  import { novelStore } from "../features/novel/store.svelte";
  import { scheduleOfflineChapters } from "../features/offline/scheduler";
  import { offlineSupportsSource } from "../features/offline/model";
  import type { NovelBook, NovelChapter, NovelSource } from "../features/novel/types";
  import { uiStore } from "../stores/ui.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import Icon from "./Icon.svelte";
  import { PageShell, PageHeader, FilterBar, AsyncState } from "./ui-v2";
  import { platformStore } from "../platform/runtime.svelte";
  import { navigateTo, routerStore, closeTopOverlay } from "../stores/router.svelte";
  import { displayProfile } from "../features/windows-handheld/profile.svelte";
  import { mediaSurface } from "../features/windows-handheld/mediaSession";
  import VirtualList from "../features/windows-handheld/VirtualList.svelte";
  import { chapterStatus } from "../features/windows-handheld/chapterStatus";
  import { readingRepository, type ReadingPosition } from "../features/reading-history/repository";
  import { offlineApi, type OfflineChapter } from "../api/offline";
  import HandheldMediaShell from "../features/handheld/HandheldMediaShell.svelte";
  import type { NovelReadingMode } from "../features/handheld/mediaTypes";
  import {
    estimateNovelReading,
    isInNovelShelf,
    loadNovelShelf,
    splitNovelParagraphs,
    toggleNovelShelf,
    type NovelFontFamily,
    type NovelMeasure,
    type NovelShelfEntry,
    type NovelTheme,
  } from "../features/novel/novelShelf";

  const READER_PREFS_KEY = "moeplay-novel-reader-prefs-v1";
  const HOT_NOVEL_KEYWORDS = ["诡秘之主", "三体", "Pride and Prejudice", "红楼梦"] as const;

  let searchInput = $state("");
  let searchInputEl = $state<HTMLInputElement | null>(null);
  let readerElement = $state<HTMLElement | null>(null);
  let restoredReaderKey = $state("");
  let readerRestoreRequest = 0;
  let fontSize = $state(19);
  let lineHeight = $state(1.9);
  let readerTheme = $state<NovelTheme>("dark");
  let readerFont = $state<NovelFontFamily>("serif");
  let readerMeasure = $state<NovelMeasure>("normal");
  let readerIndent = $state(true);
  let immersiveChrome = $state(false);
  let readingMode = $state<NovelReadingMode>("scroll");
  let selectedSource = $state<NovelSource>(novelStore.source);
  let lastChapterAttempt = $state<NovelChapter | null>(null);
  let selectedOfflineChapterIds = $state<Set<string>>(new Set());
  let offlineFollowing = $state(5);
  let offlineBusy = $state(false);
  let progressFrame = 0;
  let restoring = true;
  let liveProgressPct = $state(0);
  let readerSettingsOpen = $state(false);
  let readerChaptersOpen = $state(false);
  let desktopChaptersOpen = $state(false);
  let drawerChapterQuery = $state("");
  let drawerChapterReversed = $state(false);
  let chapterQuery = $state("");
  let chapterReversed = $state(false);
  let shelfBooks = $state<NovelShelfEntry[]>([]);
  let preferenceBook = "";
  let chapterPositions = $state<ReadingPosition[]>(readingRepository.positions);
  let offlineChapters = $state<OfflineChapter[]>([]);
  onMount(() => {
    shelfBooks = loadNovelShelf();
    return readingRepository.subscribe(() => { chapterPositions = [...readingRepository.positions]; });
  });

  $effect(() => {
    if (uiStore.focusSearchSignal > 0 && uiStore.focusSearchScope === "novel" && searchInputEl) {
      searchInputEl.focus({ preventScroll: true });
      searchInputEl.select?.();
      uiStore.consumeFocusSearchSignal();
    }
  });
  $effect(() => {
    if (!displayProfile.enabled || !readerChaptersOpen) return;
    let active = true;
    void offlineApi.list().then(rows => { if (active) offlineChapters = rows ?? []; }).catch(() => { if (active) offlineChapters = []; });
    return () => { active = false; };
  });
  function chapterState(id: string) {
    const book = novelStore.detail?.book;
    const saved = chapterPositions.find(p => p.kind === "novel" && p.source === book?.source && p.contentId === book?.id && p.chapterId === id);
    const offline = offlineChapters.find(p => p.contentType === "novel" && p.sourceId === book?.source && p.contentId === book?.id && p.chapterId === id);
    return chapterStatus(saved, offline, novelStore.content?.chapter.id === id);
  }

  function applyReaderPrefs(key: string) {
    try {
      const saved = JSON.parse(localStorage.getItem(key) ?? localStorage.getItem(READER_PREFS_KEY) ?? "{}");
      fontSize = typeof saved.fontSize === "number" ? Math.max(15, Math.min(30, saved.fontSize)) : 19;
      lineHeight = typeof saved.lineHeight === "number" ? Math.max(1.45, Math.min(2.5, saved.lineHeight)) : 1.9;
      readerTheme = ["dark", "ink", "paper", "sepia"].includes(saved.theme) ? saved.theme : "dark";
      readerFont = saved.font === "sans" ? "sans" : "serif";
      readerMeasure = ["narrow", "normal", "wide"].includes(saved.measure) ? saved.measure : "normal";
      readerIndent = typeof saved.indent === "boolean" ? saved.indent : true;
      readingMode = saved.readingMode === "paged" || saved.readingMode === "scroll" ? saved.readingMode : displayProfile.enabled ? "paged" : "scroll";
    } catch { readingMode = displayProfile.enabled ? "paged" : "scroll"; }
  }

  $effect(() => {
    const book = novelStore.detail?.book;
    if (!displayProfile.enabled || !book) return;
    const key = `${READER_PREFS_KEY}:${book.source}:${book.id}`;
    if (preferenceBook === key) return;
    preferenceBook = key;
    untrack(() => applyReaderPrefs(key));
  });

  const sourceOptions = $derived<Array<{ id: NovelSource; label: string; hint: string }>>([
    { id: "all", label: i18n.t("novel.source_all"), hint: i18n.t("novel.source_all_hint") },
    { id: "biquge", label: i18n.t("novel.source_biquge"), hint: i18n.t("novel.source_biquge_hint") },
    { id: "x80", label: i18n.t("novel.source_x80"), hint: i18n.t("novel.source_x80_hint") },
    { id: "internetarchive", label: i18n.t("novel.source_internetarchive"), hint: i18n.t("novel.source_internetarchive_hint") },
    { id: "openlibrary", label: i18n.t("novel.source_openlibrary"), hint: i18n.t("novel.source_openlibrary_hint") },
    { id: "standardebooks", label: i18n.t("novel.source_standardebooks"), hint: i18n.t("novel.source_standardebooks_hint") },
    { id: "gutenberg", label: i18n.t("novel.source_gutenberg"), hint: i18n.t("novel.source_gutenberg_hint") },
    { id: "wikisource", label: i18n.t("novel.source_wikisource"), hint: i18n.t("novel.source_wikisource_hint") },
  ]);

  const chapterIndex = $derived(
    novelStore.detail && novelStore.content
      ? novelStore.detail.chapters.findIndex((chapter) => chapter.id === novelStore.content?.chapter.id)
      : -1,
  );

  const inShelf = $derived(
    novelStore.detail ? isInNovelShelf(shelfBooks, novelStore.detail.book) : false,
  );

  const detailHistoryEntry = $derived.by(() => {
    const book = novelStore.detail?.book;
    if (!book) return null;
    return novelStore.history.find((h) => h.book.source === book.source && h.book.id === book.id) ?? null;
  });

  const detailResumeChapter = $derived.by(() => {
    if (!novelStore.detail || !detailHistoryEntry) return undefined;
    return novelStore.detail.chapters.find((c) => c.id === detailHistoryEntry.chapterId);
  });

  const visibleDetailChapters = $derived.by(() => {
    const list = novelStore.detail?.chapters ?? [];
    const indexed = list.map((chapter, originalIndex) => ({ chapter, originalIndex }));
    const q = chapterQuery.trim().toLowerCase();
    const filtered = q
      ? indexed.filter(({ chapter, originalIndex }) =>
          chapter.title.toLowerCase().includes(q) || String(originalIndex + 1).includes(q))
      : indexed;
    return chapterReversed ? [...filtered].reverse() : filtered;
  });

  const visibleDrawerChapters = $derived.by(() => {
    const list = novelStore.detail?.chapters ?? [];
    const indexed = list.map((chapter, originalIndex) => ({ chapter, originalIndex }));
    const q = drawerChapterQuery.trim().toLowerCase();
    const filtered = q
      ? indexed.filter(({ chapter, originalIndex }) =>
          chapter.title.toLowerCase().includes(q) || String(originalIndex + 1).includes(q))
      : indexed;
    return drawerChapterReversed ? [...filtered].reverse() : filtered;
  });

  const readerParagraphs = $derived(splitNovelParagraphs(novelStore.content?.content ?? ""));
  const readingStats = $derived(estimateNovelReading(novelStore.content?.content ?? ""));
  const readerMeasureWidth = $derived(
    readerMeasure === "narrow" ? "660px" : readerMeasure === "wide" ? "1020px" : "820px",
  );
  const readerFontStack = $derived(
    readerFont === "sans"
      ? 'var(--font-ui, "Noto Sans SC", system-ui, sans-serif)'
      : 'var(--v2-font-serif-reading, "Shippori Mincho", "Noto Serif SC", "Source Han Serif SC", "Songti SC", serif)',
  );

  $effect(() => {
    const element = readerElement;
    const book = novelStore.detail?.book;
    const content = novelStore.content;
    if (!element || !book || !content || !novelStore.historyReady) return;
    // A persisted Windows reader preference can switch from the default
    // continuous layout to columns after the reader first mounts. Treat that
    // as a distinct layout restoration: a vertical first-frame restore must
    // not consume the saved position needed by the final paged layout.
    const mode = readingMode;
    const key = `${book.source}:${book.id}:${content.chapter.id}:${mode}`;
    if (restoredReaderKey === key) return;
    restoredReaderKey = key;
    restoring = true;
    const request = ++readerRestoreRequest;
    const saved = novelStore.progressFor(book, content.chapter.id);
    liveProgressPct = saved;
    requestAnimationFrame(() => {
      if (request !== readerRestoreRequest || novelStore.content !== content || readerElement !== element) return;
      // Column layout can receive its final scroll width one frame after the
      // reader is mounted. Wait for it before calculating the progress ratio.
      requestAnimationFrame(() => {
        if (request !== readerRestoreRequest || novelStore.content !== content || readerElement !== element) {
          return;
        }
        // `scroll-behavior: smooth` also animates direct scrollLeft/scrollTop
        // assignments. Restore synchronously so opening a chapter drawer cannot
        // save a transient position while that animation is still in flight.
        const priorScrollBehavior = element.style.scrollBehavior;
        element.style.scrollBehavior = "auto";
        try {
          if (mode === "paged") {
            const available = Math.max(0, element.scrollWidth - element.clientWidth);
            element.scrollLeft = available * saved;
          } else {
            const available = Math.max(0, element.scrollHeight - element.clientHeight);
            element.scrollTop = available * saved;
          }
        } finally {
          element.style.scrollBehavior = priorScrollBehavior;
        }
        requestAnimationFrame(() => { if (request === readerRestoreRequest) restoring = false; });
      });
    });
  });

  onMount(() => {
    try {
      const saved = JSON.parse(localStorage.getItem(READER_PREFS_KEY) ?? "{}") as {
        fontSize?: number;
        lineHeight?: number;
        theme?: NovelTheme;
        font?: NovelFontFamily;
        measure?: NovelMeasure;
        indent?: boolean;
        readingMode?: NovelReadingMode;
      };
      if (typeof saved.fontSize === "number") fontSize = Math.max(15, Math.min(30, saved.fontSize));
      if (typeof saved.lineHeight === "number") lineHeight = Math.max(1.45, Math.min(2.5, saved.lineHeight));
      if (saved.theme === "dark" || saved.theme === "ink" || saved.theme === "paper" || saved.theme === "sepia") readerTheme = saved.theme;
      if (saved.font === "sans" || saved.font === "serif") readerFont = saved.font;
      if (saved.measure === "narrow" || saved.measure === "normal" || saved.measure === "wide") readerMeasure = saved.measure;
      if (typeof saved.indent === "boolean") readerIndent = saved.indent;
      if (saved.readingMode === "paged" || saved.readingMode === "scroll") {
        readingMode = saved.readingMode;
      } else {
        readingMode = platformStore.isAndroid || displayProfile.enabled ? "paged" : "scroll";
      }
    } catch {
      // Invalid local preferences should never prevent opening the reader.
      readingMode = platformStore.isAndroid || displayProfile.enabled ? "paged" : "scroll";
    }
    if (displayProfile.enabled && preferenceBook) applyReaderPrefs(preferenceBook);
    const handleKeydown = (event: KeyboardEvent) => {
      if (displayProfile.enabled && novelStore.view === "reader" && routerStore.topOverlay?.id !== "windows-novel-reader") return;
      if (displayProfile.enabled && novelStore.view === "reader" && event.key === "Escape") {
        event.preventDefault(); event.stopImmediatePropagation(); closeTopOverlay(); return;
      }
      if (novelStore.view === "reader" && (event.key === "ArrowLeft" || event.key === "ArrowRight")) {
        if (readingMode === "paged") {
          event.preventDefault();
          moveReaderPage(event.key === "ArrowLeft" ? -1 : 1);
        }
        return;
      }
      if (novelStore.view === "reader" && (event.key === "ArrowUp" || event.key === "ArrowDown") && readingMode === "scroll") {
        event.preventDefault();
        moveReaderScroll(event.key === "ArrowUp" ? -1 : 1);
        return;
      }
      if (novelStore.view === "reader") {
        const target = event.target as HTMLElement | null;
        const inField = target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.tagName === "SELECT" || target.isContentEditable);
        if (!inField && (event.key === "g" || event.key === "G")) {
          event.preventDefault();
          desktopChaptersOpen = !desktopChaptersOpen;
          return;
        }
        if (!inField && (event.key === "h" || event.key === "H")) {
          event.preventDefault();
          immersiveChrome = !immersiveChrome;
          return;
        }
        if (!inField && event.key === "[") {
          event.preventDefault();
          void moveChapter(-1);
          return;
        }
        if (!inField && event.key === "]") {
          event.preventDefault();
          void moveChapter(1);
          return;
        }
      }
      if (event.key !== "Escape") return;
      if (novelStore.view === "reader") {
        if (desktopChaptersOpen) {
          event.stopImmediatePropagation();
          desktopChaptersOpen = false;
          return;
        }
        event.stopImmediatePropagation();
        saveReaderProgress();
        novelStore.showDetail();
      } else if (novelStore.view === "detail") {
        event.stopImmediatePropagation();
        novelStore.showHome();
      }
    };
    window.addEventListener("keydown", handleKeydown, { capture: true });
    const handleResize = () => {
      // Reflowing paged columns changes the scrollable width; the next effect
      // restores the same content ratio instead of the same pixel offset.
      if (novelStore.view === "reader") restoredReaderKey = "";
    };
    window.addEventListener("resize", handleResize, { passive: true });
    const background = () => { if (document.hidden) saveReaderProgress(); };
    document.addEventListener("visibilitychange", background);
    window.addEventListener("pagehide", saveReaderProgress);
    return () => {
      document.removeEventListener("visibilitychange", background);
      window.removeEventListener("pagehide", saveReaderProgress);
      window.removeEventListener("keydown", handleKeydown, { capture: true });
      window.removeEventListener("resize", handleResize);
    };
  });

  onDestroy(() => {
    if (progressFrame) cancelAnimationFrame(progressFrame);
    saveReaderProgress();
  });

  function persistReaderPrefs() {
    if (typeof localStorage === "undefined") return;
    localStorage.setItem(
      displayProfile.enabled && preferenceBook ? preferenceBook : READER_PREFS_KEY,
      JSON.stringify({ fontSize, lineHeight, theme: readerTheme, font: readerFont, measure: readerMeasure, indent: readerIndent, readingMode }),
    );
    if (displayProfile.enabled) restoredReaderKey = "";
  }

  function handleToggleShelf() {
    const book = novelStore.detail?.book;
    if (!book) return;
    const result = toggleNovelShelf(book);
    shelfBooks = result.items;
    uiStore.notify(result.added ? `已将《${book.title}》加入书架` : `已从书架移除《${book.title}》`, "success");
  }

  function removeShelfBook(book: NovelBook) {
    const result = toggleNovelShelf(book);
    shelfBooks = result.items;
  }

  function runHotSearch(keyword: string) {
    searchInput = keyword;
    novelStore.setSource(selectedSource);
    void novelStore.search(keyword);
  }

  async function submitSearch(event?: SubmitEvent) {
    event?.preventDefault();
    const normalized = searchInput.trim();
    if (!normalized) return;
    novelStore.setSource(selectedSource);
    await novelStore.search(normalized);
  }

  function selectSource(source: NovelSource) {
    selectedSource = source;
    novelStore.setSource(source);
    const normalized = searchInput.trim();
    if (normalized) void novelStore.search(normalized);
  }

  function sourceLabel(source: NovelBook["source"]) {
    const labels: Record<NovelBook["source"], string> = {
      biquge: "novel.source_biquge_label",
      x80: "novel.source_x80_label",
      internetarchive: "novel.source_internetarchive_label",
      openlibrary: "novel.source_openlibrary_label",
      standardebooks: "novel.source_standardebooks_label",
      gutenberg: "novel.source_gutenberg_label",
      wikisource: "novel.source_wikisource_label",
    };
    return i18n.t(labels[source]);
  }

  function sourceBadge(source: NovelBook["source"]) {
    return { biquge: "BIQUGE", x80: "80XS", internetarchive: "ARCHIVE.ORG", openlibrary: "OPEN LIBRARY", standardebooks: "STANDARD EBOOKS", gutenberg: "GUTENBERG", wikisource: "WIKISOURCE" }[source];
  }

  function rightsKey(source: NovelBook["source"]) {
    return { biquge: "novel.rights_biquge", x80: "novel.rights_x80", internetarchive: "novel.rights_internetarchive", openlibrary: "novel.rights_openlibrary", standardebooks: "novel.rights_standardebooks", gutenberg: "novel.rights_gutenberg", wikisource: "novel.rights_wikisource" }[source];
  }

  function formatDate(timestamp: number) {
    return new Intl.DateTimeFormat(i18n.locale, { month: "2-digit", day: "2-digit" }).format(new Date(timestamp));
  }

  function sanitizeFilename(title: string, format?: string) {
    const extension = (format ?? "file").toLowerCase().replace(/[^a-z0-9]/g, "") || "file";
    let base = title
      .replace(/[\\/:*?"<>|\u0000-\u001f]/g, " ")
      .replace(/\s+/g, " ")
      .replace(/[. ]+$/g, "")
      .trim();
    if (!base || /^\.+$/.test(base)) base = "public-book";
    if (/^(con|prn|aux|nul|com[1-9]|lpt[1-9])$/i.test(base)) base = `_${base}`;
    const maxBaseLength = Math.max(1, 160 - extension.length - 1);
    base = Array.from(base).slice(0, maxBaseLength).join("").replace(/[. ]+$/g, "") || "public-book";
    return `${base}.${extension}`;
  }

  async function downloadBook(book: NovelBook) {
    if (!book.downloadUrl) return;
    try {
      await downloadStart(book.downloadUrl, sanitizeFilename(book.title, book.downloadFormat));
      uiStore.notify(i18n.t("novel.download_started", { format: book.downloadFormat ?? "FILE" }), "success");
    } catch (error) {
      uiStore.notify(i18n.t("novel.download_failed", { error: String(error) }), "error");
    }
  }

  async function openSource(book: NovelBook) {
    try {
      await openUrl(book.sourceUrl);
    } catch (error) {
      uiStore.notify(i18n.t("novel.open_source_failed", { error: String(error) }), "error");
    }
  }

  function saveReaderProgress() {
    const element = readerElement;
    if (restoring || !element || novelStore.view !== "reader") return;
    const available = readingMode === "paged"
      ? element.scrollWidth - element.clientWidth
      : element.scrollHeight - element.clientHeight;
    const position = readingMode === "paged" ? element.scrollLeft : element.scrollTop;
    const pct = available <= 0 ? 1 : Math.min(1, Math.max(0, position / available));
    liveProgressPct = pct;
    novelStore.setProgress(pct);
  }

  function handleReaderScroll() {
    if (progressFrame) cancelAnimationFrame(progressFrame);
    progressFrame = requestAnimationFrame(() => {
      progressFrame = 0;
      saveReaderProgress();
    });
  }

  async function readChapter(chapter: NovelChapter) {
    saveReaderProgress();
    restoredReaderKey = "";
    lastChapterAttempt = chapter;
    await novelStore.readChapter(chapter);
  }

  function toggleOfflineChapter(id: string) {
    const next = new Set(selectedOfflineChapterIds);
    if (next.has(id)) next.delete(id); else next.add(id);
    selectedOfflineChapterIds = next;
  }

  function selectOfflineFollowing() {
    const chapters = novelStore.detail?.chapters ?? [];
    const start = chapters.findIndex((chapter) => selectedOfflineChapterIds.has(chapter.id));
    if (start < 0) return;
    selectedOfflineChapterIds = new Set(chapters.slice(start, start + Math.max(1, Math.trunc(offlineFollowing)) + 1).map((chapter) => chapter.id));
  }

  async function downloadSelectedChapters() {
    const detail = novelStore.detail;
    if (!detail || selectedOfflineChapterIds.size === 0 || !offlineSupportsSource(detail.book.source).supported) return;
    const first = detail.chapters.find((chapter) => selectedOfflineChapterIds.has(chapter.id));
    if (!first) return;
    offlineBusy = true;
    try {
      const result = await scheduleOfflineChapters({
        contentType: "novel", sourceId: detail.book.source, contentId: detail.book.id, title: detail.book.title,
        chapters: detail.chapters, currentId: first.id, following: Math.max(0, offlineFollowing),
        selected: detail.chapters.filter((chapter) => selectedOfflineChapterIds.has(chapter.id)),
        resolve: (chapter) => novelStore.resolveChapterForOffline(chapter),
      });
      if (result.failures.length) uiStore.notify(`已加入 ${result.chapters.length - result.failures.length} 章，${result.failures.length} 章失败：${result.failures[0].error}`, "error");
      else uiStore.notify(`已完成 ${result.chapters.length} 章离线下载`, "success");
      selectedOfflineChapterIds = new Set();
    } catch (error) { uiStore.notify(`离线下载失败：${String(error)}`, "error"); }
    finally { offlineBusy = false; }
  }

  async function moveChapter(offset: number) {
    const chapters = novelStore.detail?.chapters ?? [];
    const next = chapters[chapterIndex + offset];
    if (next) await readChapter(next);
  }

  function setReadingMode(mode: NovelReadingMode) {
    if (mode === readingMode) return;
    saveReaderProgress();
    readingMode = mode;
    restoredReaderKey = "";
    persistReaderPrefs();
  }

  function moveReaderPage(direction: -1 | 1) {
    const element = readerElement;
    if (!element || readingMode !== "paged") return;
    element.scrollBy({ left: direction * Math.max(element.clientWidth * 0.92, 240), behavior: "smooth" });
  }

  function moveReaderScroll(direction: -1 | 1) {
    const element = readerElement;
    if (!element || readingMode !== "scroll") return;
    element.scrollBy({ top: direction * Math.max(element.clientHeight * 0.7, 220), behavior: "smooth" });
  }

  function closeNovelSurface() {
    readerChaptersOpen = false;
    desktopChaptersOpen = false;
    readerSettingsOpen = false;
    immersiveChrome = false;
    if (novelStore.view === "reader") {
      saveReaderProgress();
      novelStore.showDetail();
    } else if (novelStore.view === "detail") {
      novelStore.showHome();
    } else navigateTo("home");
  }

  const novelMediaHandlers = $derived.by(() => {
    if (novelStore.view !== "reader") return {};
    return {
      left: () => readingMode === "paged" ? moveReaderPage(-1) : moveReaderScroll(-1),
      right: () => readingMode === "paged" ? moveReaderPage(1) : moveReaderScroll(1),
      up: () => moveReaderScroll(-1),
      down: () => moveReaderScroll(1),
      pageLeft: () => readingMode === "paged" ? moveReaderPage(-1) : void moveChapter(-1),
      pageRight: () => readingMode === "paged" ? moveReaderPage(1) : void moveChapter(1),
      launch: () => moveReaderPage(1),
      activate: () => setReadingMode(readingMode === "paged" ? "scroll" : "paged"),
      favorite: () => novelStore.showDetail(),
      start: () => novelStore.showDetail(),
    };
  });
</script>

{#snippet novelPageContent()}
<StorageNotice />
<PageShell as="div" width="full" scrollable={false} class="novel-v2-shell" ariaLabel={i18n.t("novel.title")}>
  <div class="novel-page" data-testid="novel-page">
    <div class="v2-grain nv-grain" aria-hidden="true"></div>

    {#if novelStore.view === "reader" && novelStore.detail && novelStore.content}
      <div class="reader-shell theme-{readerTheme}" class:is-immersive={immersiveChrome} use:mediaSurface={{ enabled: displayProfile.enabled, id: "windows-novel-reader", onBack: closeNovelSurface, handlers: {
        left: () => readingMode === "paged" ? moveReaderPage(-1) : moveReaderScroll(-1),
        right: () => readingMode === "paged" ? moveReaderPage(1) : moveReaderScroll(1),
        up: () => moveReaderScroll(-1), down: () => moveReaderScroll(1),
        pageLeft: () => readingMode === "paged" ? moveReaderPage(-1) : moveReaderScroll(-1),
        pageRight: () => readingMode === "paged" ? moveReaderPage(1) : moveReaderScroll(1),
        launch: () => readingMode === "paged" ? moveReaderPage(1) : moveReaderScroll(1),
        favorite: () => { saveReaderProgress(); readerChaptersOpen = !readerChaptersOpen; readerSettingsOpen = false; },
        activate: () => { saveReaderProgress(); readerSettingsOpen = !readerSettingsOpen; readerChaptersOpen = false; },
      } }}>
        <div class="reader-progress-hairline" aria-hidden="true">
          <i style={`width:${Math.round(liveProgressPct * 100)}%`}></i>
        </div>
        {#if immersiveChrome}
          <button type="button" class="immersive-restore-pill" onclick={() => (immersiveChrome = false)}>显示工具栏</button>
        {/if}
        <header class="reader-toolbar">
          <button type="button" class="icon-button" data-gamepad-activate="返回目录" aria-label={i18n.t("novel.back_to_catalog")} onclick={closeNovelSurface}>
            <Icon name="arrowLeft" size={19} />
          </button>
          <div class="reader-identity">
            <small>{sourceLabel(novelStore.detail.book.source)} · {readingStats.chars} 字 · 约 {readingStats.minutes} 分钟 · {Math.round(liveProgressPct * 100)}%</small>
            <strong>{novelStore.detail.book.title}</strong>
            <span>{novelStore.content.chapter.title}</span>
          </div>
          {#if displayProfile.enabled}
            <div class="windows-reader-actions">
              <button type="button" onclick={() => { saveReaderProgress(); readerChaptersOpen = !readerChaptersOpen; readerSettingsOpen = false; }}>章节</button>
              <button type="button" onclick={() => { saveReaderProgress(); readerSettingsOpen = !readerSettingsOpen; readerChaptersOpen = false; }}>阅读设置</button>
            </div>
          {/if}
          {#if !displayProfile.enabled || readerSettingsOpen}
          <div class="reader-controls" class:windows-reader-settings={displayProfile.enabled} aria-label={i18n.t("novel.controls_aria")} use:mediaSurface={{ enabled: displayProfile.enabled, id: "windows-novel-settings", menu: true, onBack: () => { readerSettingsOpen = false; } }}>
            {#if displayProfile.enabled}<button type="button" onclick={() => { readerSettingsOpen = false; }}>关闭设置</button>{/if}
            {#if !displayProfile.enabled}
              <button type="button" class:is-active={desktopChaptersOpen} aria-expanded={desktopChaptersOpen} onclick={() => { saveReaderProgress(); desktopChaptersOpen = !desktopChaptersOpen; }}>
                <Icon name="list" size={14} /> 目录
              </button>
              <button type="button" title="沉浸模式 (H)" onclick={() => (immersiveChrome = !immersiveChrome)}>沉浸</button>
            {/if}
            <label class="reader-mode-control">
              <span class="sr-only">阅读模式</span>
              <select aria-label="阅读模式" value={readingMode} onchange={(event) => setReadingMode((event.currentTarget as HTMLSelectElement).value as NovelReadingMode)}>
                <option value="paged">分页</option>
                <option value="scroll">连续</option>
              </select>
            </label>
            <button type="button" aria-label={i18n.t("novel.font_decrease")} data-gamepad-activate="减小字号" disabled={fontSize <= 15} onclick={() => { fontSize -= 1; persistReaderPrefs(); }}>A−</button>
            <output aria-label={i18n.t("novel.font_size_aria")}>{fontSize}</output>
            <button type="button" aria-label={i18n.t("novel.font_increase")} data-gamepad-activate="增大字号" disabled={fontSize >= 30} onclick={() => { fontSize += 1; persistReaderPrefs(); }}>A+</button>
            <select aria-label="阅读字体" bind:value={readerFont} onchange={persistReaderPrefs}>
              <option value="serif">宋体</option>
              <option value="sans">黑体</option>
            </select>
            <select aria-label="版心宽度" bind:value={readerMeasure} onchange={persistReaderPrefs}>
              <option value="narrow">窄版心</option>
              <option value="normal">适中</option>
              <option value="wide">宽版心</option>
            </select>
            <button type="button" class:is-active={readerIndent} aria-pressed={readerIndent} title="首行缩进 2em" onclick={() => { readerIndent = !readerIndent; persistReaderPrefs(); }}>缩进</button>
            <label>
              <span class="sr-only">{i18n.t("novel.line_height")}</span>
              <select aria-label={i18n.t("novel.line_height_aria")} bind:value={lineHeight} onchange={persistReaderPrefs}>
                <option value={1.55}>{i18n.t("novel.line_compact")}</option>
                <option value={1.9}>{i18n.t("novel.line_comfortable")}</option>
                <option value={2.2}>{i18n.t("novel.line_relaxed")}</option>
              </select>
            </label>
            <label>
              <span class="sr-only">{i18n.t("novel.theme_aria")}</span>
              <select aria-label={i18n.t("novel.theme_aria")} bind:value={readerTheme} onchange={persistReaderPrefs}>
                <option value="dark">{i18n.t("novel.theme_dark")}</option>
                <option value="ink">墨黑</option>
                <option value="paper">{i18n.t("novel.theme_paper")}</option>
                <option value="sepia">{i18n.t("novel.theme_sepia")}</option>
              </select>
            </label>
          </div>
          {/if}
        </header>

        {#if !displayProfile.enabled && desktopChaptersOpen}
          <aside class="desktop-chapter-drawer" aria-label="章节目录抽屉">
            <div class="drawer-head">
              <div>
                <small>CHAPTERS</small>
                <strong>目录 ({novelStore.detail.chapters.length})</strong>
              </div>
              <div class="drawer-actions">
                <button type="button" onclick={() => (drawerChapterReversed = !drawerChapterReversed)}>{drawerChapterReversed ? "倒序" : "正序"}</button>
                <button type="button" aria-label="关闭目录" onclick={() => (desktopChaptersOpen = false)}><Icon name="x" size={14} /></button>
              </div>
            </div>
            {#if novelStore.detail.chapters.length > 8}
              <label class="drawer-search">
                <Icon name="search" size={13} />
                <input type="search" bind:value={drawerChapterQuery} placeholder="筛选章节…" aria-label="筛选阅读器章节" />
              </label>
            {/if}
            <div class="drawer-list">
              {#each visibleDrawerChapters as { chapter, originalIndex } (chapter.id)}
                {@const pct = Math.round(novelStore.progressFor(novelStore.detail.book, chapter.id) * 100)}
                <button
                  type="button"
                  class:is-current={chapter.id === novelStore.content.chapter.id}
                  aria-current={chapter.id === novelStore.content.chapter.id ? "true" : undefined}
                  onclick={() => { desktopChaptersOpen = false; void readChapter(chapter); }}
                >
                  <span class="d-num">{String(originalIndex + 1).padStart(3, "0")}</span>
                  <span class="d-title">{chapter.title}</span>
                  {#if pct > 0}<small>{pct}%</small>{/if}
                </button>
              {/each}
            </div>
          </aside>
        {/if}

        {#if displayProfile.enabled && readerChaptersOpen}
          <aside class="windows-reader-chapters" aria-label="小说章节" use:mediaSurface={{ enabled: true, id: "windows-novel-chapters", menu: true, initialFocus: "[aria-current=true]", onBack: () => { readerChaptersOpen = false; } }}>
            <button type="button" onclick={() => { readerChaptersOpen = false; }}>返回阅读</button>
            <VirtualList items={novelStore.detail.chapters} itemKey={chapter => chapter.id} estimateSize={64} focusId={novelStore.content.chapter.id} overlayId="windows-novel-chapters" label="小说章节">
              {#snippet children(chapter)}
                <button type="button" aria-current={chapter.id === novelStore.content?.chapter.id ? "true" : undefined} onclick={() => { readerChaptersOpen = false; void readChapter(chapter); }}>{chapter.title}<small>{chapterState(chapter.id)}</small></button>
              {/snippet}
            </VirtualList>
          </aside>
        {/if}

        <div
          class="reader-scroll"
          class:paged={readingMode === "paged"}
          bind:this={readerElement}
          onscroll={handleReaderScroll}
          data-route-scroll
          role="region"
          aria-label="小说正文"
          tabindex="-1"
          style={`--reader-font-size:${fontSize}px;--reader-line-height:${lineHeight};--reader-measure:${readerMeasureWidth};--reader-font-family:${readerFontStack};--reader-indent:${readerIndent ? "2em" : "0"}`}
        >
          <article class="reader-article">
            <p class="reader-kicker">{sourceLabel(novelStore.content.source)} · {chapterIndex + 1} / {novelStore.detail.chapters.length} · {readingStats.chars} 字</p>
            <h1>{novelStore.content.chapter.title}</h1>
            <div class="reader-rule"></div>
            <div class="reader-prose">
              {#if readerParagraphs.length > 0}
                {#each readerParagraphs as para, pIdx (pIdx)}
                  <p>{para}</p>
                {/each}
              {:else}
                {novelStore.content.content}
              {/if}
            </div>
            <footer class="chapter-navigation" data-gamepad-group>
              <button type="button" data-gamepad-activate="上一章" disabled={chapterIndex <= 0 || novelStore.loading} onclick={() => moveChapter(-1)}>
                <Icon name="chevronLeft" size={17} /><span>{i18n.t("novel.prev_chapter")}</span>
              </button>
              <button type="button" data-gamepad-activate="返回目录" onclick={() => { saveReaderProgress(); novelStore.showDetail(); }}><span>{i18n.t("novel.back_to_catalog")}</span></button>
              <button type="button" data-gamepad-activate="下一章" disabled={chapterIndex < 0 || chapterIndex >= novelStore.detail.chapters.length - 1 || novelStore.loading} onclick={() => moveChapter(1)}>
                <span>{i18n.t("novel.next_chapter")}</span><Icon name="chevronRight" size={17} />
              </button>
            </footer>
          </article>
        </div>
      </div>

    {:else if novelStore.view === "detail" && novelStore.detail}
      <div class="novel-scroll detail-scroll" data-route-scroll>
        <header class="module-bar">
          <button type="button" class="back-button" data-gamepad-activate="返回书库" onclick={() => novelStore.showHome()}><Icon name="arrowLeft" size={17} />{i18n.t("novel.back_to_library")}</button>
        </header>

        <section class="book-hero">
          {#if novelStore.detail.book.coverUrl}
            <div class="book-hero-backdrop" aria-hidden="true">
              <img src={novelStore.detail.book.coverUrl} alt="" />
            </div>
          {/if}
          <div class="hero-cover">
            {#if novelStore.detail.book.coverUrl}
              <img src={novelStore.detail.book.coverUrl} alt={i18n.t("novel.cover_alt", { title: novelStore.detail.book.title })} />
            {:else}
              <span><Icon name="collection" size={40} /></span>
            {/if}
          </div>
          <div class="hero-copy">
            <p class="eyebrow">{sourceLabel(novelStore.detail.book.source)}</p>
            <h1>{novelStore.detail.book.title}</h1>
            <p class="author">{novelStore.detail.book.author ?? i18n.t("novel.author_unknown")}</p>
            {#if novelStore.detail.book.summary}<p class="summary">{novelStore.detail.book.summary}</p>{/if}
            <div class="book-tags">
              {#if novelStore.detail.book.publicDomain}<span class="verified">{i18n.t("novel.public_domain")}</span>{/if}
              {#if novelStore.detail.book.language}<span>{novelStore.detail.book.language}</span>{/if}
              {#each novelStore.detail.book.subjects.slice(0, 6) as subject}<span>{subject}</span>{/each}
            </div>
            <div class="hero-actions" data-gamepad-group>
              {#if novelStore.detail.chapters[0]}
                <button
                  class="primary-action"
                  type="button"
                  data-gamepad-activate="开始阅读"
                  disabled={novelStore.loading}
                  onclick={() => readChapter(detailResumeChapter ?? novelStore.detail!.chapters[0])}
                >
                  <Icon name="book" size={17} />
                  {detailResumeChapter ? `继续阅读 · ${detailResumeChapter.title}` : i18n.t("novel.start_reading")}
                </button>
              {/if}
              <button type="button" class:in-shelf={inShelf} aria-pressed={inShelf} onclick={handleToggleShelf}>
                <Icon name={inShelf ? "heartFill" : "heart"} size={16} />
                {inShelf ? "已在书架" : "加入书架"}
              </button>
              {#if novelStore.detail.book.downloadUrl}
                <button type="button" data-gamepad-secondary-action data-gamepad-activate={i18n.t("novel.download_file", { format: novelStore.detail.book.downloadFormat ?? "FILE" })} onclick={() => downloadBook(novelStore.detail!.book)}><Icon name="download" size={17} />{i18n.t("novel.download_file", { format: novelStore.detail.book.downloadFormat ?? "FILE" })}</button>
              {/if}
              <button type="button" data-gamepad-activate="打开原文" onclick={() => openSource(novelStore.detail!.book)}><Icon name="externalLink" size={17} />{i18n.t("novel.view_source")}</button>
            </div>
            {#if novelStore.error}
              <div class="chapter-error" role="alert">
                <Icon name="info" size={17} />
                <span>{novelStore.error}</span>
                {#if lastChapterAttempt}
                  <button type="button" disabled={novelStore.loading} onclick={() => readChapter(lastChapterAttempt!)}>重试本章</button>
                {/if}
              </div>
            {/if}
            <p class="rights-note">{i18n.t(rightsKey(novelStore.detail.book.source))}</p>
          </div>
        </section>

        <section class="catalog-section">
          <div class="section-heading">
            <div><h2>{i18n.t("novel.catalog_title")}</h2></div>
            <div class="catalog-tools">
              {#if novelStore.detail.chapters.length > 10}
                <label class="chapter-filter-box">
                  <Icon name="search" size={13} />
                  <input type="search" bind:value={chapterQuery} placeholder="筛选章节…" aria-label="筛选详情章节" />
                </label>
              {/if}
              {#if novelStore.detail.chapters.length > 1}
                <button type="button" class="chapter-order-btn" onclick={() => (chapterReversed = !chapterReversed)}>
                  {chapterReversed ? "倒序" : "正序"}
                </button>
              {/if}
              <p>{i18n.t("novel.chapter_count", { count: novelStore.detail.chapters.length })}</p>
            </div>
          </div>
          {#if offlineSupportsSource(novelStore.detail.book.source).supported}
            <div class="offline-toolbar" role="group" aria-label="选择章节离线下载">
              <label><input type="number" min="0" max="99" bind:value={offlineFollowing} aria-label="后续章节数" /> 后续章</label>
              <button type="button" disabled={offlineBusy || selectedOfflineChapterIds.size === 0} onclick={selectOfflineFollowing}>当前 + 后续 {offlineFollowing} 章</button>
              <button type="button" class="primary-action" disabled={offlineBusy || selectedOfflineChapterIds.size === 0} onclick={downloadSelectedChapters}>{offlineBusy ? "准备中…" : `阅读下载 (${selectedOfflineChapterIds.size})`}</button>
            </div>
          {:else}<p class="offline-unsupported">{offlineSupportsSource(novelStore.detail.book.source).reason}</p>{/if}
          <div class="chapter-list">
            {#if novelStore.detail.chapters.length === 0}
              <div class="download-only"><Icon name="download" size={22} /><p>{i18n.t("novel.download_only")}</p></div>
            {/if}
            {#each visibleDetailChapters as { chapter, originalIndex } (chapter.id)}
              <div class="chapter-entry">
                {#if offlineSupportsSource(novelStore.detail.book.source).supported}<input class="chapter-check" type="checkbox" checked={selectedOfflineChapterIds.has(chapter.id)} onchange={() => toggleOfflineChapter(chapter.id)} aria-label={`下载 ${chapter.title}`} />{/if}
                <button type="button" data-gamepad-label={`阅读 ${chapter.title}`} data-gamepad-activate="开始阅读" disabled={novelStore.loading} onclick={() => readChapter(chapter)}>
                  <span class="chapter-number">{String(originalIndex + 1).padStart(3, "0")}</span>
                  <span class="chapter-title">{chapter.title}</span>
                  {#if novelStore.progressFor(novelStore.detail.book, chapter.id) > 0}
                    <span class="chapter-progress">{Math.round(novelStore.progressFor(novelStore.detail.book, chapter.id) * 100)}%</span>
                  {/if}
                  <Icon name="chevronRight" size={16} />
                </button>
              </div>
            {/each}
          </div>
        </section>
      </div>

    {:else}
      <div class="novel-scroll home-scroll" data-route-scroll>
        <PageHeader
          id="novel-page-title"
          class="nv-header"
          eyebrow="小説 / NOVEL"
          title={i18n.t("novel.title")}
          description={i18n.t("novel.subtitle")}
        />

        <FilterBar label={i18n.t("novel.search_aria")} class="nv-searchbar">
          <form class="novel-search" onsubmit={submitSearch}>
            <Icon name="search" size={18} />
            <input type="search" bind:this={searchInputEl} bind:value={searchInput} placeholder={i18n.t("novel.search_placeholder")} aria-label={i18n.t("novel.search_aria")} data-search-scope="novel" data-gamepad-nav-down="#novel-source-tab-all" />
            {#if novelStore.loading}
              <button type="button" class="search-cancel" onclick={() => novelStore.cancel()}>{i18n.t("button.cancel")}</button>
              <span class="search-progress" role="status">{#if novelStore.sourcesTotal > 0}{i18n.t("novel.search_progress", { done: novelStore.sourcesDone, total: novelStore.sourcesTotal })}{/if}</span>
            {:else}
              <button type="submit" disabled={!searchInput.trim()}>{i18n.t("novel.search_submit")}</button>
            {/if}
          </form>
        </FilterBar>

        <div class="source-tabs" role="tablist" aria-label={i18n.t("novel.sources_aria")}>
          {#each sourceOptions as source (source.id)}
            <button type="button" role="tab" id={`novel-source-tab-${source.id}`} tabindex={selectedSource === source.id ? 0 : -1} data-gamepad-activate="切换来源" aria-selected={selectedSource === source.id} class:active={selectedSource === source.id} onclick={() => selectSource(source.id)}>
              <strong>{source.label}</strong><span>{source.hint}</span>
            </button>
          {/each}
        </div>

        {#if !novelStore.query && novelStore.books.length === 0}
          <div class="hot-keywords" aria-label="热门小说搜索">
            <span>热门</span>
            {#each HOT_NOVEL_KEYWORDS as kw (kw)}
              <button type="button" onclick={() => runHotSearch(kw)}>{kw}</button>
            {/each}
          </div>
        {/if}

        {#if novelStore.error}
          <div class="error-banner" role="alert"><Icon name="info" size={18} /><span>{novelStore.error}</span><button type="button" onclick={() => novelStore.search()}>{i18n.t("button.retry")}</button></div>
        {/if}

        {#if shelfBooks.length > 0 && novelStore.books.length === 0}
          <section class="shelf-section" aria-label="我的书架">
            <div class="section-heading"><div><h2>我的书架</h2></div><p>{shelfBooks.length} 本收藏</p></div>
            <div class="book-grid">
              {#each shelfBooks as entry (entry.key)}
                <div class="shelf-card-wrap">
                  <button type="button" class="book-card" onclick={() => novelStore.openBook(entry.book)}>
                    <span class="card-cover">
                      {#if entry.book.coverUrl}<img src={entry.book.coverUrl} alt="" loading="lazy" />{:else}<Icon name="collection" size={38} />{/if}
                      <small>{sourceBadge(entry.book.source)}</small>
                    </span>
                    <span class="card-copy">
                      <strong>{entry.book.title}</strong>
                      <small>{entry.book.author ?? sourceLabel(entry.book.source)}</small>
                    </span>
                  </button>
                  <button type="button" class="shelf-remove" aria-label={`移除书架《${entry.book.title}》`} onclick={() => removeShelfBook(entry.book)}>
                    <Icon name="x" size={12} />
                  </button>
                </div>
              {/each}
            </div>
          </section>
        {/if}

        {#if novelStore.history.length > 0 && novelStore.books.length === 0}
          <section class="history-section">
            <div class="section-heading"><div><h2>{i18n.t("novel.history_title")}</h2></div><p>{i18n.t("novel.history_note")}</p></div>
            <div class="history-row">
              {#each novelStore.history.slice(0, 8) as entry (entry.key)}
                <button type="button" data-gamepad-label={`继续阅读 ${entry.book.title}`} data-gamepad-activate="继续阅读" onclick={() => novelStore.resume(entry)}>
                  <div class="history-cover">
                    {#if entry.book.coverUrl}<img src={entry.book.coverUrl} alt="" />{:else}<Icon name="book" size={25} />{/if}
                  </div>
                  <span class="history-copy"><strong>{entry.book.title}</strong><small>{entry.chapterTitle} · {formatDate(entry.updatedAt)}</small></span>
                  <span class="history-percent">{Math.round(entry.progress * 100)}%</span>
                  <span class="progress-track"><i style={`width:${Math.max(2, entry.progress * 100)}%`}></i></span>
                </button>
              {/each}
            </div>
          </section>
        {/if}

        {#if novelStore.loading && novelStore.books.length === 0}
          <AsyncState state="loading" loadingRows={4} title={i18n.t("novel.loading_title")} description={i18n.t("novel.loading_desc")} />
        {:else if novelStore.books.length > 0}
          <section class="results-section">
            <div class="section-heading"><div><h2>“{novelStore.query}”</h2></div><p>{i18n.t("novel.results_count", { count: novelStore.books.length })}</p></div>
            <div class="book-grid">
              {#each novelStore.books as book (`${book.source}:${book.id}`)}
                <button type="button" class="book-card" data-gamepad-activate="打开图书详情" onclick={() => novelStore.openBook(book)} aria-label={i18n.t("novel.view_book_aria", { title: book.title })}>
                  <span class="card-cover">
                    {#if book.coverUrl}<img src={book.coverUrl} alt="" loading="lazy" />{:else}<Icon name="collection" size={38} />{/if}
                    <small>{sourceBadge(book.source)}</small>
                  </span>
                  <span class="card-copy">
                    <strong>{book.title}</strong>
                    <small>{book.author ?? sourceLabel(book.source)}</small>
                    {#if book.summary}<span>{book.summary}</span>{/if}
                    <i>{book.publicDomain ? i18n.t("novel.public_domain") : i18n.t("novel.free_text")}<Icon name="arrowRight" size={14} /></i>
                  </span>
                </button>
              {/each}
            </div>
          </section>
        {:else if novelStore.query}
          <AsyncState state="no-results" title={i18n.t("novel.no_results_title")} description={i18n.t("novel.no_results_desc")} />
        {:else}
          <section class="source-intro" aria-label="支持的小说源">
            <article class="source-card source-card--ready">
              <button type="button" class="source-card-btn" onclick={() => { selectSource("wikisource"); searchInputEl?.focus(); }}>
                <div class="source-card-head"><h2>{i18n.t("novel.intro_wikisource_title")}</h2><span class="source-badge source-badge--ok">推荐 · 实测可用</span></div>
                <p>{i18n.t("novel.intro_wikisource_desc")}</p>
                <small>{i18n.t("novel.intro_wikisource_meta")}</small>
              </button>
            </article>
            <article class="source-card source-card--ready">
              <button type="button" class="source-card-btn" onclick={() => { selectSource("gutenberg"); searchInputEl?.focus(); }}>
                <div class="source-card-head"><h2>Project Gutenberg</h2><span class="source-badge source-badge--ok">OPDS 直连</span></div>
                <p>{i18n.t("novel.intro_gutenberg_desc")}</p>
                <small>{i18n.t("novel.intro_gutenberg_meta")}</small>
              </button>
            </article>
            <article class="source-card source-card--ready">
              <button type="button" class="source-card-btn" onclick={() => { selectSource("internetarchive"); searchInputEl?.focus(); }}>
                <div class="source-card-head"><h2>Internet Archive</h2><span class="source-badge source-badge--ok">实测可用</span></div>
                <p>{i18n.t("novel.intro_internetarchive_desc")}</p>
                <small>{i18n.t("novel.intro_internetarchive_meta")}</small>
              </button>
            </article>
            <article class="source-card source-card--ready">
              <button type="button" class="source-card-btn" onclick={() => { selectSource("openlibrary"); searchInputEl?.focus(); }}>
                <div class="source-card-head"><h2>Open Library</h2><span class="source-badge source-badge--ok">实测可用</span></div>
                <p>{i18n.t("novel.intro_openlibrary_desc")}</p>
                <small>{i18n.t("novel.intro_openlibrary_meta")}</small>
              </button>
            </article>
            <article class="source-card source-card--ready">
              <button type="button" class="source-card-btn" onclick={() => { selectSource("standardebooks"); searchInputEl?.focus(); }}>
                <div class="source-card-head"><h2>Standard Ebooks</h2><span class="source-badge source-badge--ok">精校 EPUB</span></div>
                <p>{i18n.t("novel.intro_standardebooks_desc")}</p>
                <small>{i18n.t("novel.intro_standardebooks_meta")}</small>
              </button>
            </article>
            <article class="source-card">
              <button type="button" class="source-card-btn" onclick={() => { selectSource("x80"); searchInputEl?.focus(); }}>
                <div class="source-card-head"><h2>{i18n.t("novel.intro_x80_title")}</h2><span class="source-badge source-badge--warn">网文 · 易波动</span></div>
                <p>{i18n.t("novel.intro_x80_desc")}</p>
                <small>{i18n.t("novel.intro_x80_meta")}</small>
              </button>
            </article>
            <article class="source-card">
              <button type="button" class="source-card-btn" onclick={() => { selectSource("biquge"); searchInputEl?.focus(); }}>
                <div class="source-card-head"><h2>{i18n.t("novel.intro_biquge_title")}</h2><span class="source-badge source-badge--warn">网文 · 需视网络</span></div>
                <p>{i18n.t("novel.intro_biquge_desc")}</p>
                <small>{i18n.t("novel.intro_biquge_meta")}</small>
              </button>
            </article>
            <aside><Icon name="shield" size={18} /><p>{i18n.t("novel.intro_legal")}</p></aside>
          </section>
        {/if}
      </div>
    {/if}

    {#if novelStore.loading && novelStore.view !== "home"}
      <div class="detail-loading" role="status"><span class="spinner"></span><span>{i18n.t("novel.detail_loading")}</span></div>
    {/if}
  </div>
</PageShell>
{/snippet}

{#if platformStore.isAndroid}
  <HandheldMediaShell
    kind="novel"
    title={novelStore.view === "reader" ? "正在阅读" : novelStore.view === "detail" ? "小说详情" : "小说媒体中心"}
    subtitle="横屏阅读 · 手柄优先 · LB/RB 翻页 · X 章节 · Y 显示"
    chromeMode={novelStore.view === "reader" ? "auto" : "persistent"}
    artwork={{ role: "novel" }}
    onback={closeNovelSurface}
    handlers={novelMediaHandlers}
  >
    {#snippet children()}{@render novelPageContent()}{/snippet}
  </HandheldMediaShell>
{:else}
  {@render novelPageContent()}
{/if}

<style>
  .windows-reader-chapters small { display: block; margin-top: 4px; font-size: 12px; color: var(--reader-muted); }
  @media (max-width: 700px) { .reader-controls.windows-reader-settings, .windows-reader-chapters { inset: 0 !important; width: 100% !important; } }
  .windows-reader-actions { display: flex; gap: 8px; }
  .windows-reader-actions button { min-height: 44px; border: 1px solid var(--reader-line); background: var(--reader-panel); color: inherit; padding: 8px 12px; }
  .reader-controls.windows-reader-settings, .windows-reader-chapters { position: absolute; z-index: 20; inset: 64px 12px 12px auto; width: min(420px, 45vw); overflow-y: auto; display: flex; flex-direction: column; align-items: stretch; gap: 12px; padding: 18px; background: var(--reader-panel); border: 1px solid var(--reader-line); box-shadow: -16px 0 40px #0008; }
  .reader-controls.windows-reader-settings :is(button,select), .windows-reader-chapters button { min-height: 48px; font-size: 17px; }
  .windows-reader-chapters button { width: 100%; flex-shrink: 0; text-align: left; padding: 10px; color: inherit; background: transparent; border: 1px solid var(--reader-line); }
  .windows-reader-chapters button[aria-current=true] { border-color: var(--reader-accent); }
  :global(.novel-v2-shell) { height: 100%; }
  :global(.novel-v2-shell .v2-page-shell__inner) { height: 100%; max-width: none; padding: 0; }

  .novel-page { position: relative; width: 100%; height: 100%; min-width: 0; min-height: 0; overflow: hidden; color: var(--text-primary); background: var(--bg-deep, var(--bg-base)); }

  /* Subtle halftone grain background layer (utility class lives in tokens-v2.css). */
  .nv-grain { position: absolute; inset: 0; z-index: 0; opacity: 0.012; }

  .novel-scroll { position: relative; z-index: 1; height: 100%; overflow: auto; overscroll-behavior: contain; scrollbar-gutter: stable; }
  .home-scroll, .detail-scroll { padding: clamp(20px, 3.5vw, 48px); padding-bottom: max(48px, env(safe-area-inset-bottom)); }
  button, input, select { font: inherit; }
  button { color: inherit; }
  .sr-only { position: absolute; width: 1px; height: 1px; padding: 0; overflow: hidden; clip: rect(0,0,0,0); white-space: nowrap; border: 0; }

  :global(.nv-header) { padding-top: 4px; border-top: 0; }
  :global(.nv-header .v2-page-header__eyebrow) {
    color: var(--text-muted);
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: 0.78rem;
    font-weight: 400;
    letter-spacing: 0.14em;
    text-transform: none;
  }
  :global(.nv-header .v2-page-header__title) {
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: clamp(1.85rem, 2.8vw, 2.75rem);
    font-weight: 500;
    letter-spacing: -.015em;
    line-height: 1.15;
    color: var(--text-primary);
  }
  :global(.nv-header .v2-page-header__description) {
    color: var(--text-muted);
    font-size: 0.875rem;
  }
  :global(.nv-searchbar) {
    margin-top: clamp(18px, 3vw, 28px);
    padding: 0 0 8px;
    background: transparent;
    border: 0;
    border-bottom: 1px solid var(--border);
    border-radius: 0;
    transition: border-color 140ms ease;
  }
  :global(.nv-searchbar:focus-within) { border-bottom-color: var(--text-primary); }
  .eyebrow, .reader-kicker { color: var(--text-muted); font: 400 0.8rem/1.3 var(--v2-font-body, var(--font-ui)); letter-spacing: 0.04em; }
  .novel-search { width: 100%; min-height: 42px; display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 10px; }
  .novel-search :global(.icon) { color: var(--text-muted); }
  .novel-search input { width: 100%; height: 42px; padding: 0 4px; border: 0; outline: 0; color: var(--text-primary); background: transparent; font-size: 0.9375rem; }
  .novel-search input::placeholder { color: var(--text-muted); }
  .novel-search button, .primary-action {
    min-height: 36px;
    padding: 0 18px;
    border: 1px solid var(--text-primary);
    border-radius: 2px;
    background: var(--text-primary);
    color: var(--bg-deep, var(--bg-base));
    font-size: 0.8125rem;
    font-weight: 550;
    letter-spacing: 0.02em;
    cursor: pointer;
    transition: opacity 140ms ease;
  }
  .novel-search button:hover:not(:disabled), .primary-action:hover:not(:disabled) { opacity: 0.88; }
  .novel-search .search-cancel { border-color: var(--border-hover); background: transparent; color: var(--text-secondary); }
  .novel-search .search-progress { grid-column: 1 / -1; padding: 4px 2px 2px; color: var(--text-muted); font-size: 12px; }
  button:disabled { opacity: .34; cursor: not-allowed; }

  .source-tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem 1.75rem;
    margin: 22px 0 clamp(28px, 4.5vw, 52px);
    border: 0;
    border-bottom: 1px solid var(--border);
    background: transparent;
  }
  .source-tabs button {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 10px 2px 12px;
    border: 0;
    border-bottom: 1.5px solid transparent;
    border-radius: 0;
    margin-bottom: -1px;
    background: transparent;
    color: var(--text-muted);
    text-align: left;
    cursor: pointer;
    transition: color 140ms ease, border-color 140ms ease;
  }
  .source-tabs button.active {
    background: transparent;
    color: var(--text-primary);
    border-bottom-color: var(--accent, #e8557f);
    box-shadow: none;
  }
  .source-tabs button:hover { color: var(--text-primary); }
  .source-tabs strong { font-size: 0.875rem; font-weight: 500; }
  .source-tabs button.active strong { font-weight: 550; }
  .source-tabs span { color: var(--text-muted); font-size: 0.72rem; line-height: 1.35; }

  .section-heading { display: flex; align-items: baseline; justify-content: space-between; gap: 20px; margin-bottom: 20px; padding-bottom: 10px; border-bottom: 1px solid var(--border); }
  .section-heading h2 {
    margin: 0;
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: clamp(1.35rem, 2.2vw, 1.95rem);
    font-weight: 500;
    line-height: 1.2;
    letter-spacing: -.015em;
    color: var(--text-primary);
  }
  .section-heading p { margin: 0; color: var(--text-muted); font: 400 0.8125rem/1.3 var(--v2-font-body, var(--font-ui)); }
  .history-section { margin-bottom: clamp(32px, 5vw, 56px); }
  .history-row { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 0 28px; background: transparent; border: 0; }
  .history-row > button {
    position: relative;
    min-width: 0;
    min-height: 92px;
    display: grid;
    grid-template-columns: 48px minmax(0, 1fr) auto;
    align-items: center;
    gap: 14px;
    padding: 14px 0;
    border: 0;
    border-bottom: 1px solid var(--border);
    background: transparent;
    text-align: left;
    cursor: pointer;
    transition: background 140ms ease;
  }
  .history-row > button:hover { background: var(--bg-elev); }
  .history-cover { width: 48px; height: 66px; display: grid; place-items: center; overflow: hidden; border-radius: 2px; background: var(--bg-elev); color: var(--text-muted); }
  .history-cover img { width: 100%; height: 100%; object-fit: cover; }
  .history-copy { min-width: 0; display: grid; gap: 6px; }
  .history-copy strong, .history-copy small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .history-copy strong { font-size: 13.5px; font-weight: 500; }
  .history-copy small { color: var(--text-muted); font-size: 11.5px; }
  .history-percent { color: var(--text-secondary); font: 500 11.5px/1 var(--v2-font-body, var(--font-ui)); font-variant-numeric: tabular-nums; }
  .progress-track { position: absolute; left: 62px; right: 0; bottom: 10px; height: 1.5px; overflow: hidden; background: var(--border); }
  .progress-track i { display: block; height: 100%; background: var(--accent, #e8557f); }
  .hot-keywords { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin: -24px 0 28px; }
  .hot-keywords span { color: var(--text-muted); font-size: 11.5px; letter-spacing: 0.06em; }
  .hot-keywords button {
    padding: 4px 12px; border: 1px solid var(--border); border-radius: 999px;
    background: transparent; color: var(--text-secondary); font-size: 12px; cursor: pointer;
    transition: border-color 140ms ease, color 140ms ease, background 140ms ease;
  }
  .hot-keywords button:hover {
    border-color: var(--accent, #e8557f);
    background: color-mix(in srgb, var(--accent, #e8557f) 14%, transparent);
    color: var(--text-primary);
  }
  .shelf-section { margin-bottom: clamp(32px, 5vw, 56px); }
  .shelf-card-wrap { position: relative; }
  .shelf-remove {
    position: absolute; top: 8px; right: 8px; z-index: 2;
    display: grid; place-items: center; width: 24px; height: 24px;
    border: 1px solid rgba(255, 255, 255, 0.2); border-radius: 50%;
    background: rgba(11, 14, 20, 0.82); color: #f2f4f8; cursor: pointer;
    opacity: 0; transition: opacity 140ms ease, background 140ms ease;
  }
  .shelf-card-wrap:hover .shelf-remove, .shelf-remove:focus-visible { opacity: 1; }
  .shelf-remove:hover { background: var(--accent, #e8557f); border-color: var(--accent, #e8557f); }

  .book-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(168px, 1fr)); gap: 32px 20px; background: transparent; border: 0; }
  .book-card {
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 0;
    border: 0;
    border-radius: 2px;
    background: transparent;
    text-align: left;
    cursor: pointer;
    transition: transform 180ms ease;
  }
  .book-card:hover { transform: translateY(-2px); background: transparent; }
  .card-cover {
    position: relative;
    width: 100%;
    aspect-ratio: 2 / 3;
    min-height: 0;
    display: grid;
    place-items: center;
    overflow: hidden;
    border: 0;
    border-radius: 2px;
    background: var(--bg-elev);
    color: var(--text-muted);
  }
  .card-cover img { width: 100%; height: 100%; object-fit: cover; }
  .card-cover small {
    position: absolute;
    left: 6px;
    bottom: 6px;
    padding: 2px 6px;
    border-radius: 2px;
    background: rgba(11, 11, 12, 0.78);
    color: #f0ede6;
    font: 500 10px/1.2 var(--v2-font-body, var(--font-ui));
    letter-spacing: 0.02em;
  }
  .card-copy { min-width: 0; display: flex; flex-direction: column; gap: 4px; padding: 0; flex: 1; }
  .card-copy > strong {
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: 0.96rem;
    font-weight: 500;
    line-height: 1.35;
    letter-spacing: 0;
    color: var(--text-primary);
    overflow-wrap: anywhere;
    display: -webkit-box;
    line-clamp: 2;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .card-copy > small { margin-top: 0; color: var(--text-secondary); font-size: 0.78rem; line-height: 1.4; }
  .card-copy > span {
    display: -webkit-box;
    margin-top: 4px;
    overflow: hidden;
    color: var(--text-muted);
    font-size: 0.75rem;
    line-height: 1.55;
    line-clamp: 2;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
  }
  .card-copy > i {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-top: auto;
    padding-top: 8px;
    border-top: 1px solid var(--border);
    color: var(--text-muted);
    font: normal 400 0.72rem/1 var(--v2-font-body, var(--font-ui));
  }

  .source-intro { display: grid; grid-template-columns: repeat(auto-fill, minmax(290px, 1fr)); gap: 14px; background: transparent; border: 0; }
  .source-intro article {
    min-height: 0;
    display: flex;
    border: 1px solid var(--border);
    border-radius: var(--v2-radius-card, 3px);
    background: color-mix(in srgb, var(--bg-card, #161619) 62%, transparent);
    transition: border-color 160ms ease, background 160ms ease, transform 160ms ease;
  }
  .source-intro article:hover {
    border-color: color-mix(in srgb, var(--accent, #c9b896) 55%, var(--border-hover));
    background: color-mix(in srgb, var(--bg-hover, #1f1f24) 82%, transparent);
    transform: translateY(-1px);
  }
  .source-card-btn {
    width: 100%;
    padding: 20px 22px;
    border: 0;
    background: transparent;
    color: inherit;
    text-align: left;
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .source-card-head { display: flex; align-items: center; justify-content: space-between; gap: 10px; }
  .source-badge {
    flex: 0 0 auto;
    padding: 2px 8px;
    border-radius: 2px;
    font: 500 10.5px/1.4 var(--v2-font-body, var(--font-ui));
    letter-spacing: 0.02em;
  }
  .source-badge--ok {
    border: 1px solid rgba(74, 222, 128, 0.34);
    background: rgba(74, 222, 128, 0.1);
    color: #86efac;
  }
  .source-badge--warn {
    border: 1px solid rgba(251, 191, 36, 0.28);
    background: rgba(251, 191, 36, 0.08);
    color: #fcd34d;
  }
  .source-intro h2 {
    margin: 0;
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: clamp(1.08rem, 1.5vw, 1.28rem);
    font-weight: 500;
    line-height: 1.25;
    color: var(--text-primary);
  }
  .source-intro p { margin: 0; color: var(--text-secondary); font-size: 0.82rem; line-height: 1.65; }
  .source-intro small { display: block; margin-top: auto; padding-top: 8px; border-top: 1px solid var(--border); color: var(--text-muted); font: 400 0.73rem/1.4 var(--v2-font-body, var(--font-ui)); }
  .source-intro aside { grid-column: 1 / -1; display: flex; align-items: center; gap: 10px; margin-top: 8px; padding: 14px 16px; border: 1px solid var(--border); border-radius: var(--v2-radius-card, 3px); background: color-mix(in srgb, var(--bg-surface, #111) 60%, transparent); color: var(--text-muted); }
  .source-intro aside p { margin: 0; font-size: 0.78rem; line-height: 1.6; }
  .source-intro aside :global(.icon) { color: var(--text-secondary); }

  .error-banner { display: flex; align-items: center; gap: 10px; margin-bottom: 24px; padding: 12px 14px; border: 1px solid var(--border); border-left: 2px solid var(--v2-color-danger, #f87171); border-radius: 2px; color: var(--v2-color-danger, #f87171); background: var(--bg-elev); font-size: 12.5px; }
  .error-banner span { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .error-banner button { min-height: 32px; padding: 0 12px; border: 1px solid var(--border-hover); border-radius: 2px; background: transparent; color: var(--text-primary); cursor: pointer; }
  .spinner { width: 22px; height: 22px; border: 1.5px solid var(--border); border-top-color: var(--text-primary); border-radius: 50%; animation: spin .8s linear infinite; }

  .module-bar { min-height: 48px; display: flex; justify-content: space-between; align-items: center; border-bottom: 1px solid var(--border); }
  .back-button, .hero-actions button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-height: 36px;
    padding: 0 14px;
    border: 1px solid var(--border);
    border-radius: 2px;
    background: transparent;
    color: var(--text-primary);
    font-size: 0.8125rem;
    font-weight: 500;
    cursor: pointer;
    transition: border-color 140ms ease, background 140ms ease;
  }
  .back-button:hover, .hero-actions button:not(.primary-action):hover { border-color: var(--border-hover); background: var(--bg-elev); }
  .book-hero {
    position: relative;
    overflow: hidden;
    display: grid;
    grid-template-columns: minmax(200px, 280px) minmax(0, 1fr);
    gap: clamp(28px, 5vw, 72px);
    padding: clamp(32px, 5vw, 64px) clamp(18px, 3vw, 32px);
    border-bottom: 1px solid var(--border);
    border-left: 3px solid var(--accent, #e8557f);
    background: var(--bg-elev);
  }
  .book-hero-backdrop {
    position: absolute; inset: -30px; z-index: 0; opacity: 0.24;
    filter: blur(36px) saturate(1.15); pointer-events: none;
  }
  .book-hero-backdrop img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .hero-cover, .hero-copy { position: relative; z-index: 1; }
  .hero-cover { aspect-ratio: 2/3; display: grid; place-items: center; overflow: hidden; border: 1px solid rgba(255, 255, 255, 0.12); border-radius: 4px; background: var(--bg-elev); box-shadow: 0 18px 42px rgba(0, 0, 0, 0.42); }
  .hero-actions button.in-shelf {
    border-color: color-mix(in srgb, var(--accent, #e8557f) 60%, transparent);
    background: color-mix(in srgb, var(--accent, #e8557f) 14%, transparent);
    color: var(--accent, #e8557f);
  }
  .catalog-tools { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  .chapter-filter-box {
    display: flex; align-items: center; gap: 6px; padding: 0 9px;
    border: 1px solid var(--border); border-radius: 4px; background: var(--bg-elev); color: var(--text-muted);
  }
  .chapter-filter-box input { width: 140px; height: 28px; border: 0; outline: 0; background: transparent; color: var(--text-primary); font: inherit; font-size: 12px; }
  .chapter-order-btn {
    min-height: 30px; padding: 0 11px; border: 1px solid var(--border); border-radius: 4px;
    background: transparent; color: var(--text-secondary); font-size: 12px; cursor: pointer;
  }
  .chapter-order-btn:hover { border-color: var(--accent, #e8557f); color: var(--text-primary); }
  .hero-cover img { width: 100%; height: 100%; object-fit: cover; }
  .hero-cover > span { display: grid; justify-items: center; gap: 14px; color: var(--text-muted); }
  .hero-copy { align-self: center; }
  .hero-copy h1 {
    max-width: 20ch;
    margin: 10px 0 12px;
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: clamp(2rem, 4.2vw, 3.75rem);
    font-weight: 500;
    line-height: 1.08;
    letter-spacing: -.02em;
    overflow-wrap: anywhere;
  }
  .author { margin: 0; color: var(--text-secondary); font-size: 0.9375rem; }
  .summary { max-width: 72ch; margin: 22px 0 0; color: var(--text-secondary); font-size: 0.875rem; line-height: 1.85; }
  .book-tags { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 20px; }
  .book-tags span { padding: 4px 8px; border: 1px solid var(--border); border-radius: 2px; color: var(--text-muted); font-size: 11px; }
  .book-tags span.verified { border-color: rgba(74,222,128,0.4); color: var(--v2-color-success, #4ade80); }
  .hero-actions { display: flex; flex-wrap: wrap; gap: 10px; margin-top: 26px; }
  .hero-actions .primary-action { border-color: var(--text-primary); background: var(--text-primary); color: var(--bg-deep, var(--bg-base)); }
  .chapter-error { display: flex; align-items: center; gap: 10px; max-width: 70ch; margin-top: 14px; padding: 11px 13px; border: 1px solid var(--border); border-left: 2px solid var(--v2-color-danger, #f87171); border-radius: 2px; background: var(--bg-elev); color: var(--v2-color-danger, #f87171); font-size: 12px; line-height: 1.5; }
  .chapter-error span { min-width: 0; flex: 1; overflow-wrap: anywhere; }
  .chapter-error button { min-height: 32px; padding: 0 12px; border: 1px solid currentColor; border-radius: 2px; background: transparent; color: inherit; cursor: pointer; }
  .rights-note { max-width: 70ch; margin: 16px 0 0; color: var(--text-muted); font-size: 11px; line-height: 1.6; }
  .catalog-section { padding: clamp(28px, 4vw, 56px) 0; }
  .download-only { min-height: 120px; display: flex; align-items: center; justify-content: center; gap: 12px; padding: 24px; color: var(--text-muted); text-align: center; }
  .download-only p { margin: 0; max-width: 520px; line-height: 1.6; }
  .chapter-list { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); border-top: 1px solid var(--border); }
  .chapter-list button { min-width: 0; min-height: 54px; display: grid; grid-template-columns: 44px minmax(0, 1fr) auto auto; align-items: center; gap: 12px; padding: 8px 14px 8px 0; border: 0; border-bottom: 1px solid var(--border); background: transparent; text-align: left; cursor: pointer; transition: background 140ms ease; }
  .chapter-list button:hover { background: var(--bg-elev); }
  .chapter-list button:nth-child(odd) { padding-right: 26px; border-right: 1px solid var(--border); }
  .chapter-list button:nth-child(even) { padding-left: 20px; }
  .chapter-number, .chapter-progress { color: var(--text-muted); font: 400 11px/1 var(--v2-font-body, var(--font-ui)); font-variant-numeric: tabular-nums; }
  .chapter-title { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 13px; }
  .offline-toolbar { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; margin-bottom: 16px; padding: 10px 0; border: 0; border-bottom: 1px solid var(--border); background: transparent; }
  .offline-toolbar label { display: inline-flex; align-items: center; gap: 6px; color: var(--text-muted); font-size: 12px; }
  .offline-toolbar input { width: 3.5rem; min-height: 30px; padding: 3px 6px; border: 1px solid var(--border); border-radius: 2px; background: transparent; color: inherit; }
  .offline-toolbar button { min-height: 32px; padding: 0 12px; border: 1px solid var(--border); border-radius: 2px; background: transparent; cursor: pointer; font-size: 12px; }
  .offline-toolbar button.primary-action { border-color: var(--text-primary); background: var(--text-primary); color: var(--bg-deep, var(--bg-base)); }
  .offline-toolbar button:disabled { opacity: .38; cursor: not-allowed; }
  .offline-unsupported { margin: 0 0 14px; color: var(--text-muted); font-size: 11.5px; }
  .chapter-entry { display: grid; grid-template-columns: auto minmax(0, 1fr); align-items: stretch; gap: 5px; }
  .chapter-entry button { width: 100%; }
  .chapter-check { width: 15px; margin-inline: 4px; accent-color: var(--accent); }

  .reader-shell { position: relative; z-index: 1; width: 100%; height: 100%; display: grid; grid-template-rows: auto minmax(0, 1fr); background: var(--reader-bg); color: var(--reader-text); --reader-bg: var(--bg-deep, #0b0b0c); --reader-panel: var(--bg-surface, #121214); --reader-text: #e8e3d9; --reader-muted: #8c8982; --reader-line: rgba(240,237,230,.12); --reader-accent: var(--accent, #e8557f); }
  .reader-shell.theme-ink { --reader-bg: #000000; --reader-panel: #070709; --reader-text: #e4e4e7; --reader-muted: #71717a; --reader-line: rgba(255,255,255,.12); --reader-accent: var(--accent, #e8557f); }
  .reader-shell.theme-paper { --reader-bg: #f4f1ea; --reader-panel: #f4f1ea; --reader-text: #22201b; --reader-muted: #716c63; --reader-line: rgba(30,25,20,.14); --reader-accent: #6d4f38; }
  .reader-shell.theme-sepia { --reader-bg: #e5d8be; --reader-panel: #e5d8be; --reader-text: #34291d; --reader-muted: #77634b; --reader-line: rgba(60,42,25,.16); --reader-accent: #6c462b; }
  .reader-progress-hairline { position: absolute; top: 0; right: 0; left: 0; z-index: 12; height: 2px; background: transparent; pointer-events: none; }
  .reader-progress-hairline i { display: block; height: 100%; background: var(--reader-accent); transition: width 160ms ease; }
  .reader-shell.is-immersive .reader-toolbar { display: none; }
  .reader-shell.is-immersive { grid-template-rows: minmax(0, 1fr); }
  .immersive-restore-pill {
    position: absolute; top: 12px; right: 16px; z-index: 11;
    padding: 5px 12px; border: 1px solid var(--reader-line); border-radius: 999px;
    background: color-mix(in srgb, var(--reader-panel) 84%, transparent);
    backdrop-filter: blur(12px); color: var(--reader-text); font-size: 12px; cursor: pointer;
  }
  .reader-controls button.is-active {
    border-color: var(--reader-accent);
    color: var(--reader-accent);
    background: color-mix(in srgb, var(--reader-accent) 14%, transparent);
  }
  .desktop-chapter-drawer {
    position: absolute; top: 62px; right: 0; bottom: 0; z-index: 10;
    width: min(320px, 84vw); display: flex; flex-direction: column;
    border-left: 1px solid var(--reader-line);
    background: color-mix(in srgb, var(--reader-panel) 94%, transparent);
    backdrop-filter: blur(18px);
    box-shadow: -12px 0 36px rgba(0, 0, 0, 0.42);
  }
  .desktop-chapter-drawer .drawer-head {
    display: flex; align-items: flex-start; justify-content: space-between; gap: 10px;
    padding: 14px; border-bottom: 1px solid var(--reader-line);
  }
  .desktop-chapter-drawer .drawer-head small { display: block; color: var(--reader-accent); font: 700 9.5px/1 var(--font-mono, monospace); letter-spacing: 0.14em; margin-bottom: 3px; }
  .desktop-chapter-drawer .drawer-actions { display: flex; gap: 6px; }
  .desktop-chapter-drawer .drawer-actions button { padding: 3px 8px; border: 1px solid var(--reader-line); border-radius: 4px; background: transparent; color: inherit; font-size: 11px; cursor: pointer; }
  .desktop-chapter-drawer .drawer-search {
    display: flex; align-items: center; gap: 6px; margin: 10px 12px 4px; padding: 0 9px;
    border: 1px solid var(--reader-line); border-radius: 4px; color: var(--reader-muted);
  }
  .desktop-chapter-drawer .drawer-search input { width: 100%; height: 30px; border: 0; outline: 0; background: transparent; color: var(--reader-text); font: inherit; font-size: 12px; }
  .desktop-chapter-drawer .drawer-list { flex: 1; min-height: 0; overflow-y: auto; padding: 6px 8px 24px; display: grid; gap: 2px; align-content: start; }
  .desktop-chapter-drawer .drawer-list button {
    display: grid; grid-template-columns: 36px minmax(0, 1fr) auto; align-items: center; gap: 8px;
    padding: 9px 10px; border: 1px solid transparent; border-radius: 4px;
    background: transparent; color: var(--reader-text); text-align: left; font-size: 12.5px; cursor: pointer;
  }
  .desktop-chapter-drawer .drawer-list button.is-current {
    border-color: color-mix(in srgb, var(--reader-accent) 55%, transparent);
    background: color-mix(in srgb, var(--reader-accent) 14%, transparent);
  }
  .desktop-chapter-drawer .d-num, .desktop-chapter-drawer .drawer-list small { color: var(--reader-muted); font-size: 11px; font-variant-numeric: tabular-nums; }
  .desktop-chapter-drawer .d-title { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .reader-toolbar { z-index: 2; min-height: 62px; display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 14px; padding: max(8px, env(safe-area-inset-top)) max(14px, env(safe-area-inset-right)) 8px max(14px, env(safe-area-inset-left)); border-bottom: 1px solid var(--reader-line); background: var(--reader-panel); }
  .icon-button { width: 40px; height: 40px; display: grid; place-items: center; border: 1px solid var(--reader-line); border-radius: 2px; background: transparent; cursor: pointer; }
  .reader-identity { min-width: 0; display: grid; gap: 3px; }
  .reader-identity small { color: var(--reader-muted); font: 400 11px/1.2 var(--v2-font-body, var(--font-ui)); }
  .reader-identity strong, .reader-identity span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .reader-identity strong { font-size: 13.5px; font-weight: 500; }
  .reader-identity span { color: var(--reader-muted); font-size: 11px; }
  .reader-controls { display: flex; align-items: center; gap: 6px; }
  .reader-controls button, .reader-controls select { min-height: 34px; border: 1px solid var(--reader-line); border-radius: 2px; background: transparent; color: inherit; }
  .reader-controls button { min-width: 36px; padding: 0 8px; cursor: pointer; }
  .reader-controls output { min-width: 26px; color: var(--reader-muted); font: 500 11px/1 var(--v2-font-body, var(--font-ui)); font-variant-numeric: tabular-nums; text-align: center; }
  .reader-controls select { padding: 0 8px; }
  .reader-mode-control select { border-color: var(--reader-line); color: var(--reader-text); font-weight: 500; }
  .reader-controls option { background: #181818; color: #eee; }
  .reader-scroll { min-height: 0; overflow: auto; overscroll-behavior: contain; scroll-behavior: smooth; }
  /* Each CSS column is a reading page, but the article itself is the only
     snap target. Mandatory snapping therefore reset restored positions to the
     article start. Keep horizontal paging free to retain saved progress. */
  .reader-scroll.paged { overflow-x: auto; overflow-y: hidden; overscroll-behavior-x: contain; }
  .reader-article { width: min(100% - 36px, var(--reader-measure, 820px)); min-height: 100%; margin: 0 auto; padding: clamp(48px, 8vh, 100px) 0 max(80px, env(safe-area-inset-bottom)); }
  .reader-scroll.paged .reader-article { width: max-content; min-width: 100%; height: 100%; min-height: 0; margin: 0; padding: clamp(28px, 5vh, 64px) max(7vw, 44px) max(44px, env(safe-area-inset-bottom)); scroll-snap-align: start; }
  .reader-kicker { margin: 0 0 14px; color: var(--reader-muted); }
  .reader-article h1 {
    margin: 0;
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: clamp(1.75rem, 3.6vw, 2.85rem);
    font-weight: 500;
    line-height: 1.18;
    letter-spacing: -.015em;
  }
  .reader-rule { width: 48px; height: 1px; margin: 24px 0 38px; background: var(--reader-line); }
  .reader-prose { white-space: pre-wrap; color: var(--reader-text); font-family: var(--reader-font-family, var(--v2-font-serif-reading, "Shippori Mincho", "Noto Serif SC", "Source Han Serif SC", "Songti SC", serif)); font-size: var(--reader-font-size); line-height: var(--reader-line-height); letter-spacing: .018em; overflow-wrap: anywhere; }
  .reader-prose p { margin: 0 0 1.05em; text-indent: var(--reader-indent, 0); }
  .reader-prose p:last-child { margin-bottom: 0; }
  .reader-scroll.paged .reader-prose { height: calc(100% - 138px); max-width: none; column-width: min(68vw, 700px); column-gap: clamp(34px, 5vw, 72px); column-fill: auto; overflow-wrap: normal; }
  .reader-scroll.paged .reader-prose::first-letter { font-size: 1.12em; }
  .reader-scroll.paged .chapter-navigation { width: calc(100vw - 14vw); min-width: calc(100vw - 14vw); break-before: column; }
  .chapter-navigation { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); margin-top: 80px; border-top: 1px solid var(--reader-line); border-bottom: 1px solid var(--reader-line); }
  .chapter-navigation button { min-height: 54px; display: flex; align-items: center; justify-content: center; gap: 8px; border: 0; border-right: 1px solid var(--reader-line); background: transparent; cursor: pointer; }
  .chapter-navigation button:last-child { border-right: 0; }

  .detail-loading { position: absolute; inset: 0; z-index: 9; display: flex; align-items: center; justify-content: center; gap: 12px; background: color-mix(in srgb, var(--bg-deep, #0b0b0c) 86%, transparent); }
  @keyframes spin { to { transform: rotate(360deg); } }

  @media (max-width: 1180px) {
    .book-grid { grid-template-columns: repeat(auto-fill, minmax(156px, 1fr)); }
    .history-row { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  }
  @media (max-width: 760px) {
    .home-scroll, .detail-scroll { padding: 16px; padding-bottom: max(24px, env(safe-area-inset-bottom)); }
    .source-tabs { gap: 0.25rem 1.25rem; margin: 16px 0 28px; flex-wrap: nowrap; overflow-x: auto; scrollbar-width: none; }
    .source-tabs::-webkit-scrollbar { display: none; }
    .source-tabs button { flex: 0 0 auto; min-height: 48px; }
    .history-row, .source-intro, .chapter-list { grid-template-columns: 1fr; }
    .book-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 22px 14px; }
    .source-intro aside { grid-column: auto; }
    .book-hero { grid-template-columns: 112px minmax(0, 1fr); gap: 18px; padding: 24px 0; }
    .hero-copy h1 { font-size: clamp(1.5rem, 6vw, 2.5rem); }
    .summary { grid-column: 1 / -1; font-size: 0.84rem; }
    .hero-actions { grid-column: 1 / -1; }
    .hero-actions button { flex: 1 1 auto; }
    .chapter-list button:nth-child(odd), .chapter-list button:nth-child(even) { padding: 8px 10px 8px 0; border-right: 0; }
    .reader-toolbar { grid-template-columns: auto minmax(0, 1fr); }
    .reader-controls { grid-column: 1 / -1; justify-content: flex-end; overflow-x: auto; padding-top: 7px; border-top: 1px solid var(--reader-line); }
    .reader-article { width: min(100% - 28px, 720px); padding-top: 46px; }
  }
  @media (orientation: landscape) and (max-height: 600px) {
    .home-scroll, .detail-scroll { padding-top: max(12px, env(safe-area-inset-top)); padding-right: max(14px, env(safe-area-inset-right)); padding-bottom: max(14px, env(safe-area-inset-bottom)); }
    .source-tabs { margin: 12px 0 22px; }
    .source-tabs span { display: none; }
    .reader-toolbar { grid-template-columns: auto minmax(0, 1fr) auto; padding-top: max(6px, env(safe-area-inset-top)); }
    .reader-controls { grid-column: auto; border-top: 0; padding-top: 0; }
    .reader-article { padding-top: 36px; }
  }

  /* ── Reduced motion ── */
  @media (prefers-reduced-motion: reduce) {
    .spinner { animation: none; }
    .reader-scroll { scroll-behavior: auto; }
    .reader-progress-hairline i, .hot-keywords button, .shelf-remove, :global(.nv-searchbar), .novel-search button, .source-tabs button, .history-row > button, .book-card, .back-button, .hero-actions button, .chapter-list button { transition: none; }
    .book-card:hover { transform: none; }
  }
  :global([data-motion="reduce"]) .spinner { animation: none; }
  :global([data-motion="reduce"]) .reader-scroll { scroll-behavior: auto; }
  :global([data-motion="reduce"] .nv-searchbar),
  :global([data-motion="reduce"]) .novel-search button,
  :global([data-motion="reduce"]) .source-tabs button,
  :global([data-motion="reduce"]) .history-row > button,
  :global([data-motion="reduce"]) .book-card,
  :global([data-motion="reduce"]) .back-button,
  :global([data-motion="reduce"]) .hero-actions button,
  :global([data-motion="reduce"]) .chapter-list button { transition: none; }
  :global([data-motion="reduce"]) .book-card:hover { transform: none; }
</style>
