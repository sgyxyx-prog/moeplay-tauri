<script lang="ts">
  import { onMount, tick, type Snippet } from "svelte";
  import { uiStore } from "../../stores/ui.svelte";
  import { gameStore } from "../../stores/games.svelte";
  import { closeOverlay, closeTopOverlay, navigateTo, openOverlay, routerStore } from "../../stores/router.svelte";
  import { getViewLabel } from "../../nav";
  import { attachGamepad } from "../../components/switch/useGamepad.svelte";
  import { moveGamepadFocus, activateGamepadFocus } from "../../actions/a11y/domGamepadNavigation";
  import { adjustFocusedGamepadControl } from "../../actions/a11y/gamepadSemantics";
  import {
    formatGamepadBattery,
    getCombinedGamepads,
    subscribeNativeGamepads,
    type NativeGamepadSnapshot,
  } from "../../actions/a11y/nativeGamepad";
  import { gamepadGlyphFor, type GamepadAction } from "../../platform/gamepadRemap";
  import { resolveConnectedPadLayouts, type GamepadLayout } from "../../platform/gamepadLayout";
  import { Drawer } from "../../components/ui-v2";
  import { displayProfile, displayMetrics, keyboardInset } from "./profile.svelte";
  import { observeHandheldLayout, observeSessionSuspension } from "./layout";
  import { handheldSession, type HandheldTab } from "./session.svelte";
  import { handheldContentStore } from "./content.svelte";
  import type { ContentKind, HandheldContentItem } from "./types";
  import { showSystemKeyboard, hideSystemKeyboard, getSystemKeyboardState, onSystemKeyboardState, openKeyboardSettings, type WindowsKeyboardState } from "./native";
  import VirtualList from "./VirtualList.svelte";
  import Discovery from "./Discovery.svelte";
  import { discoverySearch } from "./search.svelte";
  import { catalogStore, memberOf } from "./catalog.svelte";
  import EditorialContinue from "./EditorialContinue.svelte";
  import AlbumView from "./AlbumView.svelte";
  import ActionWheel from "./ActionWheel.svelte";
  import { rankPaletteEntries } from "../palette/matcher";
  import { loadAdaptiveChromaPalette } from "../media-workspace/chroma/imagePalette";
  import Icon from "../../components/Icon.svelte";
  import WorkFallback from "./WorkFallback.svelte";

  let { children, taskActiveCount = 0, taskFailedCount = 0 }: { children: Snippet; taskActiveCount?: number; taskFailedCount?: number } = $props();
  const tabs: { id: HandheldTab; label: string }[] = [{ id: "continue", label: "继续" }, { id: "library", label: "藏馆" }, { id: "discover", label: "发现" }, { id: "mine", label: "我的" }];
  const kinds: { id: ContentKind | "all"; label: string }[] = [{ id: "all", label: "全部" }, { id: "game", label: "游戏" }, { id: "anime", label: "番剧" }, { id: "comic", label: "漫画" }, { id: "novel", label: "小说" }];
  const labels = { game: "游戏", anime: "番剧", comic: "漫画", novel: "小说" };
  let root: HTMLElement;
  let list = $state<VirtualList<HandheldContentItem>>();
  let panelRoot = $state<HTMLElement>();
  let wheelRoot = $state<HTMLElement>();
  let wheelIndex = $state(0);
  let searchInput = $state<HTMLInputElement>();
  let lastTextInput: HTMLInputElement | HTMLTextAreaElement | null = null;
  let size = $state({ width: 1280, height: 800 });
  let panel = $state<"content" | "quick" | "search" | "wheel" | "album-picker" | null>(null);
  let panelItem = $state<HandheldContentItem | null>(null);
  let albumFocusedItem = $state<HandheldContentItem | null>(null);
  let accentColor = $state("#7362cb");
  let failedImages = $state<string[]>([]);
  let searchText = $state("");
  let searchKind = $state<ContentKind | "all">("anime");
  let composing = $state(false);
  let searchRequest = $state(discoverySearch.request);
  let keyboardMessage = $state("");
  let keyboardState = $state<WindowsKeyboardState | null>(null);
  let layout = $state<GamepadLayout>("xbox");
  let padBattery = $state("");
  let now = $state(new Date());
  const clockLabel = $derived(now.toLocaleTimeString("zh-CN", { hour: "2-digit", minute: "2-digit", hour12: false }));
  const totalFavorites = $derived(handheldContentStore.library.filter(item => item.favorite).length);
  const totalGamesCount = $derived(handheldContentStore.library.filter(item => item.kind === "game").length);
  const totalPlayHours = $derived.by(() => {
    const secs = handheldContentStore.library.reduce((sum, item) => sum + (item.metadata?.totalSeconds ?? 0), 0);
    return Math.round((secs / 3600) * 10) / 10;
  });
  const tab = $derived(handheldSession.tab);
  const snapshot = $derived(handheldSession.current);
  const browse = $derived(uiStore.currentView === "home");
  const metrics = $derived(displayMetrics(size.width, displayProfile.profile.comfort));
  const cardWidth = $derived(Math.max(156, (displayProfile.profile.density === "compact" ? 150 : 180) * Math.max(.7, size.width / 1280) * displayProfile.profile.comfort / 100));
  const galleryColumns = $derived(Math.max(2, Math.floor((size.width - 4 * metrics.gap + 12) / (cardWidth + 12))));
  const galleryRowHeight = $derived(Math.round(cardWidth * 1.07 + 70));
  const inset = $derived(keyboardState?.visible ? keyboardInset(size, keyboardState.occluded, keyboardState.clientWidth) : 0);
  const rows = $derived.by(() => {
    let items = tab === "continue" ? handheldContentStore.continueItems : handheldContentStore.library;
    if (snapshot.kind !== "all") items = items.filter(item => item.kind === snapshot.kind);
    if (snapshot.filter === "favorites") items = items.filter(item => item.favorite);
    if (snapshot.filter === "local") items = items.filter(item => item.installed);
    if (snapshot.query) items = items.filter(item => item.title.toLocaleLowerCase().includes(snapshot.query.toLocaleLowerCase()));
    return [...items].sort(snapshot.sort === "title" ? (a, b) => a.title.localeCompare(b.title, "zh-CN") : (a, b) => b.updatedAt - a.updatedAt || a.id.localeCompare(b.id));
  });
  const visibleColumns = $derived(rows.length === 1 ? 1 : Math.min(galleryColumns, rows.length));
  const visibleRowHeight = $derived(rows.length <= 4 ? Math.max(360, Math.min(540, Math.round(size.height * .48)))
    : Math.max(350, Math.round(cardWidth * 1.48)));
  const selected = $derived(rows.find(item => item.id === snapshot.selectedId) ?? rows[0] ?? null);
  const featured = $derived(panelItem ? handheldContentStore.library.find(item => item.id === panelItem?.id) ?? panelItem : tab === "library" && snapshot.libraryView === "albums" ? albumFocusedItem : selected);
  const accentSource = $derived(tab === "library" && snapshot.libraryView === "albums" && snapshot.albumId
    ? catalogStore.albums.find(album => album.id === snapshot.albumId)?.cover
    : featured?.hero?.src ?? featured?.cover?.src);
  $effect(() => {
    const source = accentSource;
    let current = true;
    accentColor = "#ffffff";
    if (source) void loadAdaptiveChromaPalette(source).then(palette => {
      if (current && palette.source === "media") accentColor = `rgb(${palette.accent.r},${palette.accent.g},${palette.accent.b})`;
    }).catch(() => {});
    return () => { current = false; };
  });
  const primary = $derived(featured?.actions.find(action => action.id === "launch" || action.id === "open"));
  const currentAction = $derived(browse && (tab === "continue" || tab === "library") && featured ? featured.primaryLabel : "确认");
  function imageFailed(src: string) { if (!failedImages.includes(src)) failedImages = [...failedImages, src]; }
  const localSearch = $derived.by(() => searchText.trim() ? rankPaletteEntries(searchText, [
    ...handheldContentStore.library.map(item => ({ id: item.id, label: item.title, hint: `${labels[item.kind]} · ${item.progressLabel}`, item, albumId: null as string | null })),
    ...catalogStore.albums.map(album => ({ id: `album:${album.id}`, label: album.title, hint: `专题 · ${album.members.length} 部作品`, item: null as HandheldContentItem | null, albumId: album.id })),
  ]).slice(0, 8) : []);
  const panelId = (p: string) => `windows-handheld-${p}`;
  const glyph = (action: GamepadAction) => gamepadGlyphFor(action, layout);
  function select(item: HandheldContentItem) { handheldSession.patch({ selectedId: item.id, focusKey: item.id }); }
  function openAlbum(id: string) { switchTab("library"); albumFocusedItem = null; handheldSession.patch({ libraryView: "albums", albumId: id }); }
  async function addToAlbum(albumId: string) {
    if (!featured) return;
    try { await catalogStore.addMember(albumId, memberOf(featured)); dismissPanel(); }
    catch (error) { uiStore.notify(String(error), "error"); }
  }
  function searchFor(title: string, kind: ContentKind | "book") {
    showPanel("search"); searchText = title; searchKind = kind === "book" ? "all" : kind;
  }
  const wheelEntries = $derived.by(() => {
    if (!featured) return [];
    const item = featured;
    const entries = [
      { id: "resume", label: item.primaryLabel, enabled: Boolean(primary?.enabled), pending: Boolean(primary?.pending), run: () => void handheldContentStore.activate(item) },
      { id: "details", label: "章节与详情", enabled: true, run: () => void handheldContentStore.openDetails(item) },
      { id: "album", label: "加入专题", enabled: true, run: () => showPanel("album-picker") },
      { id: "related", label: "查看关联", enabled: true, run: () => {
        const album = catalogStore.albums.find(entry => entry.members.some(member => member.contentId === item.id));
        if (album) openAlbum(album.id); else showPanel("album-picker");
      } },
      { id: "search", label: "查找来源", enabled: true, run: () => searchFor(item.title, item.kind) },
    ];
    const favorite = item.actions.find(action => action.id === "toggle-favorite");
    if (favorite) entries.push({ id: "favorite", label: favorite.label, enabled: favorite.enabled, pending: false, run: () => void favorite.run() });
    return entries.slice(0, 6);
  });
  function runWheel(entry: { run: () => void | Promise<void> }) {
    dismissPanel();
    void entry.run();
  }
  function openSearchResult(result: { item: HandheldContentItem | null; albumId: string | null }) {
    dismissPanel();
    if (result.albumId) openAlbum(result.albumId);
    else if (result.item) { select(result.item); void handheldContentStore.activate(result.item); }
  }
  function focusPrimaryContent() {
    if (!root || panel || !browse) return;
    if (tab === "continue") {
      const target = root.querySelector<HTMLElement>(".stage-actions .primary:not([disabled]), .recent-card.selected, .recent-card");
      target?.focus({ preventScroll: true });
    } else if (tab === "library" && snapshot.libraryView === "all") {
      if (handheldSession.current.selectedId) {
        void list?.focusItem(handheldSession.current.selectedId);
      } else {
        root.querySelector<HTMLElement>(".content-row")?.focus({ preventScroll: true });
      }
    }
  }
  function switchTab(next: HandheldTab) {
    if (panel) dismissPanel();
    handheldSession.select(next);
    if (!browse) navigateTo("home", { focus: "none" });
    void tick().then(() => focusPrimaryContent());
  }
  function cycleTab(delta: number) { const index = tabs.findIndex(t => t.id === tab); switchTab(tabs[(index + delta + tabs.length) % tabs.length].id); }
  function cycleKind(delta: number) { const index = kinds.findIndex(k => k.id === snapshot.kind); handheldSession.patch({ kind: kinds[(index + delta + kinds.length) % kinds.length].id, scrollOffset: 0 }); }
  function back() {
    if (routerStore.topOverlay) { closeTopOverlay(); return; }
    if (!browse) { navigateTo("home", { focus: "none" }); void restoreSelection(); }
    else if (tab === "library" && snapshot.libraryView === "albums" && snapshot.albumId) handheldSession.patch({ albumId: null, albumMemberId: null });
  }
  async function restoreSelection() { await tick(); if (snapshot.selectedId) await list?.focusItem(snapshot.selectedId); }
  function dismissPanel() {
    if (!panel) return;
    const old = panel;
    panel = null;
    panelItem = null;
    closeOverlay(panelId(old));
    if (old === "search") void hideSystemKeyboard();
    void restoreSelection();
  }
  function showPanel(next: "content" | "quick" | "search" | "wheel" | "album-picker") {
    if (panel) dismissPanel();
    list?.cancelFocus();
    panelItem = next === "content" || next === "wheel" || next === "album-picker" ? tab === "library" && snapshot.libraryView === "albums" ? albumFocusedItem : selected : null;
    if (next === "search") { searchText = tab === "discover" ? snapshot.query : ""; searchKind = snapshot.kind === "all" ? selected?.kind ?? "anime" : snapshot.kind; }
    panel = next;
    if (next === "wheel") wheelIndex = 0;
    openOverlay({ id: panelId(next), kind: next === "search" ? "search" : "drawer", returnFocusKey: snapshot.selectedId }, dismissPanel);
  }
  async function keyboard() {
    const input = panel === "search" ? searchInput : lastTextInput?.isConnected ? lastTextInput : null;
    if (!input) { showPanel("search"); await tick(); searchInput?.focus({ preventScroll: true }); }
    else input.focus({ preventScroll: true });
    const result = await showSystemKeyboard();
    keyboardMessage = result.status === "requested" ? "已请求系统键盘；请在输入框中输入。" : result.reason || "系统键盘暂不可用，可打开 Windows 键盘设置。";
  }
  function submitSearch() {
    if (composing || !searchText.trim()) return;
    const text = searchText.trim();
    const kind = searchKind;
    dismissPanel();
    switchTab("discover");
    handheldSession.patch({ query: text, kind });
    searchRequest++;
  }
  function runQuickSearch(keyword: string, nextKind: ContentKind | "all") {
    switchTab("discover");
    handheldSession.patch({ query: keyword, kind: nextKind });
    searchRequest++;
  }
  function exitToDesktop() {
    if (panel) dismissPanel();
    displayProfile.update({ mode: "desktop" });
  }
  function triggerUpdateCheck() {
    window.dispatchEvent(new CustomEvent("moeplay:open-update-dialog"));
  }
  async function runPrimary() {
    if (!featured || !primary?.enabled) return;
    const action = primary;
    if (panel) dismissPanel();
    await action.run();
  }
  function move(direction: "up" | "down" | "left" | "right") {
    if (panel === "wheel") { if (wheelEntries.length) wheelIndex = (wheelIndex + (direction === "right" || direction === "down" ? 1 : -1) + wheelEntries.length) % wheelEntries.length; return; }
    if (adjustFocusedGamepadControl(direction)) return;
    const scope = panelRoot && panel ? panelRoot : root;
    const active = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const virtualRequest = { direction, handled: false };
    active?.dispatchEvent(new CustomEvent("moeplay:virtual-navigate", { bubbles: true, detail: virtualRequest }));
    if (virtualRequest.handled) return;
    if (!panel && browse && tab === "library" && snapshot.libraryView === "all" && active?.closest("[data-virtual-item-id]") && (direction === "down" || direction === "up")) {
      const index = rows.findIndex(item => item.id === snapshot.selectedId);
      const next = rows[Math.max(0, Math.min(rows.length - 1, index + (direction === "down" ? 1 : -1)))];
      if (next) { select(next); void list?.focusItem(next.id); }
      return;
    }
    moveGamepadFocus(direction, { root: scope });
  }
  function activate() {
    if (panel === "wheel") { const entry = wheelEntries[wheelIndex]; if (entry?.enabled && !entry.pending) runWheel(entry); return; }
    const active = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    if (!panel && browse && active?.closest("[data-virtual-item-id]") && (tab === "continue" || tab === "library" && snapshot.libraryView === "all")) { void runPrimary(); return; }
    activateGamepadFocus({ root: panel && panelRoot ? panelRoot : root });
  }
  let shellScope: ReturnType<typeof attachGamepad> | undefined;
  let panelScope: ReturnType<typeof attachGamepad> | undefined;
  $effect(() => { shellScope?.setEnabled(true); panelScope?.setEnabled(panel !== null && routerStore.topOverlay?.id === panelId(panel)); });
  onMount(() => {
    const releaseLayout = observeHandheldLayout(root, value => { size = value; });
    const releaseSession = observeSessionSuspension();
    const releaseContent = handheldContentStore.start();
    const clockTimer = window.setInterval(() => { now = new Date(); }, 30_000);
    void catalogStore.load().catch(error => uiStore.notify(`专题读取失败：${String(error)}`, "error"));
    const rememberInput = (event: FocusEvent) => { if (event.target instanceof HTMLInputElement || event.target instanceof HTMLTextAreaElement) lastTextInput = event.target; };
    root.addEventListener("focusin", rememberInput);
    const refreshLayout = () => {
      const combined = getCombinedGamepads();
      const pads = combined.map(pad => ({ id: pad.id ?? "", index: typeof pad.index === "number" ? pad.index : 0, connected: pad.connected !== false }));
      layout = resolveConnectedPadLayouts(pads)[0]?.layout ?? "xbox";
      const batteryRaw = (combined[0] as Partial<NativeGamepadSnapshot> | undefined)?.batteryLevel;
      padBattery = formatGamepadBattery(batteryRaw);
    };
    const onGuidePressed = () => {
      if (panel === "quick") dismissPanel();
      else showPanel("quick");
    };
    refreshLayout();
    window.addEventListener("gamepadconnected", refreshLayout);
    window.addEventListener("gamepaddisconnected", refreshLayout);
    window.addEventListener("moeplay:guide-pressed", onGuidePressed);
    const releaseNativePadLayout = subscribeNativeGamepads(refreshLayout);
    const initialFocusTimer = window.setTimeout(() => {
      if (!document.activeElement || document.activeElement === document.body) {
        focusPrimaryContent();
      }
    }, 120);
    let disposed = false;
    let releaseKeyboard = () => {};
    void onSystemKeyboardState(value => { keyboardState = value; }).then(async release => { if (disposed) { release(); return; } releaseKeyboard = release; const state = await getSystemKeyboardState(); if (!disposed) keyboardState = state; }).catch(() => {});
    const directions = { up: () => move("up"), down: () => move("down"), left: () => move("left"), right: () => move("right") };
    shellScope = attachGamepad({ ...directions, launch: activate, back, favorite: () => { if (browse && (tab === "continue" || tab === "library") && featured) showPanel("wheel"); }, activate: () => showPanel("search"), pageLeft: () => cycleTab(-1), pageRight: () => cycleTab(1), categoryLeft: () => cycleKind(-1), categoryRight: () => cycleKind(1), start: () => showPanel("quick") }, { id: "windows-handheld-shell", priority: 40, enabled: true });
    panelScope = attachGamepad({ ...directions, launch: activate, back, start: back }, { id: "windows-handheld-panel", priority: 200, overlay: true, enabled: false });
    return () => {
      disposed = true; window.clearInterval(clockTimer); window.clearTimeout(initialFocusTimer); releaseLayout(); releaseSession(); releaseContent(); releaseKeyboard(); shellScope?.(); panelScope?.();
      root.removeEventListener("focusin", rememberInput);
      window.removeEventListener("gamepadconnected", refreshLayout); window.removeEventListener("gamepaddisconnected", refreshLayout);
      window.removeEventListener("moeplay:guide-pressed", onGuidePressed);
      releaseNativePadLayout();
      if (panel) closeOverlay(panelId(panel));
    };
  });
</script>

<div bind:this={root} class="handheld-shell" class:compact={metrics.compact} class:light={displayProfile.profile.lightEffects} data-testid="windows-handheld-shell" style={`--hh-body:${metrics.body}px;--hh-aux:${metrics.auxiliary}px;--hh-target:${metrics.target}px;--hh-gap:${metrics.gap}px;--hh-keyboard:${inset}px;--hh-accent:${accentColor}`}>
  <header class="header">
    <span class="brand">萌游</span>
    <nav aria-label="掌机主栏目">
      <kbd class="nav-shoulder" aria-hidden="true">{glyph("pageLeft")}</kbd>
      {#each tabs as item}<button class:active={tab === item.id && browse} aria-current={tab === item.id && browse ? "page" : undefined} onclick={() => switchTab(item.id)}>{item.label}</button>{/each}
      <kbd class="nav-shoulder" aria-hidden="true">{glyph("pageRight")}</kbd>
    </nav>
    {#if padBattery}<span class="header-battery" title={`手柄电量：${padBattery}`} aria-label={`手柄电量：${padBattery}`}><Icon name="gamepad" size={14} />{padBattery}</span>{/if}
    <span class="header-clock" aria-hidden="true">{clockLabel}</span>
    <button class="icon-button" aria-label="搜索内容" onclick={() => showPanel("search")}><Icon name="search" size={19} /></button>
    <button class="icon-button" aria-label="快捷面板" onclick={() => showPanel("quick")}><Icon name="settings" size={19} /></button>
    <button class="desktop-exit-btn" aria-label="切回桌面模式" title="切回桌面模式" onclick={exitToDesktop}><Icon name="monitor" size={17} /><span>桌面</span></button>
  </header>
  <main class="body" class:inner={!browse}>
    {#if !browse}
      <div class="inner-heading"><button onclick={back}>← 返回{tabs.find(t => t.id === tab)?.label}</button><span>{getViewLabel(uiStore.currentView)}</span><button onpointerdown={e => e.preventDefault()} onclick={keyboard}>打开键盘</button></div>
      <div class="route-content">{@render children()}</div>
    {:else if tab === "mine"}
      <div class="system-split">
        <div class="system-menu">
          <div class="menu-group">
            <span class="menu-group-label">内容与库</span>
            <button class="menu-row" onclick={() => { switchTab("library"); handheldSession.patch({ filter: "all", kind: "all" }); }}><Icon name="clock" size={18} /><strong>完整历史与内容库</strong><small>按最近使用排序</small><Icon name="chevronRight" size={16} /></button>
            <button class="menu-row" onclick={() => { switchTab("library"); handheldSession.patch({ filter: "favorites", kind: "all" }); }}><Icon name="heart" size={18} /><strong>收藏</strong><small>已收藏的游戏与媒体</small><Icon name="chevronRight" size={16} /></button>
            <button class="menu-row" onclick={() => void gameStore.importGame()}><Icon name="plus" size={18} /><strong>导入本地游戏</strong><small>选择本机可执行文件</small><Icon name="chevronRight" size={16} /></button>
            <button class="menu-row" onclick={() => navigateTo("steam-import")}><Icon name="steam" size={18} /><strong>平台导入</strong><small>Steam · WeGame · 多平台</small><Icon name="chevronRight" size={16} /></button>
          </div>
          <div class="menu-group">
            <span class="menu-group-label">系统与维护</span>
            {#each [{view:"tasks",label:"任务",sub:`${taskActiveCount} 项进行中 · ${taskFailedCount} 项失败`,icon:"download"},{view:"sources",label:"来源",sub:"搜索、解析与可用状态",icon:"layers"},{view:"downloads",label:"离线与下载",sub:"本机下载任务",icon:"folder"},{view:"backup",label:"游戏存档备份",sub:"现有存档备份与恢复",icon:"save"},{view:"settings",label:"设置与同步",sub:"WebDAV、显示与手柄",icon:"settings"}] as tool}
              <button class="menu-row" onclick={() => navigateTo(tool.view)}><Icon name={tool.icon} size={18} /><strong>{tool.label}</strong><small>{tool.sub}</small><Icon name="chevronRight" size={16} /></button>
            {/each}
          </div>
        </div>
        <aside class="system-overview" aria-label="系统概览">
          <h1>我的</h1>
          <div class="overview-metrics">
            <div><strong>{handheldContentStore.library.length}</strong><span>馆藏总数</span></div>
            <div><strong>{totalGamesCount}</strong><span>游戏库</span></div>
            <div><strong>{totalFavorites}</strong><span>已收藏</span></div>
            <div><strong>{totalPlayHours}h</strong><span>总游玩</span></div>
          </div>
          <dl class="overview-meta">
            <div><dt>当前界面</dt><dd>Windows 掌机</dd></div>
            <div><dt>更新渠道</dt><dd>国内直连（自动回退 GitHub）</dd></div>
            <div><dt>运行任务</dt><dd>{taskActiveCount} 进行中 · {taskFailedCount} 失败</dd></div>
          </dl>
          <div class="overview-actions">
            <button class="primary" onclick={exitToDesktop}><Icon name="monitor" size={16} />切回桌面</button>
            <button onclick={triggerUpdateCheck}><Icon name="download" size={16} />检查更新</button>
          </div>
        </aside>
      </div>
    {:else if tab === "continue"}
      <EditorialContinue items={rows} fallbackItems={handheldContentStore.library.slice(0, 8)} {selected} availableWidth={size.width} recentOffset={snapshot.recentScrollOffset} onrecentScroll={offset => handheldSession.patch({ recentScrollOffset: offset })} onselect={select} onopen={item => void handheldContentStore.activate(item)} onmore={() => showPanel("wheel")} onalbum={openAlbum} onlibrary={() => switchTab("library")} onsearch={() => showPanel("search")} onimport={() => void gameStore.importGame()} />
    {:else if tab === "library" && snapshot.libraryView === "albums"}
      {#if !snapshot.albumId}<div class="library-switch"><button onclick={() => handheldSession.patch({ libraryView: "all" })}>全部作品</button><button class="active">我的专题</button></div>{/if}
      <AlbumView items={handheldContentStore.library} activeAlbumId={snapshot.albumId} activeMemberId={snapshot.albumMemberId} compact={size.height < 560} onalbum={id => { albumFocusedItem = null; handheldSession.patch({ albumId: id, albumMemberId: null }); }} onmember={id => handheldSession.patch({ albumMemberId: id })} onselect={item => { albumFocusedItem = item; if (item) select(item); }} onopen={item => void handheldContentStore.activate(item)} onsearch={searchFor} />
    {:else}
      <div class="section-heading" class:short-heading={size.height < 560}>
        <div class="heading-left">
          <h1>{tab === "library" ? "藏馆" : "发现"}</h1>
          {#if tab === "library"}
            <div class="library-switch"><button class="active">全部作品</button><button onclick={() => handheldSession.patch({ libraryView: "albums" })}>我的专题 · {catalogStore.albums.length}</button></div>
          {/if}
        </div>
        <span>{tab === "discover" ? snapshot.query || "" : `${rows.length} 项内容`}</span>
      </div>
      {#if tab === "library"}
        <div class="filters">
          <div class="kind-tabs" aria-label="内容分类">{#each kinds as kind}<button class:active={snapshot.kind === kind.id} aria-pressed={snapshot.kind === kind.id} onclick={() => handheldSession.patch({ kind: kind.id, scrollOffset: 0 })}>{kind.label}</button>{/each}</div>
          <label><span class="sr-only">筛选</span><select aria-label="内容筛选" value={snapshot.filter} onchange={e => handheldSession.patch({ filter: e.currentTarget.value as typeof snapshot.filter })}><option value="all">所有内容</option><option value="favorites">收藏</option><option value="local">本机可用</option></select></label>
          <label><span class="sr-only">排序</span><select aria-label="内容排序" value={snapshot.sort} onchange={e => handheldSession.patch({ sort: e.currentTarget.value as typeof snapshot.sort })}><option value="recent">最近使用</option><option value="title">名称排序</option></select></label>
        </div>
      {/if}
      {#if tab === "discover"}
        <div class="discovery"><Discovery query={snapshot.query} kind={snapshot.kind} request={searchRequest} onsearch={() => showPanel("search")} onquicksearch={runQuickSearch} onnavigate={view => navigateTo(view)} /></div>
      {:else if rows.length}
        <div class="collection" class:dense={displayProfile.profile.density === "compact"} class:single={rows.length === 1}>
          <div class="list-area"><VirtualList bind:this={list} items={rows} itemKey={item => item.id} columns={visibleColumns} estimateSize={visibleRowHeight} focusId={selected?.id} initialScrollOffset={snapshot.scrollOffset} onselect={item => select(item)} onscroll={offset => handheldSession.patch({ scrollOffset: offset })} label="全部作品封面网格">
            {#snippet children(item)}
              <div class="gallery-card" class:selected={selected?.id === item.id}>
                <button class="content-row" class:selected={selected?.id === item.id} data-focus-key={item.id} aria-label={item.title + "，" + item.progressLabel} onclick={() => select(item)} ondblclick={() => void handheldContentStore.activate(item)} onfocus={() => select(item)}>
                  <span class="gallery-art">
                    {#if item.cover?.src && !failedImages.includes(item.cover.src)}<img src={item.cover.src} alt="" loading="lazy" decoding="async" onerror={() => imageFailed(item.cover!.src)} />{:else}<WorkFallback title={item.title} kind={item.kind} />{/if}
                  </span>
                  <span class="row-copy"><strong>{item.title}</strong><span>{item.progressLabel}{item.favorite ? " · 已收藏" : ""}</span></span>
                </button>
              </div>
            {/snippet}
          </VirtualList></div>
        </div>
        {#if selected && rows.length > 1 && size.height >= 640}
          <section class="library-spotlight" aria-label="当前选中作品概览">
            <div class="spotlight-copy">
              <h3>{selected.title}</h3>
              <p class="spotlight-meta">
                {labels[selected.kind]}{#if selected.metadata?.developer} · {selected.metadata.developer}{/if}{#if selected.metadata?.releaseYear} · {selected.metadata.releaseYear}{/if}{#if selected.metadata?.rating && selected.metadata.rating > 0} · {selected.metadata.rating.toFixed(1)} 分{/if} · {selected.progressLabel}{#if selected.metadata?.tags?.length} · {selected.metadata.tags.slice(0, 3).join(" / ")}{/if}
              </p>
            </div>
            <div class="spotlight-actions">
              <button class="primary" disabled={!selected.actions.some(action => (action.id === "open" || action.id === "launch") && action.enabled)} onclick={() => void handheldContentStore.activate(selected)}><Icon name="play" size={15} />{selected.primaryLabel}</button>
              <button onclick={() => void handheldContentStore.openDetails(selected)}>详情</button>
              <button onclick={() => showPanel("wheel")}>操作</button>
            </div>
          </section>
        {/if}
      {:else}
        <div class="empty"><span class="empty-symbol" aria-hidden="true">◈</span><h2>这里还没有内容</h2><p>{snapshot.filter === "local" ? "仅展示已确认在本机可用的内容。" : "游玩、观看或阅读后，可以从这里接着继续。"}</p><div><button class="primary" onclick={() => switchTab("library")}>打开藏馆</button><button onclick={() => void gameStore.importGame()}>导入游戏</button><button onclick={() => showPanel("search")}>搜索内容</button></div></div>
      {/if}
    {/if}
  </main>
  <footer class="hints"><span><kbd>{glyph("launch")}</kbd>{panel ? "确认" : currentAction}</span><span><kbd>{glyph("back")}</kbd>返回</span>{#if browse && featured && (tab === "continue" || tab === "library")}<span><kbd>{glyph("favorite")}</kbd>作品操作</span>{/if}{#if browse}<span><kbd>{glyph("activate")}</kbd>搜索</span><span class="shoulder-hint"><kbd>{glyph("pageLeft")} / {glyph("pageRight")}</kbd>栏目</span>{/if}<button onclick={() => showPanel("quick")}>{taskActiveCount ? taskActiveCount + " 项任务" : "快捷设置"}</button></footer>
  <Drawer open={panel !== null && panel !== "wheel"} title={panel === "search" ? "搜索内容" : panel === "quick" ? "快捷面板" : panel === "album-picker" ? "加入专题" : featured?.title || "内容面板"} onClose={dismissPanel} bind:ref={panelRoot} class="handheld-drawer" initialFocus={panel === "search" ? "input" : "auto"} returnFocus={false}>
    {#if panel === "search"}
      <form onsubmit={e => { e.preventDefault(); submitSearch(); }}><label class="field">作品名称<input bind:this={searchInput} bind:value={searchText} type="search" placeholder="支持中文、日文与英文" autocomplete="off" oncompositionstart={() => composing = true} oncompositionend={() => composing = false} /></label><label class="field">搜索范围<select bind:value={searchKind}>{#each kinds as kind}<option value={kind.id}>{kind.label}</option>{/each}</select></label><div class="panel-actions"><button type="button" onpointerdown={e => e.preventDefault()} onclick={keyboard}>打开键盘</button><button type="submit" class="primary" disabled={!searchText.trim() || composing}>搜索</button></div></form>
      {#if localSearch.length}<div class="local-results"><span>本机作品与专题 · 可直接打开</span>{#each localSearch as result (result.entry.id)}<button onclick={() => openSearchResult(result.entry)}><strong>{result.entry.label}</strong><small>{result.entry.hint}</small></button>{/each}</div>{/if}
      {#if keyboardMessage}<p role="status">{keyboardMessage}</p>{/if}<div class="keyboard-settings"><button onclick={() => openKeyboardSettings("touch")}>触摸键盘设置</button><button onclick={() => openKeyboardSettings("accessibility")}>辅助键盘</button></div>
    {:else if panel === "album-picker"}
      {#if featured}<p>将《{featured.title}》加入个人专题。</p>{/if}<div class="album-picks">{#each catalogStore.albums as album (album.id)}<button onclick={() => void addToAlbum(album.id)}>{album.title}<small>{album.members.length} 部作品</small></button>{/each}</div><button onclick={() => { dismissPanel(); switchTab("library"); handheldSession.patch({ libraryView: "albums", albumId: null }); }}>创建新专题</button>
    {:else if panel === "quick"}
      <div class="quick-controls"><label class="field">显示舒适度 <strong>{displayProfile.profile.comfort}%</strong><input type="range" min="90" max="130" step="5" value={displayProfile.profile.comfort} oninput={e => displayProfile.update({ comfort: Number(e.currentTarget.value) })} /></label><label class="field">内容密度<select value={displayProfile.profile.density} onchange={e => displayProfile.update({ density: e.currentTarget.value as "comfortable" | "compact" })}><option value="comfortable">舒适</option><option value="compact">紧凑</option></select></label><label class="check"><input type="checkbox" checked={displayProfile.profile.lightEffects} onchange={e => displayProfile.update({ lightEffects: e.currentTarget.checked })} />轻量效果</label><p>仅调整界面；分辨率变化不会退出掌机模式。</p><div class="quick-links"><button onclick={() => { dismissPanel(); navigateTo("tasks"); }}>查看任务 · {taskActiveCount} 项进行中</button><button onclick={() => { dismissPanel(); displayProfile.update({ mode: "desktop" }); }}>切回原界面</button></div></div>
    {:else if featured}
      <p>{featured.progressLabel}</p><p>{featured.description || featured.subtitle}</p><div class="panel-actions"><button class="primary" disabled={!primary?.enabled} onclick={runPrimary}>{featured.primaryLabel}</button>{#each featured.actions.filter(a => a.id !== "launch" && a.id !== "open") as action}<button disabled={!action.enabled} onclick={() => void action.run()}>{action.label}</button>{/each}<button onclick={() => showPanel("album-picker")}>加入专题</button><button onclick={() => { const item = featured; dismissPanel(); if (item) void handheldContentStore.openDetails(item); }}>详情与章节</button></div><p>选集、线路和阅读偏好在播放或阅读中的内容面板里调整。</p>
    {/if}
  </Drawer>
  {#if panel === "wheel" && featured}<ActionWheel title={featured.title} cover={featured.cover?.src} entries={wheelEntries} activeIndex={wheelIndex} onselect={index => wheelIndex = index} onrun={runWheel} onclose={dismissPanel} compact={metrics.compact || size.height < 640} bind:ref={wheelRoot} />{/if}
</div>

<style>
  /* Authentic PS5 / SteamOS / Nintendo Switch hardware OS styling — zero AI gold-glass tropes. */
  .handheld-shell {
    --hh-muted: rgba(245, 245, 247, 0.5);
    --hh-action: #ffffff;
    --accent: #ffffff;
    --accent-ring: rgba(255, 255, 255, 0.45);
    --bg-void: #0b0b0d;
    width: 100%;
    height: 100%;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    padding-bottom: var(--hh-keyboard);
    box-sizing: border-box;
    font: 500 var(--hh-body)/1.5 var(--font-ui, sans-serif);
    overflow: hidden;
    position: relative;
    background: #0b0b0d;
    color: #f5f5f7;
  }
  .light :global(*) { animation: none !important; }

  button, select, input { font: inherit; }
  button, select { min-height: var(--hh-target); padding: 8px 16px; cursor: pointer; }
  button:disabled { opacity: 0.42; cursor: default; }

  .handheld-shell button,
  .handheld-shell select {
    background: #16161a;
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 6px;
    color: #f5f5f7;
    transition: background 120ms ease, border-color 120ms ease, color 120ms ease;
  }
  .handheld-shell button:hover {
    background: #222228;
    border-color: rgba(255, 255, 255, 0.28);
  }
  .handheld-shell button:focus-visible,
  .handheld-shell select:focus-visible,
  .handheld-shell input:focus-visible {
    outline: 2px solid #ffffff;
    outline-offset: 2px;
  }
  .handheld-shell .primary {
    background: #ffffff;
    border-color: #ffffff;
    color: #0b0b0d;
    font-weight: 660;
  }
  .handheld-shell .primary:hover {
    background: #e5e5ea;
    border-color: #e5e5ea;
  }

  /* Quiet, weightless console top bar (PS5 / SteamOS style) */
  .header {
    position: relative;
    z-index: 10;
    display: flex;
    align-items: center;
    flex-shrink: 0;
    gap: 10px;
    padding: 6px calc(var(--hh-gap) * 1.7);
    background: rgba(11, 11, 13, 0.92);
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
  }
  .brand {
    font-family: "Shippori Mincho", "Noto Serif SC", Georgia, serif;
    font-size: 18px;
    font-weight: 600;
    letter-spacing: 0.08em;
    color: #ffffff;
    white-space: nowrap;
  }
  .header nav {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: center;
    gap: 6px;
  }
  .nav-shoulder {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 26px;
    height: 22px;
    padding: 0 5px;
    margin-inline: 6px;
    border-radius: 4px;
    border: 1px solid rgba(255, 255, 255, 0.14);
    background: rgba(255, 255, 255, 0.04);
    color: rgba(245, 245, 247, 0.44);
    font-family: var(--font-mono, monospace);
    font-size: 10px;
    font-weight: 600;
  }
  .handheld-shell .header nav button {
    position: relative;
    min-height: 40px;
    min-width: 64px;
    padding: 0 14px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: rgba(245, 245, 247, 0.52);
    font-size: 15px;
    font-weight: 560;
  }
  .handheld-shell .header nav button:hover {
    color: #ffffff;
    background: rgba(255, 255, 255, 0.06);
  }
  .handheld-shell .header nav button.active,
  .handheld-shell .header nav button.active:hover {
    color: #ffffff;
    font-weight: 700;
    background: transparent;
  }
  .handheld-shell .header nav button.active::after {
    content: "";
    position: absolute;
    left: 16px;
    right: 16px;
    bottom: 2px;
    height: 2px;
    border-radius: 2px;
    background: #ffffff;
  }
  .header-clock {
    font-family: var(--font-mono, monospace);
    font-size: 13px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    color: rgba(245, 245, 247, 0.6);
    padding-inline: 8px;
    white-space: nowrap;
  }
  .header-battery {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 4px 9px;
    border: 1px solid rgba(121, 230, 167, 0.28);
    border-radius: 999px;
    background: rgba(121, 230, 167, 0.12);
    color: #9ff0bf;
    font-family: var(--font-mono, monospace);
    font-size: 11px;
    font-weight: 600;
    white-space: nowrap;
  }
  .handheld-shell .icon-button {
    display: grid;
    place-items: center;
    padding: 0;
    min-width: var(--hh-target);
    min-height: 40px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: rgba(245, 245, 247, 0.72);
  }
  .handheld-shell .icon-button:hover {
    background: rgba(255, 255, 255, 0.08);
    color: #ffffff;
  }
  .handheld-shell .desktop-exit-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 36px;
    padding: 0 12px;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.08);
    border: 1px solid rgba(255, 255, 255, 0.14);
    color: #f5f5f7;
    font-size: 13px;
    font-weight: 560;
    white-space: nowrap;
  }
  .handheld-shell .desktop-exit-btn:hover {
    background: rgba(255, 255, 255, 0.16);
    border-color: rgba(255, 255, 255, 0.32);
  }

  /* Main content stage */
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    padding: calc(var(--hh-gap) * 1.05) calc(var(--hh-gap) * 1.7);
    gap: calc(var(--hh-gap) * 0.72);
  }
  .body > :global(.album-index),
  .body > :global(.album-detail) {
    flex: 1;
    min-height: 0;
  }
  .inner { padding: 0; gap: 0; }
  .inner-heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 6px 16px;
    font-size: var(--hh-aux);
    flex-shrink: 0;
    background: #111114;
    color: #f5f5f7;
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
  }
  .inner-heading button { font-size: var(--hh-aux); min-height: 36px; padding: 4px 12px; }
  .route-content {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    contain: layout paint;
    isolation: isolate;
    z-index: 1;
  }

  /* Library & Discovery headers */
  .section-heading {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 16px;
    min-height: 40px;
  }
  .heading-left {
    display: flex;
    align-items: baseline;
    gap: 20px;
    min-width: 0;
    flex-wrap: wrap;
  }
  h1 {
    margin: 0;
    font-family: "Shippori Mincho", "Noto Serif SC", Georgia, serif;
    font-size: clamp(24px, 2.2vw, 34px);
    font-weight: 600;
    letter-spacing: -0.02em;
    color: #ffffff;
  }
  h2 { font-size: clamp(20px, 2vw, 32px); line-height: 1.25; margin: 10px 0; }
  .section-heading > span {
    font-size: 13px;
    color: rgba(245, 245, 247, 0.44);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .library-switch {
    display: flex;
    align-items: center;
    gap: 4px;
    flex: none;
  }
  .handheld-shell .library-switch button {
    position: relative;
    min-height: 36px;
    padding: 0 12px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: rgba(245, 245, 247, 0.48);
    font-size: 14px;
    font-weight: 560;
  }
  .handheld-shell .library-switch button:hover {
    color: #ffffff;
    background: rgba(255, 255, 255, 0.05);
  }
  .handheld-shell .library-switch button.active {
    color: #ffffff;
    font-weight: 680;
    background: rgba(255, 255, 255, 0.1);
  }

  .filters {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }
  .kind-tabs {
    display: flex;
    flex: 1;
    min-width: 0;
    gap: 4px;
    overflow: auto;
  }
  .handheld-shell .kind-tabs button {
    min-height: 36px;
    padding: 0 14px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: rgba(245, 245, 247, 0.54);
    font-size: 14px;
    font-weight: 540;
  }
  .handheld-shell .kind-tabs button:hover {
    color: #ffffff;
    background: rgba(255, 255, 255, 0.06);
  }
  .handheld-shell .kind-tabs button.active {
    background: #ffffff;
    color: #0b0b0d;
    font-weight: 680;
  }
  .filters select {
    min-height: 36px;
    padding: 0 12px;
    font-size: 13px;
    background: #141417;
    border-color: rgba(255, 255, 255, 0.12);
    color: #f5f5f7;
  }
  option { background: #141417; color: #f5f5f7; }

  /* SteamOS / Switch Poster Grid — crisp flat physical cases, double-gap solid white focus ring */
  .collection { display: block; flex: 1; min-height: 0; min-width: 0; }
  .list-area { height: 100%; min-height: 0; overflow: hidden; }
  .list-area :global(.wh-virtual-list) {
    --wh-gap: 16px;
    scrollbar-color: rgba(255, 255, 255, 0.16) transparent;
  }
  .gallery-card {
    position: relative;
    width: 100%;
    height: 100%;
    padding: 4px;
    box-sizing: border-box;
    background: transparent;
  }
  .handheld-shell .content-row,
  .handheld-shell .content-row.selected {
    width: 100%;
    height: 100%;
    min-height: 0;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 0;
    text-align: left;
    padding: 0;
    border: 0;
    border-radius: 6px;
    background: transparent;
  }
  .handheld-shell .content-row:hover,
  .handheld-shell .content-row.selected:hover {
    background: transparent;
    border-color: transparent;
  }
  .gallery-art {
    position: relative;
    flex: 1;
    min-height: 0;
    display: grid;
    place-items: center;
    overflow: hidden;
    border-radius: 6px;
    background: #18181b;
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.08);
    transition: box-shadow 150ms ease, transform 180ms ease;
  }
  .gallery-card:hover .gallery-art {
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.3);
  }
  .gallery-card.selected .gallery-art {
    box-shadow: 0 0 0 2px #0b0b0d, 0 0 0 4px #ffffff;
  }
  .gallery-art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .row-copy {
    flex: none;
    min-width: 0;
    padding: 10px 2px 2px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .row-copy strong,
  .row-copy > span {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row-copy strong {
    font-size: 14px;
    font-weight: 600;
    color: rgba(245, 245, 247, 0.78);
  }
  .gallery-card.selected .row-copy strong { color: #ffffff; }
  .row-copy > span {
    font-size: 12px;
    color: rgba(245, 245, 247, 0.42);
  }
  .collection.single .content-row {
    flex-direction: row;
    align-items: stretch;
    gap: 24px;
  }
  .collection.single .gallery-art {
    width: min(38%, 360px);
    flex: none;
  }
  .collection.single .row-copy {
    flex: 1;
    justify-content: center;
    gap: 8px;
    padding: 12px;
  }
  .collection.single .row-copy strong {
    font-size: clamp(24px, 3vw, 40px);
    white-space: normal;
  }

  /* Quiet hairline-divided bottom inspector bar — native hardware footer, NOT a floating box */
  .library-spotlight {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 20px;
    padding: 14px 0 2px;
    border-top: 1px solid rgba(255, 255, 255, 0.1);
  }
  .spotlight-copy {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .spotlight-copy h3 {
    margin: 0;
    font-family: "Shippori Mincho", "Noto Serif SC", Georgia, serif;
    font-size: clamp(18px, 1.5vw, 22px);
    font-weight: 600;
    color: #ffffff;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .spotlight-meta {
    margin: 0;
    font-size: 13px;
    color: rgba(245, 245, 247, 0.52);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .spotlight-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }
  .spotlight-actions button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 40px;
    padding: 0 18px;
    border-radius: 999px;
    font-size: 13px;
    font-weight: 620;
  }

  /* Genuine Console Split-Pane System Menu (Switch / PS5 / SteamOS Settings Architecture) */
  .system-split {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1.45fr) minmax(280px, 0.95fr);
    gap: 28px;
    overflow: hidden;
  }
  .system-menu {
    min-height: 0;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 22px;
    padding-right: 6px;
    scrollbar-width: thin;
    scrollbar-color: rgba(255, 255, 255, 0.16) transparent;
  }
  .menu-group {
    display: flex;
    flex-direction: column;
  }
  .menu-group-label {
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.08em;
    color: rgba(245, 245, 247, 0.42);
    padding: 0 12px 8px;
    border-bottom: 1px solid rgba(255, 255, 255, 0.09);
  }
  .handheld-shell .menu-row {
    display: flex;
    align-items: center;
    gap: 14px;
    width: 100%;
    min-height: 54px;
    padding: 0 12px;
    border: 0;
    border-bottom: 1px solid rgba(255, 255, 255, 0.06);
    border-radius: 0;
    background: transparent;
    color: #f5f5f7;
    text-align: left;
  }
  .handheld-shell .menu-row:hover,
  .handheld-shell .menu-row:focus-visible {
    background: rgba(255, 255, 255, 0.08);
    border-radius: 6px;
    outline: none;
  }
  .handheld-shell .menu-row:focus-visible {
    box-shadow: inset 3px 0 0 #ffffff;
  }
  .menu-row strong {
    font-size: 15px;
    font-weight: 560;
    color: #f5f5f7;
    white-space: nowrap;
  }
  .menu-row small {
    flex: 1;
    min-width: 0;
    margin: 0;
    font-size: 13px;
    color: rgba(245, 245, 247, 0.44);
    text-align: right;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .menu-row > :global(svg:first-child) { color: rgba(245, 245, 247, 0.62); flex: none; }
  .menu-row > :global(svg:last-child) { color: rgba(245, 245, 247, 0.34); flex: none; }

  .system-overview {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 20px;
    padding: 24px;
    border-radius: 10px;
    border: 1px solid rgba(255, 255, 255, 0.09);
    background: #121215;
    min-height: 0;
    overflow: auto;
  }
  .overview-metrics {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 18px 14px;
    padding: 18px 0;
    border-top: 1px solid rgba(255, 255, 255, 0.08);
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
  }
  .overview-metrics strong {
    display: block;
    font-family: var(--font-mono, monospace);
    font-size: 26px;
    font-weight: 600;
    line-height: 1.1;
    color: #ffffff;
    font-variant-numeric: tabular-nums;
  }
  .overview-metrics span {
    display: block;
    margin-top: 4px;
    font-size: 12px;
    color: rgba(245, 245, 247, 0.46);
  }
  .overview-meta {
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .overview-meta > div {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    font-size: 13px;
  }
  .overview-meta dt { color: rgba(245, 245, 247, 0.44); }
  .overview-meta dd { margin: 0; color: rgba(245, 245, 247, 0.86); text-align: right; }
  .overview-actions {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }
  .overview-actions button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 7px;
    min-height: 44px;
    border-radius: 8px;
    font-size: 14px;
    font-weight: 620;
  }

  .discovery { flex: 1; min-height: 0; }
  .empty {
    margin: auto;
    width: min(100%, 560px);
    padding: 32px;
    text-align: center;
    border: 1px solid rgba(255, 255, 255, 0.09);
    border-radius: 10px;
    background: #121215;
    color: #f5f5f7;
  }
  .empty-symbol { font-size: 36px; color: rgba(245, 245, 247, 0.4); }
  .empty > div { display: flex; justify-content: center; gap: 10px; flex-wrap: wrap; margin-top: 16px; }
  p { color: var(--hh-muted); font-size: var(--hh-aux); }

  /* PlayStation / Switch minimal monochrome bottom prompt strip */
  .hints {
    position: relative;
    z-index: 10;
    display: flex;
    align-items: center;
    gap: 20px;
    min-height: 46px;
    padding: 0 calc(var(--hh-gap) * 1.7);
    font-size: 13px;
    flex-shrink: 0;
    background: #0b0b0d;
    border-top: 1px solid rgba(255, 255, 255, 0.08);
    color: rgba(245, 245, 247, 0.62);
  }
  .hints > span { display: flex; gap: 7px; align-items: center; white-space: nowrap; }
  .hints kbd {
    min-width: 22px;
    height: 22px;
    padding: 0 6px;
    text-align: center;
    font: 600 11px/20px var(--font-mono, monospace);
    border-radius: 4px;
    border: 1px solid rgba(255, 255, 255, 0.24);
    background: rgba(255, 255, 255, 0.06);
    color: #ffffff;
  }
  .handheld-shell .hints button {
    margin-left: auto;
    min-height: 32px;
    padding: 0 10px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: rgba(245, 245, 247, 0.72);
    font-size: 13px;
  }
  .handheld-shell .hints button:hover {
    background: rgba(255, 255, 255, 0.08);
    color: #ffffff;
  }

  /* SteamOS Quick Access Menu Drawer */
  .panel-actions { display: flex; gap: 10px; flex-wrap: wrap; }
  .field { display: flex; flex-direction: column; gap: 10px; margin: 0 0 18px; }
  .field input:not([type=range]) { min-height: 46px; border-radius: 6px; padding: 10px 12px; width: 100%; box-sizing: border-box; }
  .field input[type=range] { min-height: 40px; width: 100%; accent-color: #ffffff; }
  .check { display: flex; gap: 12px; align-items: center; min-height: 44px; cursor: pointer; color: #f5f5f7; }
  .check input[type="checkbox"] {
    appearance: none;
    -webkit-appearance: none;
    width: 20px;
    height: 20px;
    flex: none;
    margin: 0;
    border-radius: 4px;
    border: 1.5px solid rgba(255, 255, 255, 0.36);
    background: #16161a;
    display: grid;
    place-items: center;
    cursor: pointer;
  }
  .check input[type="checkbox"]:checked {
    background: #ffffff;
    border-color: #ffffff;
  }
  .check input[type="checkbox"]:checked::after {
    content: "";
    width: 5px;
    height: 10px;
    border: solid #0b0b0d;
    border-width: 0 2px 2px 0;
    transform: rotate(42deg) translate(-0.5px, -1px);
  }
  .keyboard-settings { display: flex; gap: 8px; flex-wrap: wrap; margin-top: 18px; }
  .keyboard-settings button { font-size: 13px; }
  .quick-controls { display: grid; align-content: start; gap: 12px; }
  .quick-controls .field { gap: 6px; margin: 0; }
  .quick-controls p { margin: 0; }
  .quick-links { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; margin-top: 4px; }
  .quick-links button { padding-inline: 10px; }
  .quick-links button:last-child {
    background: #ffffff !important;
    color: #0b0b0d !important;
    border-color: #ffffff !important;
    font-weight: 660;
  }
  .local-results, .album-picks {
    display: grid;
    gap: 6px;
    max-height: 34vh;
    overflow: auto;
    margin: 14px 0;
    padding: 12px 0;
    border-top: 1px solid rgba(255, 255, 255, 0.1);
  }
  .local-results > span { color: rgba(245, 245, 247, 0.62); font-size: 13px; font-weight: 600; }
  .local-results button, .album-picks button {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    width: 100%;
    min-height: 48px;
    text-align: left;
  }
  .local-results strong { flex: 1; min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .local-results small, .album-picks small { color: rgba(245, 245, 247, 0.48); }
  .sr-only { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0, 0, 0, 0); }

  :global(.handheld-drawer) {
    bottom: var(--hh-keyboard, 0) !important;
    font-size: var(--hh-body, 16px);
    max-height: 100dvh;
    width: min(460px, 44vw) !important;
    background: #111114 !important;
    color: #f5f5f7 !important;
    border-left: 1px solid rgba(255, 255, 255, 0.1) !important;
    box-shadow: -20px 0 60px rgba(0, 0, 0, 0.72);
  }
  :global(.handheld-drawer button),
  :global(.handheld-drawer select),
  :global(.handheld-drawer input:not([type="range"]):not([type="checkbox"])) {
    color: #f5f5f7 !important;
    background: #18181c !important;
    border: 1px solid rgba(255, 255, 255, 0.14) !important;
    border-radius: 6px;
  }
  :global(.handheld-drawer select option) { background: #141417; color: #f5f5f7; }
  :global(.handheld-drawer button:hover) { background: #24242b !important; border-color: rgba(255, 255, 255, 0.3) !important; }
  :global(.handheld-drawer .v2-drawer__close) {
    width: 40px;
    min-width: 40px;
    min-height: 40px;
    border-radius: 6px;
  }
  :global(.handheld-drawer .primary) {
    background: #ffffff !important;
    color: #0b0b0d !important;
    border-color: #ffffff !important;
    font-weight: 660;
  }

  .compact .shoulder-hint { display: none; }
  .compact .filters { gap: 4px; }
  .compact .kind-tabs { flex: 1 1 auto; }
  .compact .kind-tabs button { padding-inline: 9px; }
  .compact .hints { gap: 10px; padding: 0 10px; }
  .compact :global(.handheld-drawer) { width: 100% !important; max-width: 100% !important; }

  @media (max-width: 960px) {
    .header { padding: 6px 10px; gap: 6px; }
    .brand, .nav-shoulder, .header-clock, .desktop-exit-btn span { display: none; }
    .handheld-shell .desktop-exit-btn { min-width: var(--hh-target); padding: 0; justify-content: center; }
    .handheld-shell .header nav button { min-width: 0; padding: 0 10px; font-size: 14px; }
    .body:not(.inner) { padding: 10px; }
    .system-split { grid-template-columns: 1fr; overflow: auto; }
    .system-overview { order: -1; padding: 16px; }
    .library-spotlight { padding: 10px 0 0; gap: 10px; }
  }
  @media (max-height: 550px) {
    .body:not(.inner) { gap: 5px; }
    .hints { min-height: 40px; }
    .section-heading { min-height: 32px; }
    .short-heading { display: none; }
    .filters select { max-width: 104px; }
    .quick-controls { gap: 6px; }
    .quick-controls .field input[type=range] { min-height: 32px; }
    .quick-controls .check { min-height: 36px; }
    .quick-controls p { font-size: 12px; }
    .system-overview { display: none; }
  }
  @media (prefers-reduced-motion: reduce) {
    .handheld-shell * { scroll-behavior: auto !important; transition: none !important; }
  }
</style>
