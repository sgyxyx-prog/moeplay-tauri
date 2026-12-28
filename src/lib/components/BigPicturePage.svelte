<script lang="ts" module>
  import type { AdaptiveChromaPalette, RgbColor } from "../features/media-workspace/model/chromaTypes";

  export interface ScenePalette {
    accent: string;
    paper: string;
    ink: string;
    onAccent: string;
    source: "media" | "fallback";
  }

  export const SCENE_PALETTES: readonly ScenePalette[] = [
    { accent: "#ff4d5f", paper: "#f8f2e8", ink: "#0b0b0e", onAccent: "#08090c", source: "fallback" },
    { accent: "#75e0d1", paper: "#f1f4e9", ink: "#08100f", onAccent: "#08090c", source: "fallback" },
    { accent: "#ffd34d", paper: "#fff8df", ink: "#100e08", onAccent: "#08090c", source: "fallback" },
    { accent: "#9d82ff", paper: "#f4efff", ink: "#0d0a14", onAccent: "#08090c", source: "fallback" },
    { accent: "#ff7ab5", paper: "#fff0f5", ink: "#13090e", onAccent: "#08090c", source: "fallback" },
    { accent: "#7bb8ff", paper: "#eef6ff", ink: "#080e16", onAccent: "#08090c", source: "fallback" },
  ] as const;

  const STAGE_BG: RgbColor = { r: 8, g: 9, b: 12 };
  const DARK_INK: RgbColor = { r: 9, g: 11, b: 16 };
  const LIGHT_INK: RgbColor = { r: 248, g: 246, b: 240 };
  const PAPER_BASE: RgbColor = { r: 245, g: 242, b: 236 };

  function clampByte(value: number): number {
    return Math.max(0, Math.min(255, Math.round(value)));
  }

  function channelToHex(value: number): string {
    return clampByte(value).toString(16).padStart(2, "0");
  }

  function rgbToHex({ r, g, b }: RgbColor): string {
    return `#${channelToHex(r)}${channelToHex(g)}${channelToHex(b)}`;
  }

  function mixRgb(a: RgbColor, b: RgbColor, amount: number): RgbColor {
    const t = Math.max(0, Math.min(1, amount));
    return {
      r: clampByte(a.r + (b.r - a.r) * t),
      g: clampByte(a.g + (b.g - a.g) * t),
      b: clampByte(a.b + (b.b - a.b) * t),
    };
  }

  export function relativeLuminance({ r, g, b }: RgbColor): number {
    const [rl, gl, bl] = [r, g, b].map((value) => {
      const normalized = Math.max(0, Math.min(255, value)) / 255;
      return normalized <= 0.04045 ? normalized / 12.92 : ((normalized + 0.055) / 1.055) ** 2.4;
    });
    return rl * 0.2126 + gl * 0.7152 + bl * 0.0722;
  }

  export function contrastRatio(a: RgbColor, b: RgbColor): number {
    const l1 = relativeLuminance(a);
    const l2 = relativeLuminance(b);
    return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
  }

  export function ensureReadableAccent(color: RgbColor, background: RgbColor = STAGE_BG): RgbColor {
    let candidate: RgbColor = { r: clampByte(color.r), g: clampByte(color.g), b: clampByte(color.b) };
    for (let step = 0; step < 24 && contrastRatio(candidate, background) < 5.0; step++) {
      candidate = mixRgb(candidate, { r: 255, g: 255, b: 255 }, 0.14);
    }
    return candidate;
  }

  export function fallbackScenePalette(index: number): ScenePalette {
    const len = SCENE_PALETTES.length;
    const safe = ((Math.trunc(Number.isFinite(index) ? index : 0) % len) + len) % len;
    return SCENE_PALETTES[safe];
  }

  export function paletteToScenePalette(
    palette: AdaptiveChromaPalette | null | undefined,
    fallbackIndex: number,
  ): ScenePalette {
    if (!palette || palette.source !== "media") return fallbackScenePalette(fallbackIndex);
    const accentRgb = ensureReadableAccent(palette.accent);
    const paperRgb = mixRgb(PAPER_BASE, accentRgb, 0.06);
    const onAccentRgb = contrastRatio(accentRgb, DARK_INK) >= contrastRatio(accentRgb, LIGHT_INK) ? DARK_INK : LIGHT_INK;
    return {
      accent: rgbToHex(accentRgb),
      paper: rgbToHex(paperRgb),
      ink: rgbToHex(DARK_INK),
      onAccent: rgbToHex(onAccentRgb),
      source: "media",
    };
  }
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import { gameStore } from "../stores/games.svelte";
  import { uiStore } from "../stores/ui.svelte";
  import type { Game } from "../stores/games.svelte";
  import Icon from "./Icon.svelte";
  import BigPictureDetail from "./BigPictureDetail.svelte";
  import BPSearch from "./BPSearch.svelte";
  import BigPictureBackground from "./bigpicture/BigPictureBackground.svelte";
  import BigPictureWheel from "./bigpicture/BigPictureWheel.svelte";
  import BigPictureHero from "./bigpicture/BigPictureHero.svelte";
  import BigPictureMediaTab from "./bigpicture/BigPictureMediaTab.svelte";
  import { fileSrc } from "../utils";
  import { coverOf as gameCoverOf, hasHeroBackground, heroImageOf as gameHeroImageOf } from "../utils/game";
  import { adaptiveChromaPaletteCache, loadAdaptiveChromaPalette } from "../features/media-workspace/chroma";
  import { attachGamepad, type GamepadAttachment } from "./switch/useGamepad.svelte";
  import { getDefaultGamepadFocusRuntime } from "../actions/a11y/gamepadFocus";
  import {
    formatGamepadBattery,
    getCombinedGamepads,
    subscribeNativeGamepads,
    type NativeGamepadSnapshot,
  } from "../actions/a11y/nativeGamepad";
  import { gamepadGlyphFor, type GamepadAction } from "../platform/gamepadRemap";
  import defaultLibraryBackdrop from "../assets/default-library-backdrop.webp";
  import { animeStore } from "../stores/anime.svelte";

  type BigPictureTab = "game" | "media";
  type BigPictureZone = "top-nav" | "wheel" | "hero" | "media" | "detail" | "search" | "keyboard";
  type BigPictureMemory = { tab?: BigPictureTab; focusIdx?: number; filterAll?: boolean; filterMode?: "all" | "local" | "recent" };
  type FilterMode = "all" | "local" | "recent";

  const BP_MEMORY_KEY = "moeplay-bigpicture-memory-v1";

  let bpTab = $state<BigPictureTab>("game");
  let activeZone = $state<BigPictureZone>("wheel");
  let focusIdx = $state(0);
  let topFocusIdx = $state(0);
  let filterMode = $state<FilterMode>("all");
  let showDetail = $state(false);
  let showSearch = $state(false);
  let now = $state(new Date());
  let bgCurrent = $state<string>(defaultLibraryBackdrop);
  let bgPrevious = $state<string | null>(null);
  let bgFading = $state(false);
  let prefersReducedMotion = $state(false);
  let bgTimer: ReturnType<typeof setTimeout> | null = null;
  let wheelLockUntil = 0;
  let topNavEl = $state<HTMLElement>();
  let detailReturnFocus = $state<HTMLElement | null>(null);
  let searchReturnFocus = $state<HTMLElement | null>(null);
  let detailReturnZone = $state<BigPictureZone>("wheel");
  let searchReturnZone = $state<BigPictureZone>("top-nav");
  let topScope: GamepadAttachment | null = null;
  let padLayoutTag = $state("");
  let bpPadLayout = $state<"xbox" | "nintendo" | "playstation">("xbox");
  const glyph = (action: GamepadAction) => gamepadGlyphFor(action, bpPadLayout);

  const allGames = $derived(gameStore.allGames);
  const installedGames = $derived(gameStore.installedGames);
  const filteredGames = $derived.by(() => {
    if (filterMode === "local") return installedGames;
    if (filterMode === "recent") {
      const lastPlayedOf = (g: Game) => g.play_tracker?.last_played ?? g.last_played ?? "";
      return [...allGames].sort((a, b) => String(lastPlayedOf(b)).localeCompare(String(lastPlayedOf(a))));
    }
    return allGames;
  });
  const focusGame = $derived(filteredGames[focusIdx] ?? null);
  const backgroundArt = $derived(pickBackgroundArt(focusGame));
  const isHeroBg = $derived(hasHeroBackground(focusGame));
  const clock = $derived(now.toLocaleTimeString("zh-CN", { hour: "2-digit", minute: "2-digit", hour12: false }));

  const TOP_ITEMS = ["game", "media", "search", "exit", "settings"] as const;
  let extractedPalette = $state<{ url: string; palette: AdaptiveChromaPalette } | null>(null);
  const paletteSourceUrl = $derived.by(() => {
    if (!focusGame) return null;
    return fileSrc(gameCoverOf(focusGame)) ?? (hasHeroBackground(focusGame) ? backgroundArt : null);
  });
  const scenePalette = $derived.by(() => {
    const url = paletteSourceUrl;
    if (!url) return fallbackScenePalette(focusIdx);
    if (extractedPalette && extractedPalette.url === url) {
      return paletteToScenePalette(extractedPalette.palette, focusIdx);
    }
    const cached = adaptiveChromaPaletteCache.get(url);
    if (cached) return paletteToScenePalette(cached, focusIdx);
    return fallbackScenePalette(focusIdx);
  });

  function readBpMemory(): BigPictureMemory {
    if (typeof localStorage === "undefined") return {};
    try {
      const parsed: unknown = JSON.parse(localStorage.getItem(BP_MEMORY_KEY) ?? "{}");
      if (typeof parsed !== "object" || parsed === null) return {};
      const raw = parsed as Record<string, unknown>;
      const memory: BigPictureMemory = {};
      if (raw.tab === "game" || raw.tab === "media") memory.tab = raw.tab;
      if (typeof raw.focusIdx === "number" && Number.isFinite(raw.focusIdx) && raw.focusIdx >= 0) {
        memory.focusIdx = Math.floor(raw.focusIdx);
      }
      if (raw.filterMode === "all" || raw.filterMode === "local" || raw.filterMode === "recent") memory.filterMode = raw.filterMode;
      return memory;
    } catch {
      return {};
    }
  }

  function writeBpMemory() {
    if (typeof localStorage === "undefined") return;
    localStorage.setItem(BP_MEMORY_KEY, JSON.stringify({ tab: bpTab, focusIdx, filterMode } as BigPictureMemory));
  }

  function pickBackgroundArt(game: Game | null): string {
    if (!game) return defaultLibraryBackdrop;
    return fileSrc(gameHeroImageOf(game)) ?? defaultLibraryBackdrop;
  }

  const weekHours = $derived.by(() => {
    const since = Date.now() - 7 * 86400000;
    let seconds = 0;
    for (const game of allGames) {
      for (const session of game.play_tracker?.sessions ?? []) {
        if (new Date(session.start_time).getTime() >= since) seconds += session.duration_seconds ?? 0;
      }
    }
    return (seconds / 3600).toFixed(1);
  });

  function move(delta: number) {
    if (filteredGames.length === 0) return;
    focusIdx = Math.max(0, Math.min(filteredGames.length - 1, focusIdx + delta));
  }
  function setFocus(index: number) { if (index >= 0 && index < filteredGames.length) focusIdx = index; }
  function focusTop(index = topFocusIdx) {
    topFocusIdx = Math.max(0, Math.min(TOP_ITEMS.length - 1, index));
    queueMicrotask(() => topNavEl?.querySelector<HTMLElement>(`[data-top-index="${topFocusIdx}"]`)?.focus({ preventScroll: true }));
  }
  function setZone(zone: BigPictureZone, focus = true) {
    activeZone = zone;
    getDefaultGamepadFocusRuntime()?.setActiveZone(zone);
    if (focus && zone === "top-nav") focusTop();
  }
  function enterContent() { setZone(bpTab === "game" ? "wheel" : "media"); }
  function switchTab(tab: BigPictureTab, enter = true) {
    bpTab = tab;
    topFocusIdx = tab === "game" ? 0 : 1;
    if (tab === "media") void animeStore.loadRecommendations();
    setZone(enter ? (tab === "game" ? "wheel" : "media") : "top-nav");
  }
  function cycleTab(direction: -1 | 1) { switchTab(direction < 0 ? "game" : "media", true); }
  function moveTop(direction: number) { focusTop((topFocusIdx + direction + TOP_ITEMS.length) % TOP_ITEMS.length); }
  function activateTop() {
    switch (TOP_ITEMS[topFocusIdx]) {
      case "game": switchTab("game"); break;
      case "media": switchTab("media"); break;
      case "search": openSearch(); break;
      case "exit": exitBigPicture(); break;
      case "settings": openSettings(); break;
    }
  }

  function openDetail() {
    if (!focusGame || showSearch) return;
    detailReturnZone = activeZone === "hero" ? "hero" : "wheel";
    detailReturnFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    showDetail = true;
    activeZone = "detail";
  }
  function closeDetail() {
    if (!showDetail) return;
    showDetail = false;
    setZone(detailReturnZone, false);
    queueMicrotask(() => detailReturnFocus?.isConnected && detailReturnFocus.focus({ preventScroll: true }));
  }
  function openSearch() {
    if (showDetail || showSearch) return;
    searchReturnZone = activeZone;
    searchReturnFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    showSearch = true;
    activeZone = "keyboard";
  }
  function closeSearch() {
    showSearch = false;
    setZone(searchReturnZone, false);
    queueMicrotask(() => searchReturnFocus?.isConnected && searchReturnFocus.focus({ preventScroll: true }));
  }

  async function launchFocus() { if (focusGame) await gameStore.launch(focusGame.id); }
  async function toggleFav() { if (focusGame) await gameStore.toggleFavorite(focusGame.id); }
  function openImport() { uiStore.setBigPicture(false); uiStore.currentView = "steam-import"; }
  function openSettings() { uiStore.setBigPicture(false); uiStore.currentView = "settings"; }
  function exitBigPicture() { uiStore.setBigPicture(false); }
  function back() {
    if (showSearch) { closeSearch(); return; }
    if (showDetail) { closeDetail(); return; }
    if (activeZone === "hero" || activeZone === "media") { setZone(activeZone === "hero" ? "wheel" : "top-nav"); return; }
    if (activeZone === "top-nav") { exitBigPicture(); return; }
    setZone("top-nav");
  }
  function toggleFilter() {
    filterMode = filterMode === "all" ? "local" : filterMode === "local" ? "recent" : "all";
    focusIdx = 0;
  }
  function refreshPadLayoutTag() {
    const pads = getDefaultGamepadFocusRuntime()?.getConnectedPads() ?? [];
    bpPadLayout = pads[0]?.layout ?? bpPadLayout;
    const rawPad = getCombinedGamepads()[0] as Partial<NativeGamepadSnapshot> | undefined;
    const bat = formatGamepadBattery(rawPad?.batteryLevel);
    const baseTag = pads[0] ? (pads[0].layout === "nintendo" ? "任天堂布局" : "Xbox 布局") : "";
    padLayoutTag = baseTag ? (bat ? `${baseTag} · ${bat}` : baseTag) : "";
  }
  function selectMedia(item: { type: string }) {
    uiStore.setBigPicture(false);
    uiStore.currentView = item.type === "anime" ? "anime" : item.type === "novel" ? "novel" : "comic";
  }

  function onWheel(event: WheelEvent) {
    if (showDetail || showSearch || bpTab !== "game" || filteredGames.length === 0) return;
    if (Math.abs(event.deltaY) < 8 && Math.abs(event.deltaX) < 8) return;
    event.preventDefault();
    const time = performance.now();
    if (time < wheelLockUntil) return;
    wheelLockUntil = time + (prefersReducedMotion ? 120 : 340);
    const delta = Math.abs(event.deltaX) > Math.abs(event.deltaY) ? event.deltaX : event.deltaY;
    move(delta > 0 ? 1 : -1);
    setZone("wheel");
  }

  function onGlobalKeydown(event: KeyboardEvent) {
    if (showDetail || showSearch) return;
    if (event.target instanceof HTMLInputElement || event.target instanceof HTMLTextAreaElement || event.target instanceof HTMLSelectElement) return;
    if (event.key === "/") { event.preventDefault(); openSearch(); return; }
    if (event.key === "q" || event.key === "Q") { event.preventDefault(); cycleTab(-1); return; }
    if (event.key === "e" || event.key === "E") { event.preventDefault(); cycleTab(1); return; }
    if (activeZone === "top-nav") {
      switch (event.key) {
        case "ArrowLeft": event.preventDefault(); moveTop(-1); break;
        case "ArrowRight": event.preventDefault(); moveTop(1); break;
        case "ArrowDown": event.preventDefault(); enterContent(); break;
        case "Enter": case " ": event.preventDefault(); activateTop(); break;
        case "Escape": case "b": case "B": event.preventDefault(); exitBigPicture(); break;
      }
      return;
    }
    if (bpTab === "game") {
      if (event.key === "f" || event.key === "F") { event.preventDefault(); toggleFilter(); }
      if (event.key === "y" || event.key === "Y") { event.preventDefault(); openDetail(); }
      if (event.key === "i" || event.key === "I") { event.preventDefault(); openImport(); }
    }
  }

  $effect(() => { if (focusIdx >= filteredGames.length) focusIdx = Math.max(0, filteredGames.length - 1); });
  $effect(() => { if (focusGame && gameStore.selectedGame?.id !== focusGame.id) gameStore.selectGame(focusGame.id); });
  $effect(() => { const zone = activeZone; if (!showDetail && !showSearch) getDefaultGamepadFocusRuntime()?.setActiveZone(zone); });
  $effect(() => {
    const next = backgroundArt;
    if (!next || next === bgCurrent) return;
    if (bgTimer) { clearTimeout(bgTimer); bgTimer = null; }
    if (prefersReducedMotion) { bgCurrent = next; bgPrevious = null; bgFading = false; return; }
    bgPrevious = bgCurrent; bgCurrent = next; bgFading = true;
    bgTimer = setTimeout(() => { bgPrevious = null; bgFading = false; bgTimer = null; }, 720);
  });
  $effect(() => {
    const url = paletteSourceUrl;
    if (!url || adaptiveChromaPaletteCache.get(url)) return;
    let cancelled = false;
    void loadAdaptiveChromaPalette(url)
      .then((palette) => {
        if (!cancelled && palette.source === "media") extractedPalette = { url, palette };
      })
      .catch(() => {
        // Cross-origin, offline, or non-browser environments retain curated SCENE_PALETTES.
      });
    return () => { cancelled = true; };
  });

  onMount(() => {
    const timer = setInterval(() => (now = new Date()), 30_000);
    // 大屏状态记忆：恢复上次所在展厅与选中位置（进入时始终落在转盘/媒体区）
    const memory = readBpMemory();
    if (memory.tab === "media") {
      bpTab = "media";
      topFocusIdx = 1;
      // 媒体展廊下标空间与游戏转盘不同：进入媒体区一律从首项恢复，避免越界
      focusIdx = 0;
      void animeStore.loadRecommendations();
    } else if (memory.focusIdx !== undefined) {
      focusIdx = memory.focusIdx;
    }
    if (memory.filterMode) filterMode = memory.filterMode; else if (memory.filterAll !== undefined) filterMode = memory.filterAll ? "all" : "local";
    $effect(() => { writeBpMemory(); });
    const motionQuery = window.matchMedia("(prefers-reduced-motion: reduce)");
    const syncMotion = () => {
      prefersReducedMotion = motionQuery.matches || document.documentElement.dataset.motion === "reduce";
      if (prefersReducedMotion) { bgPrevious = null; bgFading = false; }
    };
    syncMotion();
    motionQuery.addEventListener("change", syncMotion);
    topScope = attachGamepad({
      left: () => moveTop(-1), right: () => moveTop(1), down: () => enterContent(),
      launch: () => activateTop(), activate: () => activateTop(), start: () => activateTop(), back: () => exitBigPicture(),
      pageLeft: () => cycleTab(-1), pageRight: () => cycleTab(1),
      filter: () => { if (bpTab === "game") toggleFilter(); },
    }, { id: "big-picture-top-nav", zone: "top-nav", priority: 20 });
    getDefaultGamepadFocusRuntime()?.setActiveZone(activeZone);
    queueMicrotask(() => setZone(activeZone));
    refreshPadLayoutTag();
    const padTimer = setInterval(refreshPadLayoutTag, 1500);
    const onPadChange = () => refreshPadLayoutTag();
    window.addEventListener("gamepadconnected", onPadChange);
    window.addEventListener("gamepaddisconnected", onPadChange);
    const releaseNativePad = subscribeNativeGamepads(onPadChange);
    return () => {
      clearInterval(timer);
      clearInterval(padTimer);
      window.removeEventListener("gamepadconnected", onPadChange);
      window.removeEventListener("gamepaddisconnected", onPadChange);
      releaseNativePad();
      if (bgTimer) clearTimeout(bgTimer);
      motionQuery.removeEventListener("change", syncMotion);
      topScope?.(); topScope = null;
      getDefaultGamepadFocusRuntime()?.setActiveZone(null);
    };
  });
</script>

<svelte:window onkeydown={onGlobalKeydown} />

<section
  class="bp"
  onwheel={onWheel}
  data-active-zone={activeZone}
  data-tab={bpTab}
  data-palette-source={scenePalette.source}
  aria-label="大屏模式"
  style={`--scene-accent:${scenePalette.accent};--bp-scene-accent:${scenePalette.accent};--scene-paper:${scenePalette.paper};--scene-ink:${scenePalette.ink};--scene-on-accent:${scenePalette.onAccent}`}
>
  <BigPictureBackground current={bgCurrent} previous={bgPrevious} fading={bgFading} isCover={!isHeroBg} />
  <div class="bp-layout" aria-hidden="true"></div>

  <header class="bp-top" bind:this={topNavEl}>
    <div class="bp-brand" aria-label="MoePlay 大屏模式">
      <strong class="bp-wordmark">萌游</strong>
    </div>

    <nav class="bp-nav" aria-label="大屏分类">
      <button class:active={bpTab === "game"} data-top-index="0" tabindex={activeZone === "top-nav" && topFocusIdx === 0 ? 0 : -1} aria-current={bpTab === "game" ? "page" : undefined} aria-label="游戏" onclick={() => switchTab("game")} onfocus={() => { topFocusIdx = 0; activeZone = "top-nav"; }}>
        <b>游戏</b>
      </button>
      <span class="bp-nav-dot" aria-hidden="true">·</span>
      <button class:active={bpTab === "media"} data-top-index="1" tabindex={activeZone === "top-nav" && topFocusIdx === 1 ? 0 : -1} aria-current={bpTab === "media" ? "page" : undefined} aria-label="媒体" onclick={() => switchTab("media")} onfocus={() => { topFocusIdx = 1; activeZone = "top-nav"; }}>
        <b>媒体</b>
      </button>
    </nav>

    <div class="bp-tools">
      <button data-top-index="2" tabindex={activeZone === "top-nav" && topFocusIdx === 2 ? 0 : -1} onclick={openSearch} onfocus={() => { topFocusIdx = 2; activeZone = "top-nav"; }} aria-label="搜索游戏"><Icon name="search" size={17} /></button>
      <div class="bp-time" aria-label="当前时间"><strong>{clock}</strong></div>
      <button data-top-index="3" tabindex={activeZone === "top-nav" && topFocusIdx === 3 ? 0 : -1} onclick={exitBigPicture} onfocus={() => { topFocusIdx = 3; activeZone = "top-nav"; }} aria-label="退出大屏"><Icon name="shrink" size={17} /></button>
      <button data-top-index="4" tabindex={activeZone === "top-nav" && topFocusIdx === 4 ? 0 : -1} onclick={openSettings} onfocus={() => { topFocusIdx = 4; activeZone = "top-nav"; }} aria-label="设置"><Icon name="gear" size={17} /></button>
    </div>
  </header>

  {#if bpTab === "game"}
    <main class="bp-game-view">
      {#if focusGame}
        <BigPictureHero game={focusGame} {weekHours} active={activeZone === "hero" && !showDetail && !showSearch} onLaunch={launchFocus} onFavorite={toggleFav} onDetail={openDetail} onMoveToWheel={() => setZone("wheel")} onMoveToTop={() => setZone("top-nav")} onTabPrevious={() => cycleTab(-1)} onTabNext={() => cycleTab(1)} onToggleFilter={toggleFilter} />
      {/if}
      <BigPictureWheel games={filteredGames} {focusIdx} {filterMode} {prefersReducedMotion} active={activeZone === "wheel" && !showDetail && !showSearch} onSelect={setFocus} onActivate={(index) => { setFocus(index); openDetail(); }} onLaunch={(index) => { setFocus(index); void launchFocus(); }} onFavorite={(index) => { setFocus(index); void toggleFav(); }} onMoveToHero={() => setZone("hero")} onMoveToTop={() => setZone("top-nav")} onBack={back} onTabPrevious={() => cycleTab(-1)} onTabNext={() => cycleTab(1)} onToggleFilter={toggleFilter} onOpenImport={openImport} />
    </main>
    <footer class="bp-hints" aria-label="手柄快捷操作">
      <span><b>方向</b>切换</span><span><b>{glyph("launch")}</b>启动</span><span><b>{glyph("activate")}</b>档案</span><span><b>{glyph("favorite")}</b>收藏</span><span><b>{glyph("pageLeft")}/{glyph("pageRight")}</b>展厅</span><span><b>{glyph("filter")}</b>{filterMode === "all" ? "全部" : filterMode === "local" ? "已装" : "最近"}</span><span><b>{glyph("back")}</b>菜单</span><span class="bp-pos">{filteredGames.length ? String(focusIdx + 1).padStart(2,"0") : "00"} / {String(filteredGames.length).padStart(2,"0")}{#if padLayoutTag}<em>{padLayoutTag}</em>{/if}</span>
    </footer>
  {:else}
    <main class="bp-media-view"><BigPictureMediaTab active={activeZone === "media" && !showDetail && !showSearch} onSelectMedia={selectMedia} onMoveToTop={() => setZone("top-nav")} onBack={back} onTabPrevious={() => cycleTab(-1)} onTabNext={() => cycleTab(1)} /></main>
    <footer class="bp-hints" aria-label="手柄快捷操作"><span><b>{glyph("launch")}</b>打开</span><span><b>方向</b>浏览</span><span><b>{glyph("pageLeft")}/{glyph("pageRight")}</b>展厅</span><span><b>{glyph("back")}</b>返回</span>{#if padLayoutTag}<span class="bp-pos"><em>{padLayoutTag}</em></span>{/if}</footer>
  {/if}

  {#if showDetail && focusGame}<BigPictureDetail game={focusGame} onClose={closeDetail} returnFocus={detailReturnFocus} />{/if}
  <BPSearch bind:open={showSearch} returnFocus={searchReturnFocus} onzonechange={(zone) => { activeZone = zone; }} onclose={closeSearch} onselect={(game) => { switchTab("game", true); setFocus(filteredGames.findIndex((item) => item.id === game.id)); }} />
</section>

<style>
  .bp {
    --bp-safe-x: clamp(28px, 3.2vw, 74px);
    position: relative;
    z-index: 1;
    flex: 1;
    width: 100%;
    height: 100%;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    color: #F2EFE9;
    background: #0B0B0C;
    user-select: none;
    isolation: isolate;
  }

  .bp-layout {
    position: absolute;
    inset: 0;
    z-index: 3;
    pointer-events: none;
  }

  .bp-top {
    position: absolute;
    z-index: 50;
    top: 0;
    left: 0;
    right: 0;
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    min-height: clamp(64px, 7.6vh, 84px);
    padding: max(10px, env(safe-area-inset-top)) var(--bp-safe-x) 0;
    background: linear-gradient(180deg, rgba(10, 10, 12, 0.52) 0%, rgba(10, 10, 12, 0.14) 55%, transparent 100%);
  }

  .bp-brand {
    display: flex;
    align-items: center;
  }

  .bp-wordmark {
    color: #F2EFE9;
    font-family: "Shippori Mincho", "Noto Serif SC", "Songti SC", "STSong", Georgia, serif;
    font-weight: 500;
    font-size: clamp(19px, 1.35vw, 24px);
    letter-spacing: 0.14em;
  }

  .bp-nav {
    display: flex;
    align-items: center;
    gap: clamp(16px, 1.8vw, 28px);
  }

  .bp-nav-dot {
    color: rgba(242, 239, 233, 0.28);
    font-size: 13px;
    line-height: 1;
    pointer-events: none;
  }

  .bp-nav button {
    position: relative;
    padding: 8px 0;
    border: 0;
    color: rgba(242, 239, 233, 0.52);
    background: transparent;
    cursor: pointer;
    transition: color 180ms ease;
  }

  .bp-nav button::after {
    content: "";
    position: absolute;
    left: 50%;
    bottom: 2px;
    width: 18px;
    height: 1px;
    background: #F4F1EA;
    transform: translateX(-50%) scaleX(0);
    transition: transform 220ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .bp-nav button.active {
    color: #F4F1EA;
  }

  .bp-nav button.active::after {
    transform: translateX(-50%) scaleX(1);
  }

  .bp-nav button:hover {
    color: rgba(242, 239, 233, 0.88);
  }

  .bp-nav b {
    font: 400 clamp(13px, 0.9vw, 15px)/1 var(--font-ui);
    letter-spacing: 0.14em;
  }

  .bp-nav button.active b {
    font-weight: 500;
  }

  .bp-nav button:focus-visible,
  .bp-tools button:focus-visible {
    outline: 1.5px solid #F4F1EA;
    outline-offset: 5px;
    border-radius: 2px;
  }

  .bp-tools {
    justify-self: end;
    display: flex;
    align-items: center;
    gap: clamp(10px, 1vw, 16px);
  }

  .bp-tools button {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    padding: 0;
    border: 0;
    border-radius: 2px;
    color: rgba(242, 239, 233, 0.68);
    background: transparent;
    cursor: pointer;
    transition: color 180ms ease;
  }

  .bp-tools button:hover {
    color: #F4F1EA;
  }

  .bp-time {
    display: flex;
    align-items: center;
    padding: 0 4px;
  }

  .bp-time strong {
    color: rgba(242, 239, 233, 0.72);
    font: 400 clamp(13px, 0.86vw, 15px)/1 var(--font-ui);
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.06em;
  }

  .bp-game-view,
  .bp-media-view {
    position: absolute;
    inset: 0;
    z-index: 10;
    overflow: hidden;
  }

  .bp-hints {
    position: absolute;
    z-index: 60;
    left: var(--bp-safe-x);
    right: var(--bp-safe-x);
    bottom: max(12px, env(safe-area-inset-bottom));
    display: flex;
    align-items: center;
    gap: clamp(16px, 1.8vw, 28px);
    min-height: 36px;
    padding: 8px 0 2px;
    border-top: 1px solid rgba(242, 239, 233, 0.1);
    color: rgba(242, 239, 233, 0.44);
    font: 400 clamp(11px, 0.72vw, 12px)/1.2 var(--font-ui);
    letter-spacing: 0.05em;
    white-space: nowrap;
  }

  .bp-hints span {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .bp-hints b {
    color: rgba(242, 239, 233, 0.78);
    font: 500 clamp(11px, 0.72vw, 12px)/1.2 var(--font-ui);
    letter-spacing: 0.04em;
  }

  .bp-pos {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 12px;
    color: rgba(242, 239, 233, 0.56);
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.08em;
  }

  .bp-pos em {
    color: rgba(242, 239, 233, 0.38);
    font-style: normal;
    font-size: clamp(10px, 0.68vw, 11px);
    letter-spacing: 0.06em;
  }

  :global(:root[data-input-mode="gamepad"] section.bp :where(button, a, input, select, textarea, [tabindex]):focus-visible) {
    outline: 1.5px solid #F4F1EA !important;
    outline-offset: 4px;
    box-shadow: none !important;
  }

  @media (max-width: 1180px) {
    .bp-top { grid-template-columns: auto 1fr auto; }
    .bp-nav { justify-self: center; }
    .bp-hints span:nth-child(n+6) { display: none; }
  }

  @media (max-width: 850px) {
    .bp-time { display: none; }
    .bp-nav { gap: 14px; }
  }

  @media (max-height: 760px) {
    .bp-top { min-height: 58px; padding-top: 8px; }
    .bp-hints { bottom: 8px; min-height: 32px; }
    .bp-hints span:nth-child(5) { display: none; }
  }

  @media (min-width: 2800px) {
    .bp { --bp-safe-x: clamp(70px, 4vw, 150px); }
  }

  @media (prefers-reduced-motion: reduce) {
    .bp-nav button,
    .bp-nav button::after,
    .bp-tools button { transition: none; }
  }

  :global([data-motion="reduce"]) .bp-nav button,
  :global([data-motion="reduce"]) .bp-nav button::after,
  :global([data-motion="reduce"]) .bp-tools button { transition: none; }

  /* ── 掌机适配 ── */
  :global(:root[data-handheld="true"]) .bp { --bp-safe-x: clamp(18px, 2.4vw, 44px); }
  :global(:root[data-handheld="true"]) .bp-wordmark { font-size: clamp(20px, 1.5vw, 26px); }
  :global(:root[data-handheld="true"]) .bp-nav b { font-size: clamp(14px, 1.1vw, 18px); }
  :global(:root[data-handheld="true"]) .bp-time strong { font-size: clamp(15px, 1.1vw, 18px); }
  :global(:root[data-handheld="true"]) .bp-tools button { width: 42px; height: 42px; }
  :global(:root[data-handheld="true"]) .bp-hints { font-size: clamp(12px, 0.9vw, 14px); min-height: 40px; }
  :global(:root[data-handheld="true"]) .bp-hints b { font-size: clamp(12px, 0.9vw, 14px); }
</style>
