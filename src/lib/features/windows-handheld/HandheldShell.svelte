<script lang="ts">
  import { onMount, tick, type Snippet } from "svelte";
  import { uiStore } from "../../stores/ui.svelte";
  import { gameStore } from "../../stores/games.svelte";
  import { closeOverlay, closeTopOverlay, navigateTo, openOverlay, routerStore } from "../../stores/router.svelte";
  import { getViewLabel } from "../../nav";
  import { attachGamepad } from "../../components/switch/useGamepad.svelte";
  import { moveGamepadFocus, activateGamepadFocus } from "../../actions/a11y/domGamepadNavigation";
  import { adjustFocusedGamepadControl } from "../../actions/a11y/gamepadSemantics";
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
  import homeAmbientArt from "../../assets/handheld/home-ambient.webp";
  import heroAmbientArt from "../../assets/themes/borderless-lumen/wallpaper-1-v245.webp";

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
  const shellBackdropSrc = $derived(
    featured?.hero?.src && !failedImages.includes(featured.hero.src)
      ? featured.hero.src
      : featured?.cover?.src && !failedImages.includes(featured.cover.src)
        ? featured.cover.src
        : tab === "mine"
          ? homeAmbientArt
          : heroAmbientArt,
  );
  $effect(() => {
    const source = accentSource;
    let current = true;
    accentColor = "#d8bf8c";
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
  function switchTab(next: HandheldTab) {
    if (panel) dismissPanel();
    handheldSession.select(next);
    if (!browse) navigateTo("home", { focus: "none" });
    void tick().then(() => { if (handheldSession.current.selectedId) void list?.focusItem(handheldSession.current.selectedId); });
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
    const refreshLayout = () => { layout = resolveConnectedPadLayouts(navigator.getGamepads?.() ?? [])[0]?.layout ?? "xbox"; };
    refreshLayout();
    window.addEventListener("gamepadconnected", refreshLayout);
    window.addEventListener("gamepaddisconnected", refreshLayout);
    let disposed = false;
    let releaseKeyboard = () => {};
    void onSystemKeyboardState(value => { keyboardState = value; }).then(async release => { if (disposed) { release(); return; } releaseKeyboard = release; const state = await getSystemKeyboardState(); if (!disposed) keyboardState = state; }).catch(() => {});
    const directions = { up: () => move("up"), down: () => move("down"), left: () => move("left"), right: () => move("right") };
    shellScope = attachGamepad({ ...directions, launch: activate, back, favorite: () => { if (browse && (tab === "continue" || tab === "library") && featured) showPanel("wheel"); }, activate: () => showPanel("search"), pageLeft: () => cycleTab(-1), pageRight: () => cycleTab(1), categoryLeft: () => cycleKind(-1), categoryRight: () => cycleKind(1), start: () => showPanel("quick") }, { id: "windows-handheld-shell", priority: 40, enabled: true });
    panelScope = attachGamepad({ ...directions, launch: activate, back, start: back }, { id: "windows-handheld-panel", priority: 200, overlay: true, enabled: false });
    return () => {
      disposed = true; window.clearInterval(clockTimer); releaseLayout(); releaseSession(); releaseContent(); releaseKeyboard(); shellScope?.(); panelScope?.();
      root.removeEventListener("focusin", rememberInput);
      window.removeEventListener("gamepadconnected", refreshLayout); window.removeEventListener("gamepaddisconnected", refreshLayout);
      if (panel) closeOverlay(panelId(panel));
    };
  });
</script>

<div bind:this={root} class="handheld-shell" class:compact={metrics.compact} class:light={displayProfile.profile.lightEffects} data-testid="windows-handheld-shell" style={`--hh-body:${metrics.body}px;--hh-aux:${metrics.auxiliary}px;--hh-target:${metrics.target}px;--hh-gap:${metrics.gap}px;--hh-keyboard:${inset}px;--hh-accent:${accentColor}`}>
  {#if !displayProfile.profile.lightEffects}
    <div class="shell-ambient" aria-hidden="true">
      <img src={shellBackdropSrc} alt="" />
    </div>
  {/if}
  <header class="header">
    <span class="brand">萌游<span>HANDHELD</span></span>
    <nav aria-label="掌机主栏目">
      <kbd class="nav-shoulder" aria-hidden="true">{glyph("pageLeft")}</kbd>
      {#each tabs as item}<button class:active={tab === item.id && browse} aria-current={tab === item.id && browse ? "page" : undefined} onclick={() => switchTab(item.id)}>{item.label}</button>{/each}
      <kbd class="nav-shoulder" aria-hidden="true">{glyph("pageRight")}</kbd>
    </nav>
    <span class="header-clock" aria-hidden="true">{clockLabel}</span>
    <button class="icon-button" aria-label="搜索内容" onclick={() => showPanel("search")}><Icon name="search" size={20} /></button>
    <button class="icon-button" aria-label="快捷面板" onclick={() => showPanel("quick")}><Icon name="settings" size={20} /></button>
    <button class="desktop-exit-btn" aria-label="切回桌面模式" title="切回桌面模式" onclick={exitToDesktop}><Icon name="monitor" size={18} /><span>桌面</span></button>
  </header>
  <main class="body" class:inner={!browse}>
    {#if !browse}
      <div class="inner-heading"><button onclick={back}>← 返回{tabs.find(t => t.id === tab)?.label}</button><span>{getViewLabel(uiStore.currentView)}</span><button onpointerdown={e => e.preventDefault()} onclick={keyboard}>打开键盘</button></div>
      <div class="route-content">{@render children()}</div>
    {:else if tab === "mine"}
      <div class="mine-hero">
        <img class="mine-hero-art" src={homeAmbientArt} alt="" aria-hidden="true" />
        <div class="mine-hero-copy">
          <div class="mine-top-row">
            <span class="mine-kicker">CONSOLE CONTROL CENTER</span>
            <span class="mine-status-chip"><i aria-hidden="true"></i>自动更新通道 :8443</span>
          </div>
          <h1>我的</h1>
          <div class="mine-stats-row">
            <div class="mine-stat"><strong>{handheldContentStore.library.length}</strong><span>馆藏总数</span></div>
            <div class="mine-stat"><strong>{totalGamesCount}</strong><span>游戏库</span></div>
            <div class="mine-stat"><strong>{totalFavorites}</strong><span>已收藏</span></div>
            <div class="mine-stat"><strong>{totalPlayHours}h</strong><span>总游玩</span></div>
          </div>
        </div>
        <div class="mine-quick-actions">
          <button class="mine-pill" onclick={triggerUpdateCheck}><Icon name="download" size={16} />检查更新</button>
          <button class="mine-pill accent" onclick={exitToDesktop}><Icon name="monitor" size={16} />切回桌面</button>
        </div>
      </div>
      <div class="tools">
        <button class="tool-tile" style="--tile-accent:#e6cfa1" onclick={() => { switchTab("library"); handheldSession.patch({ filter: "all", kind: "all" }); }}><span class="tool-icon"><Icon name="clock" size={23} /></span><span class="tool-copy"><strong>完整历史与内容库</strong><small>按最近使用排序</small></span><Icon name="arrowRight" size={17} /></button>
        <button class="tool-tile" style="--tile-accent:#ff9eb5" onclick={() => { switchTab("library"); handheldSession.patch({ filter: "favorites", kind: "all" }); }}><span class="tool-icon"><Icon name="heart" size={23} /></span><span class="tool-copy"><strong>收藏</strong><small>已收藏的游戏与媒体</small></span><Icon name="arrowRight" size={17} /></button>
        <button class="tool-tile" style="--tile-accent:#7ee3cc" onclick={() => void gameStore.importGame()}><span class="tool-icon"><Icon name="plus" size={23} /></span><span class="tool-copy"><strong>导入本地游戏</strong><small>选择本机可执行文件</small></span><Icon name="arrowRight" size={17} /></button>
        {#each [{view:"steam-import",label:"平台导入",sub:"Steam 游戏库",icon:"steam",accent:"#8cb8ff"},{view:"tasks",label:"任务",sub:`${taskActiveCount} 项进行中 · ${taskFailedCount} 项失败`,icon:"download",accent:"#cab0ff"},{view:"sources",label:"来源",sub:"搜索、解析与可用状态",icon:"layers",accent:"#7ee3cc"},{view:"downloads",label:"离线与下载",sub:"本机下载任务",icon:"folder",accent:"#8cb8ff"},{view:"backup",label:"游戏存档备份",sub:"现有存档备份与恢复",icon:"save",accent:"#f2ca7e"},{view:"settings",label:"设置与同步",sub:"WebDAV、显示与手柄",icon:"settings",accent:"#e6cfa1"}] as tool}<button class="tool-tile" style={`--tile-accent:${tool.accent}`} onclick={() => navigateTo(tool.view)}><span class="tool-icon"><Icon name={tool.icon} size={23} /></span><span class="tool-copy"><strong>{tool.label}</strong><small>{tool.sub}</small></span><Icon name="arrowRight" size={17} /></button>{/each}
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
        <span>{tab === "discover" ? snapshot.query || "全站聚合探索" : `${rows.length} 项内容`}</span>
      </div>
      <div class="filters">
        <div class="kind-tabs" aria-label="内容分类">{#each kinds as kind}<button class:active={snapshot.kind === kind.id} aria-pressed={snapshot.kind === kind.id} onclick={() => handheldSession.patch({ kind: kind.id, scrollOffset: 0 })}>{kind.label}</button>{/each}</div>
        {#if tab !== "discover"}<label><span class="sr-only">筛选</span><select aria-label="内容筛选" value={snapshot.filter} onchange={e => handheldSession.patch({ filter: e.currentTarget.value as typeof snapshot.filter })}><option value="all">所有内容</option><option value="favorites">收藏</option><option value="local">本机可用</option></select></label><label><span class="sr-only">排序</span><select aria-label="内容排序" value={snapshot.sort} onchange={e => handheldSession.patch({ sort: e.currentTarget.value as typeof snapshot.sort })}><option value="recent">最近使用</option><option value="title">名称排序</option></select></label>{:else}<button class="discover-search-trigger" onclick={() => showPanel("search")}><Icon name="search" size={15} /><span>快速搜索</span><kbd>{glyph("activate")}</kbd></button>{/if}
      </div>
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
                    {#if item.favorite}<span class="card-fav-badge" aria-hidden="true"><Icon name="heartFill" size={12} /></span>{/if}
                  </span>
                  <span class="row-copy"><small>{labels[item.kind]}{item.favorite ? " · 已收藏" : ""}</small><strong>{item.title}</strong><span>{item.progressLabel}</span></span>
                </button>
                {#if selected?.id === item.id}<button class="card-action" disabled={!item.actions.some(action => (action.id === "open" || action.id === "launch") && action.enabled)} onclick={() => void handheldContentStore.activate(item)}><Icon name="play" size={15} />{item.primaryLabel}</button>{/if}
              </div>
            {/snippet}
          </VirtualList></div>
        </div>
        {#if selected && rows.length > 1 && size.height >= 640}
          <section class="library-spotlight" aria-label="当前选中作品概览">
            <span class="spotlight-thumb" aria-hidden="true">
              {#if selected.cover?.src && !failedImages.includes(selected.cover.src)}
                <img src={selected.cover.src} alt="" />
              {:else}
                <WorkFallback title={selected.title} kind={selected.kind} />
              {/if}
            </span>
            <div class="spotlight-copy">
              <div class="spotlight-meta">
                <span class="spotlight-kind">{labels[selected.kind]}</span>
                {#if selected.favorite}<span class="spotlight-fav"><Icon name="heartFill" size={11} /> 已收藏</span>{/if}
                {#if selected.metadata?.developer}<span>{selected.metadata.developer}</span>{/if}
                {#if selected.metadata?.releaseYear}<span>{selected.metadata.releaseYear}</span>{/if}
                {#if selected.metadata?.rating && selected.metadata.rating > 0}<span class="spotlight-score">★ {selected.metadata.rating.toFixed(1)}</span>{/if}
                <span>{selected.progressLabel}</span>
              </div>
              <div class="spotlight-title-row">
                <h3>{selected.title}</h3>
                {#if selected.metadata?.tags?.length}
                  <div class="spotlight-tags">{#each selected.metadata.tags.slice(0, 4) as tag (tag)}<span>{tag}</span>{/each}</div>
                {/if}
              </div>
            </div>
            <div class="spotlight-actions">
              <button class="primary" disabled={!selected.actions.some(action => (action.id === "open" || action.id === "launch") && action.enabled)} onclick={() => void handheldContentStore.activate(selected)}><Icon name={selected.kind === "game" ? "gamepad" : "play"} size={17} />{selected.primaryLabel}</button>
              <button onclick={() => void handheldContentStore.openDetails(selected)}><Icon name="book" size={16} />详情</button>
              <button onclick={() => showPanel("wheel")}><Icon name="grid" size={16} />操作</button>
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
  .handheld-shell {width:100%;height:100%;min-width:0;min-height:0;display:flex;flex-direction:column;padding-bottom:var(--hh-keyboard);box-sizing:border-box;font:500 var(--hh-body)/1.5 var(--font-ui,sans-serif);overflow:hidden;position:relative;}
  .light :global(*) {animation:none!important;}
  .header {display:flex;align-items:center;flex-shrink:0;} nav {display:flex;flex:1;}
  button,select,input {font:inherit;} button,select {min-height:var(--hh-target);padding:8px 18px;cursor:pointer;} button:disabled {opacity:.5;cursor:default;}
  .body {flex:1;min-height:0;display:flex;flex-direction:column;overflow:hidden;}
  .body > :global(.album-index),.body > :global(.album-detail) {flex:1;min-height:0;}
  .section-heading {display:flex;align-items:end;justify-content:space-between;gap:16px;}
  h1 {margin:0;font-weight:760;} h2 {font-size:clamp(22px,2.2vw,40px);line-height:1.25;margin:10px 0;}
  .section-heading>span {font-size:var(--hh-aux);max-width:45%;overflow:hidden;white-space:nowrap;text-overflow:ellipsis;}
  .library-switch {display:flex;align-items:center;flex:none;}
  .filters {display:flex;align-items:center;flex-shrink:0;}.kind-tabs {display:flex;flex:1;min-width:0;overflow:auto;}
  .filters select {font-size:var(--hh-aux);padding:8px;}
  .list-area {min-height:0;overflow:hidden;}
  .row-copy {min-width:0;}.row-copy strong,.row-copy small,.row-copy>span {display:block;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;}
  .row-copy small,.row-copy>span {font-size:var(--hh-aux);}
  .panel-actions {display:flex;gap:10px;flex-wrap:wrap;}
  p {color:var(--hh-muted);font-size:var(--hh-aux);}
  .hints {display:flex;align-items:center;gap:20px;padding:4px calc(var(--hh-gap)*2);font-size:var(--hh-aux);flex-shrink:0;}
  .hints>span {display:flex;gap:7px;align-items:center;white-space:nowrap;}
  kbd {min-width:23px;text-align:center;font:650 12px/22px var(--font-ui,sans-serif);padding:0 4px;}
  .hints button {margin-left:auto;font-size:var(--hh-aux);}
  .empty {margin:auto;max-width:680px;text-align:center;}.empty-symbol {font-size:48px;}.empty>div {display:flex;justify-content:center;gap:12px;flex-wrap:wrap;}
  .tools {display:grid;gap:var(--hh-gap);overflow:auto;}.tools button {text-align:left;padding:20px;}.tools small {display:block;margin-top:8px;font-size:var(--hh-aux);}
  .discovery {flex:1;min-height:0;}.inner {padding:0;gap:0;}.inner-heading {display:flex;align-items:center;justify-content:space-between;gap:10px;padding:6px 16px;font-size:var(--hh-aux);flex-shrink:0;}
  .inner-heading button {font-size:var(--hh-aux);}.route-content {position:relative;flex:1;min-height:0;overflow:hidden;contain:layout paint;isolation:isolate;z-index:1;}
  .field {display:flex;flex-direction:column;gap:12px;margin:0 0 20px;}.field input:not([type=range]) {min-height:48px;border-radius:10px;padding:12px;width:100%;box-sizing:border-box;}
  .field input[type=range] {min-height:44px;width:100%;accent-color:var(--hh-action);}.check {display:flex;gap:12px;align-items:center;min-height:48px;cursor:pointer;color:#f4efe6;}
  .check input[type="checkbox"] {
    appearance: none;
    -webkit-appearance: none;
    width: 22px;
    height: 22px;
    flex: none;
    margin: 0;
    border-radius: 6px;
    border: 1.5px solid rgba(216, 191, 140, 0.44);
    background: #171a22;
    display: grid;
    place-items: center;
    cursor: pointer;
    transition: background 150ms ease, border-color 150ms ease;
  }
  .check input[type="checkbox"]:checked {
    background: linear-gradient(135deg, #f3e6cb 0%, #d4b57a 100%);
    border-color: #faf1de;
  }
  .check input[type="checkbox"]:checked::after {
    content: "";
    width: 6px;
    height: 11px;
    border: solid #14110b;
    border-width: 0 2.2px 2.2px 0;
    transform: rotate(42deg) translate(-0.5px, -1px);
  }
  .keyboard-settings {display:flex;gap:8px;flex-wrap:wrap;margin-top:20px;}.keyboard-settings button {font-size:14px;}
  .quick-controls {display:grid;align-content:start;gap:10px;}.quick-controls .field {gap:5px;margin:0;}.quick-controls p {margin:0;}.quick-links {display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:8px;}.quick-links button {padding-inline:8px;}
  .local-results,.album-picks {display:grid;gap:5px;max-height:34vh;overflow:auto;margin:14px 0;padding:10px 0;}
  .local-results button,.album-picks button {display:flex;align-items:center;justify-content:space-between;gap:8px;width:100%;text-align:left;}
  .local-results strong {flex:1;min-width:0;overflow:hidden;white-space:nowrap;text-overflow:ellipsis;}
  .sr-only {position:absolute;width:1px;height:1px;overflow:hidden;clip:rect(0,0,0,0);}
  :global(.handheld-drawer) {bottom:var(--hh-keyboard,0)!important;font-size:var(--hh-body,18px);max-height:100dvh;}
  .compact .shoulder-hint {display:none;}.compact .filters {gap:4px;}.compact .kind-tabs {flex:1 1 auto;}.compact .kind-tabs button {padding-inline:9px;}.compact .hints {gap:10px;padding:4px 10px;}.compact :global(.handheld-drawer) {width:100%!important;max-width:100%!important;}
  @media(max-height:550px) {.filters {gap:4px;}.filters select {max-width:110px;}}
  @media(prefers-reduced-motion:reduce) {.handheld-shell * {scroll-behavior:auto!important;}}
  /* 清透掌机视觉层。动态 --hh-accent 由壳层统一下发。 */
  .handheld-shell {--hh-muted:#657085;--hh-action:color-mix(in srgb,var(--hh-accent) 70%,#403198);--accent:var(--hh-action);--accent-ring:color-mix(in srgb,var(--hh-action) 46%,transparent);--bg-void:#f2f3f7;background:linear-gradient(155deg,#f8f9fc,#f2f3f7 58%,#eceef5);color:#202535;}
  .handheld-shell.light {background:#f4f5fa;}
  .header {background:#151d30;border-bottom:1px solid #35415d;backdrop-filter:blur(14px);padding:8px calc(var(--hh-gap)*1.75);gap:12px;}
  .light .header,.light .hints {backdrop-filter:none;}
  .brand {font-size:22px;color:#d4caff;letter-spacing:-.045em;white-space:nowrap;}.brand span {color:#f5f6fc;}
  .header nav {justify-content:center;gap:4px;}
  .header nav button {border-radius:999px;min-height:44px;padding:8px 19px;font-weight:720;background:transparent;color:#cbd1e0;}
  .header nav button.active,.header nav button.active:hover {color:#251f45;background:#eeeaff;box-shadow:none;}
  .handheld-shell button,.handheld-shell select {border-radius:12px;color:#202535;background:#ffffffbc;border:1px solid #d8dae7;}
  .handheld-shell button:hover {background:#f0eefb;}
  .handheld-shell .header nav button {border:0;background:transparent;color:#cbd1e0;}
  .handheld-shell .header nav button.active,.handheld-shell .header nav button.active:hover {background:#eeeaff;color:#251f45;}
  .handheld-shell .icon-button {background:#ffffff1a;border:1px solid #ffffff45;color:#f2f3fb;}
  .handheld-shell button:focus-visible,.handheld-shell select:focus-visible,.handheld-shell input:focus-visible {outline:3px solid #5849b4;outline-offset:2px;}
  .icon-button {display:grid;place-items:center;padding:0;min-width:var(--hh-target);background:#fff;}
  .body {padding:calc(var(--hh-gap)*1.1) calc(var(--hh-gap)*1.75);gap:calc(var(--hh-gap)*.85);}
  .section-heading {min-height:48px;}.section-heading h1 {font-size:clamp(25px,2.5vw,40px);letter-spacing:-.035em;}
  .section-heading>span {color:#697186;}
  .library-switch {border:0;padding:0;gap:5px;}.library-switch button {min-height:44px;border-radius:999px;background:transparent;border-color:transparent;padding-inline:18px;}
  .library-switch button.active {background:#e8e5f8;color:#4f4299;border:1px solid #bbb3e6;font-weight:740;}
  .filters {gap:10px;}.kind-tabs {gap:5px;}.kind-tabs button {background:transparent;border-color:transparent;border-radius:999px;min-height:44px;padding:7px 17px;color:#596377;}
  .kind-tabs button.active {color:#4e3f9d;background:#e8e5f8;border-color:#bbb3e6;}
  .filters select {background:#fff;border-color:#d6d9e6;color:#273047;} option {background:#fff;color:#273047;}
  .collection {display:block;flex:1;min-height:0;}.list-area {height:100%;}.list-area :global(.wh-virtual-list) {--wh-gap:14px;}
  .gallery-card {position:relative;width:100%;height:100%;overflow:hidden;border:1px solid #dce0ed;border-radius:16px;background:#fff;box-shadow:0 3px 12px #343f6210;box-sizing:border-box;}
  .gallery-card.selected {border:2px solid var(--hh-action);box-shadow:0 8px 22px #5d52a62c;}
  .content-row,.content-row.selected {width:100%;height:100%;min-height:0;display:flex;flex-direction:column;align-items:stretch;gap:0;text-align:left;padding:7px;border:0;border-radius:14px;background:transparent;box-shadow:none;}
  .content-row:hover,.content-row.selected:hover {background:transparent;}
  .gallery-art {display:grid;place-items:center;flex:1;min-height:0;overflow:hidden;border-radius:11px;background:#24304b;color:#fff;}
  .gallery-art img {width:100%;height:100%;object-fit:cover;border-radius:0;}
  .row-copy {height:64px;flex:none;padding:6px 2px 0;display:flex;flex-direction:column;gap:0;box-sizing:border-box;}
  .row-copy small {color:#6252b4;font-size:12px;}.row-copy strong {color:#273047;font-weight:740;}.row-copy>span {color:#687386;}
  .card-action {position:absolute;top:calc(100% - 111px);right:12px;min-height:44px;max-width:calc(100% - 24px);display:flex;align-items:center;gap:4px;padding:6px 10px;color:#fff!important;background:var(--hh-action)!important;border:0!important;border-radius:10px!important;font-size:13px;font-weight:730;box-shadow:0 4px 12px #3d318665;}
  .handheld-shell .primary {background:var(--hh-action);color:#fff;border:1px solid transparent;border-radius:12px;font-weight:740;}
  .handheld-shell .primary:hover {background:color-mix(in srgb,var(--hh-action) 82%,#261b67);}
  .tools {grid-template-columns:repeat(3,minmax(0,1fr));}.tools button {background:#fff;border-color:#e1e3ee;border-radius:16px;box-shadow:0 3px 14px #2d38570d;}
  .tools small {color:#697186;}.empty-symbol {color:#7464c4;}.empty p,.handheld-shell p {color:#657085;}
  .hints {min-height:54px;background:#151d30;border-top:1px solid #35415d;backdrop-filter:blur(14px);gap:18px;color:#e4e8f1;}
  .hints kbd {border:1px solid #7f89a1;color:#e9e5ff;border-radius:7px;background:#36405a;}
  .handheld-shell .hints button {border:0;background:transparent;color:#e9e5ff;}
  .inner-heading {background:#f4f5fa;color:#202535;border-bottom:1px solid #e1e3ef;}
  .handheld-shell .field input:not([type=range]),.handheld-shell .field select {background:#fff;color:#202535;border-color:#d5d9e7;}
  :global(.handheld-drawer) {background:#fbfbff!important;color:#202535!important;border-left:1px solid #dfe1eb!important;box-shadow:-16px 0 42px #34385c2e;width:min(540px,48vw)!important;}
  :global(.handheld-drawer button),:global(.handheld-drawer select),:global(.handheld-drawer input) {color:#202535;background:#fff;border-color:#d5d9e7;border-radius:12px;}
  :global(.handheld-drawer .v2-drawer__close) {width:44px;min-width:44px;min-height:44px;border:1px solid #dce0e9;border-radius:12px;background:#f2f3f8;color:#263049;}
  :global(.handheld-drawer .primary) {background:var(--hh-action)!important;color:#fff!important;}
  .local-results,.album-picks {border-top:1px solid #dfe1ec;}.local-results>span {color:#594aae;font-weight:700;}.local-results small,.album-picks small {color:#657085;}
  .local-results button,.album-picks button {min-height:52px;border-radius:12px;background:#fff;}
  @media(max-width:960px) {.header {gap:5px;padding:7px 10px;}.header nav button {padding:7px 11px;}.brand {display:none;}.body:not(.inner) {padding:10px;gap:8px;}.gallery-card {border-radius:13px;}.tools {grid-template-columns:repeat(2,minmax(0,1fr));}}
  @media(max-height:550px) {.hints {min-height:44px;}.section-heading {min-height:36px;}.header nav button {min-height:44px;}.short-heading {display:none;}.filters {min-width:0;}.filters label {flex:none;}.filters select {max-width:96px;}.compact .kind-tabs button {padding-inline:8px;}.quick-controls {gap:5px;}.quick-controls .field input[type=range] {min-height:32px;}.quick-controls .check {min-height:36px;}.quick-controls p {font-size:12px;}}
  /* Obsidian Darkroom × Champagne Gold Console OS visual layer. */
  .handheld-shell {
    --hh-muted: rgba(244, 239, 230, 0.56);
    --hh-action: #d8bf8c;
    --accent: #d8bf8c;
    --accent-ring: rgba(216, 191, 140, 0.42);
    --bg-void: #08090c;
    background:
      radial-gradient(ellipse 68% 42% at 50% -14%, color-mix(in srgb, var(--hh-accent, #d8bf8c) 14%, transparent), transparent 62%),
      #08090c;
    color: #f4efe6;
  }
  .handheld-shell.light { background: #08090c; }
  .header {
    background: rgba(11, 12, 16, 0.88);
    border-bottom: 1px solid rgba(244, 239, 230, 0.08);
    backdrop-filter: blur(20px) saturate(135%);
    padding: 8px calc(var(--hh-gap) * 1.7);
    gap: 10px;
  }
  .brand {
    display: inline-flex;
    align-items: baseline;
    gap: 7px;
    font-family: "Shippori Mincho", "Noto Serif SC", Georgia, serif;
    font-size: 20px;
    font-weight: 600;
    color: #f7f3eb;
    letter-spacing: 0.04em;
    white-space: nowrap;
  }
  .brand span {
    font-family: var(--font-mono, monospace);
    font-size: 9px;
    font-weight: 700;
    letter-spacing: 0.22em;
    color: #d8bf8c;
  }
  .header nav {
    align-items: center;
    justify-content: center;
    gap: 4px;
  }
  .nav-shoulder {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 28px;
    height: 24px;
    padding: 0 6px;
    margin-inline: 6px;
    border-radius: 6px;
    border: 1px solid rgba(244, 239, 230, 0.14);
    background: rgba(255, 255, 255, 0.04);
    color: rgba(244, 239, 230, 0.48);
    font-family: var(--font-mono, monospace);
    font-size: 11px;
    font-weight: 650;
  }
  .header-clock {
    font-family: var(--font-mono, monospace);
    font-size: 13px;
    font-weight: 600;
    letter-spacing: 0.08em;
    color: rgba(244, 239, 230, 0.62);
    padding-inline: 6px;
    white-space: nowrap;
  }
  .header nav button,
  .handheld-shell .header nav button {
    border: 1px solid transparent;
    border-radius: 999px;
    min-height: 40px;
    min-width: 68px;
    padding: 6px 18px;
    background: transparent;
    color: rgba(244, 239, 230, 0.62);
    font-weight: 620;
    transition: background 160ms ease, color 160ms ease, border-color 160ms ease;
  }
  .handheld-shell .header nav button:hover {
    color: #f7f3eb;
    background: rgba(255, 255, 255, 0.06);
  }
  .header nav button.active,
  .header nav button.active:hover,
  .handheld-shell .header nav button.active,
  .handheld-shell .header nav button.active:hover {
    background: linear-gradient(135deg, #efe2c6 0%, #d5b880 100%);
    border-color: #f5ebd5;
    color: #14110b;
    font-weight: 720;
    box-shadow: 0 4px 16px rgba(216, 191, 140, 0.22);
  }
  .handheld-shell button,
  .handheld-shell select {
    background: rgba(20, 22, 28, 0.92);
    border: 1px solid rgba(244, 239, 230, 0.12);
    border-radius: 10px;
    color: #f4efe6;
  }
  .handheld-shell button:hover {
    background: rgba(30, 33, 42, 0.96);
    border-color: rgba(216, 191, 140, 0.36);
  }
  .handheld-shell .icon-button {
    display: grid;
    place-items: center;
    padding: 0;
    min-width: var(--hh-target);
    background: rgba(255, 255, 255, 0.04);
    border-color: rgba(244, 239, 230, 0.12);
    color: rgba(244, 239, 230, 0.84);
  }
  .handheld-shell .desktop-exit-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 12px;
    min-height: var(--hh-target);
    background: rgba(216, 191, 140, 0.1);
    border: 1px solid rgba(216, 191, 140, 0.28);
    color: #e6cfa1;
    font-size: 13px;
    font-weight: 620;
    white-space: nowrap;
  }
  .handheld-shell .desktop-exit-btn:hover {
    background: rgba(216, 191, 140, 0.2);
    border-color: #e6cfa1;
  }
  .handheld-shell button:focus-visible,
  .handheld-shell select:focus-visible,
  .handheld-shell input:focus-visible {
    outline: 2px solid #e6cfa1;
    outline-offset: 2px;
  }

  .body {
    padding: calc(var(--hh-gap) * 1.05) calc(var(--hh-gap) * 1.7);
    gap: calc(var(--hh-gap) * 0.72);
  }
  .section-heading { min-height: 44px; }
  .section-heading h1 {
    font-family: "Shippori Mincho", "Noto Serif SC", Georgia, serif;
    color: #f7f3eb;
    font-size: clamp(26px, 2.4vw, 38px);
    font-weight: 600;
    letter-spacing: -0.02em;
  }
  .section-heading > span { color: rgba(244, 239, 230, 0.52); }

  .library-switch { gap: 6px; }
  .library-switch button {
    min-height: 40px;
    border-radius: 999px;
    padding-inline: 16px;
    background: transparent;
    border-color: rgba(244, 239, 230, 0.1);
    color: rgba(244, 239, 230, 0.64);
  }
  .library-switch button.active {
    background: rgba(216, 191, 140, 0.16);
    color: #f3e4c3;
    border-color: rgba(216, 191, 140, 0.52);
    font-weight: 700;
  }
  .filters { gap: 10px; }
  .kind-tabs { gap: 6px; }
  .kind-tabs button {
    border-radius: 999px;
    min-height: 40px;
    padding: 6px 16px;
    background: transparent;
    border-color: transparent;
    color: rgba(244, 239, 230, 0.56);
  }
  .kind-tabs button.active {
    background: linear-gradient(135deg, #efe2c6 0%, #d5b880 100%);
    color: #14110b;
    border-color: #f5ebd5;
    font-weight: 700;
  }
  .filters select {
    background: #14161c;
    border-color: rgba(244, 239, 230, 0.14);
    color: #f4efe6;
  }
  option { background: #14161c; color: #f4efe6; }

  .collection { min-width: 0; }
  .list-area :global(.wh-virtual-list) {
    --wh-gap: 14px;
    scrollbar-color: rgba(216, 191, 140, 0.3) transparent;
  }
  .gallery-card {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: #101218;
    border: 1px solid rgba(244, 239, 230, 0.11);
    border-radius: 15px;
    box-shadow: 0 12px 30px rgba(0, 0, 0, 0.42);
    box-sizing: border-box;
    transition: border-color 180ms ease, box-shadow 200ms ease, transform 200ms cubic-bezier(0.22, 1, 0.36, 1);
  }
  .gallery-card:hover {
    border-color: rgba(216, 191, 140, 0.44);
  }
  .gallery-card.selected {
    border: 2px solid #ecd6a7;
    box-shadow: 0 0 0 3px rgba(216, 191, 140, 0.18), 0 18px 40px rgba(0, 0, 0, 0.58);
  }
  .content-row,
  .content-row.selected {
    position: relative;
    width: 100%;
    height: 100%;
    min-height: 0;
    display: block;
    text-align: left;
    padding: 0;
    border: 0;
    border-radius: 13px;
    background: transparent;
    box-shadow: none;
  }
  .content-row:hover,
  .content-row.selected:hover { background: transparent; border-color: transparent; }
  .gallery-art {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    overflow: hidden;
    border-radius: 0;
    background: #0d0e13;
  }
  .gallery-art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition: transform 320ms ease;
  }
  .gallery-card.selected .gallery-art img { transform: scale(1.04); }
  .row-copy {
    position: absolute;
    inset: auto 0 0 0;
    z-index: 2;
    height: auto;
    padding: 36px 13px 13px;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    gap: 2px;
    box-sizing: border-box;
    background: linear-gradient(180deg, transparent 0%, rgba(8, 9, 13, 0.84) 42%, rgba(7, 8, 12, 0.98) 100%);
  }
  .row-copy small { color: #ecd6a7; font-size: 10.5px; letter-spacing: 0.08em; font-weight: 650; }
  .row-copy strong { color: #faf6ee; font-weight: 700; font-size: 14.5px; text-shadow: 0 2px 8px rgba(0, 0, 0, 0.6); }
  .row-copy > span { color: rgba(244, 239, 230, 0.62); font-size: 11.5px; }
  .card-action {
    position: absolute;
    top: 10px;
    left: 10px;
    right: auto;
    z-index: 3;
    min-height: 32px;
    max-width: calc(100% - 48px);
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 4px 11px;
    background: linear-gradient(135deg, #f3e6cb 0%, #d4b57a 100%) !important;
    color: #14110b !important;
    border: 1px solid #faf1de !important;
    border-radius: 999px !important;
    font-size: 11.5px;
    font-weight: 750;
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.6);
  }
  .collection.single .gallery-card { max-width: 100%; }
  .collection.single .content-row { display: flex; flex-direction: row; align-items: stretch; gap: 20px; padding: 12px; box-sizing: border-box; }
  .collection.single .gallery-art { position: relative; inset: auto; width: min(40%, 390px); flex: none; border-radius: 10px; }
  .collection.single .row-copy { position: relative; inset: auto; height: auto; min-width: 0; flex: 1; justify-content: center; gap: 10px; padding: 14px 20px 70px 0; background: transparent; }
  .collection.single .row-copy strong { font-size: clamp(25px, 3vw, 42px); white-space: normal; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; }
  .collection.single .card-action { top: auto; left: auto; bottom: 22px; right: 24px; min-height: 44px; padding: 8px 18px; font-size: 14px; border-radius: 10px !important; }

  .handheld-shell .primary {
    background: linear-gradient(135deg, #efe2c6 0%, #d5b880 100%);
    color: #14110b;
    border-color: #f5ebd5;
    font-weight: 720;
  }
  .handheld-shell .primary:hover {
    background: linear-gradient(135deg, #f7edd7 0%, #e0c590 100%);
  }

  /* Living full-bleed cinema ambient backdrop behind the entire shell */
  .shell-ambient {
    position: absolute;
    inset: 0;
    z-index: 0;
    pointer-events: none;
    overflow: hidden;
  }
  .shell-ambient img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    transform: scale(1.12);
    filter: blur(52px) saturate(1.25) brightness(0.32);
    opacity: 0.72;
    transition: opacity 420ms ease;
  }
  .shell-ambient::after {
    content: "";
    position: absolute;
    inset: 0;
    background:
      radial-gradient(ellipse 75% 55% at 65% 18%, color-mix(in srgb, var(--hh-accent, #d8bf8c) 18%, transparent), transparent 64%),
      linear-gradient(180deg, rgba(8, 9, 13, 0.72) 0%, rgba(8, 9, 13, 0.84) 55%, rgba(7, 8, 12, 0.96) 100%);
  }
  .header, .body, .hints { position: relative; z-index: 1; }
  .heading-left { display: flex; align-items: center; gap: 16px; min-width: 0; flex-wrap: wrap; }
  .card-fav-badge {
    position: absolute;
    top: 8px;
    right: 8px;
    width: 24px;
    height: 24px;
    display: grid;
    place-items: center;
    border-radius: 999px;
    background: rgba(10, 11, 16, 0.72);
    color: #ff9eb5;
    backdrop-filter: blur(8px);
    z-index: 2;
  }

  /* Live Selected-Work Cinema Inspector Dock in Library */
  .library-spotlight {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 18px;
    padding: 14px 20px;
    border: 1px solid rgba(216, 191, 140, 0.22);
    border-radius: 15px;
    background:
      radial-gradient(circle at 8% 50%, rgba(216, 191, 140, 0.14), transparent 44%),
      rgba(14, 16, 22, 0.88);
    backdrop-filter: blur(20px);
    box-shadow: 0 18px 44px rgba(0, 0, 0, 0.46);
  }
  .spotlight-copy {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .spotlight-meta {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
    font-size: 12px;
    color: rgba(244, 239, 230, 0.62);
  }
  .spotlight-kind {
    padding: 2px 9px;
    border-radius: 999px;
    background: rgba(216, 191, 140, 0.16);
    border: 1px solid rgba(216, 191, 140, 0.34);
    color: #f0dbb0;
    font-weight: 700;
    font-size: 11px;
  }
  .spotlight-fav {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: #ff9eb5;
    font-weight: 600;
  }
  .spotlight-score {
    color: #f2ca7e;
    font-family: var(--font-mono, monospace);
    font-weight: 700;
  }
  .spotlight-title-row {
    display: flex;
    align-items: center;
    gap: 14px;
    min-width: 0;
  }
  .spotlight-title-row h3 {
    margin: 0;
    font-family: "Shippori Mincho", "Noto Serif SC", Georgia, serif;
    font-size: clamp(19px, 1.6vw, 24px);
    font-weight: 640;
    color: #faf6ee;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .spotlight-tags {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }
  .spotlight-tags span {
    padding: 2px 8px;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.06);
    border: 1px solid rgba(255, 255, 255, 0.09);
    font-size: 11px;
    color: rgba(244, 239, 230, 0.72);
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
    min-height: 42px;
    padding: 8px 16px;
    font-size: 13px;
    font-weight: 660;
  }

  /* Illustrated Console Profile Header in Mine */
  .mine-hero {
    position: relative;
    isolation: isolate;
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 16px;
    padding: 20px 24px;
    overflow: hidden;
    border: 1px solid rgba(216, 191, 140, 0.22);
    border-radius: 16px;
    background: linear-gradient(130deg, rgba(16, 18, 25, 0.94), rgba(24, 21, 18, 0.88));
    flex-shrink: 0;
  }
  .mine-hero-art {
    position: absolute;
    right: 0;
    top: 0;
    width: 55%;
    height: 100%;
    object-fit: cover;
    opacity: 0.24;
    mask-image: linear-gradient(90deg, transparent 0%, #000 72%);
    -webkit-mask-image: linear-gradient(90deg, transparent 0%, #000 72%);
    z-index: -1;
  }
  .mine-hero-copy {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .mine-kicker {
    font-family: var(--font-mono, monospace);
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.22em;
    color: #d8bf8c;
  }
  .mine-hero h1 {
    font-family: "Shippori Mincho", "Noto Serif SC", Georgia, serif;
    font-size: clamp(24px, 2.2vw, 34px);
    line-height: 1.05;
    color: #faf6ee;
  }
  .mine-stats-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 16px;
    margin-top: 2px;
  }
  .mine-stat {
    display: flex;
    align-items: baseline;
    gap: 6px;
    padding-right: 16px;
    border-right: 1px solid rgba(244, 239, 230, 0.12);
  }
  .mine-stat:last-child { border-right: 0; padding-right: 0; }
  .mine-stat strong {
    font-family: var(--font-mono, monospace);
    font-size: 20px;
    font-weight: 700;
    color: #faf6ee;
  }
  .mine-stat span { font-size: 12px; color: rgba(244, 239, 230, 0.56); }
  .mine-quick-actions {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  .handheld-shell .mine-pill {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    min-height: 42px;
    padding: 8px 16px;
    border-radius: 10px;
    font-size: 13px;
    font-weight: 660;
    background: rgba(255, 255, 255, 0.06);
    border-color: rgba(244, 239, 230, 0.16);
    color: #f4efe6;
    backdrop-filter: blur(10px);
  }
  .handheld-shell .mine-pill.accent {
    background: linear-gradient(135deg, #f3e6cb 0%, #d4b57a 100%);
    border-color: #faf1de;
    color: #14110b;
  }

  .discover-search-trigger {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 40px;
    padding: 6px 14px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.05);
    border-color: rgba(244, 239, 230, 0.14);
    color: rgba(244, 239, 230, 0.84);
    font-size: 13px;
  }
  .discover-search-trigger kbd {
    min-width: 20px;
    height: 20px;
    line-height: 18px;
    font-size: 11px;
    border-radius: 5px;
    border: 1px solid rgba(216, 191, 140, 0.36);
    background: rgba(216, 191, 140, 0.12);
    color: #f0dbb0;
  }
  .spotlight-thumb {
    width: 48px;
    height: 64px;
    flex: none;
    border-radius: 8px;
    overflow: hidden;
    border: 1px solid rgba(216, 191, 140, 0.28);
    background: #101218;
  }
  .spotlight-thumb img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .mine-top-row {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  .mine-status-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 10px;
    border-radius: 999px;
    background: rgba(110, 231, 183, 0.1);
    border: 1px solid rgba(110, 231, 183, 0.28);
    color: #86efac;
    font-family: var(--font-mono, monospace);
    font-size: 10px;
    font-weight: 650;
  }
  .mine-status-chip i {
    width: 5px;
    height: 5px;
    border-radius: 999px;
    background: #6ee7b7;
    box-shadow: 0 0 8px rgba(110, 231, 183, 0.8);
  }

  .tools {
    flex: 1;
    min-height: 0;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    grid-template-rows: repeat(3, minmax(104px, 1fr));
    align-content: stretch;
  }
  .tools button {
    background: rgba(16, 18, 25, 0.84);
    border-color: rgba(244, 239, 230, 0.1);
    border-radius: 14px;
    box-shadow: 0 10px 26px rgba(0, 0, 0, 0.28);
    color: #f4efe6;
    backdrop-filter: blur(12px);
    transition: border-color 160ms ease, background 160ms ease, transform 180ms ease;
  }
  .tools button:hover {
    background: rgba(24, 27, 37, 0.94);
    border-color: color-mix(in srgb, var(--tile-accent, #d8bf8c) 56%, transparent);
    transform: translateY(-2px);
  }
  .tools .tool-tile {
    display: flex;
    align-items: center;
    gap: 15px;
    min-height: 108px;
    padding: 16px 18px;
    text-align: left;
  }
  .tool-icon {
    width: 48px;
    height: 48px;
    flex: none;
    display: grid;
    place-items: center;
    border: 1px solid color-mix(in srgb, var(--tile-accent, #d8bf8c) 38%, transparent);
    border-radius: 12px;
    background: color-mix(in srgb, var(--tile-accent, #d8bf8c) 12%, transparent);
    color: var(--tile-accent, #e6cfa1);
  }
  .tool-copy { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 4px; }
  .tool-copy strong { color: #faf6ee; font-size: 16px; line-height: 1.3; font-weight: 660; }
  .tools small { margin: 0; color: rgba(244, 239, 230, 0.54); font-size: 13px; }
  .tool-tile > :global(svg:last-child) { color: color-mix(in srgb, var(--tile-accent, #d8bf8c) 68%, transparent); }

  .empty {
    width: min(100%, 720px);
    padding: 28px;
    box-sizing: border-box;
    border: 1px solid rgba(244, 239, 230, 0.1);
    border-radius: 16px;
    background: #13151b;
    color: #f4efe6;
  }
  .empty-symbol { color: #d8bf8c; }
  .empty p, .handheld-shell p { color: rgba(244, 239, 230, 0.56); }

  .hints {
    min-height: 50px;
    background: rgba(10, 11, 15, 0.94);
    border-top: 1px solid rgba(244, 239, 230, 0.08);
    backdrop-filter: blur(18px);
    gap: 18px;
    color: rgba(244, 239, 230, 0.72);
  }
  .hints kbd {
    background: rgba(255, 255, 255, 0.07);
    border: 1px solid rgba(216, 191, 140, 0.34);
    border-radius: 6px;
    color: #f3e4c3;
  }
  .handheld-shell .hints button {
    border: 1px solid rgba(244, 239, 230, 0.12);
    border-radius: 999px;
    min-height: 36px;
    padding: 4px 14px;
    background: rgba(255, 255, 255, 0.04);
    color: #e6cfa1;
  }
  .inner-heading {
    background: #111319;
    color: #f4efe6;
    border-bottom: 1px solid rgba(244, 239, 230, 0.09);
  }

  :global(.handheld-drawer) {
    background: rgba(14, 16, 21, 0.96) !important;
    color: #f4efe6 !important;
    border-left: 1px solid rgba(216, 191, 140, 0.2) !important;
    box-shadow: -24px 0 64px rgba(0, 0, 0, 0.76);
    width: min(520px, 48vw) !important;
  }
  :global(.handheld-drawer button),
  :global(.handheld-drawer select),
  :global(.handheld-drawer input:not([type="range"]):not([type="checkbox"])) {
    color: #f4efe6 !important;
    background: #181b23 !important;
    border: 1px solid rgba(244, 239, 230, 0.16) !important;
    border-radius: 10px;
  }
  :global(.handheld-drawer select option) {
    background: #14161c;
    color: #f4efe6;
  }
  :global(.handheld-drawer button:hover) {
    background: #232734 !important;
    border-color: rgba(216, 191, 140, 0.48) !important;
  }
  .quick-links button:last-child {
    background: linear-gradient(135deg, #f3e6cb 0%, #d4b57a 100%) !important;
    color: #14110b !important;
    border-color: #faf1de !important;
    font-weight: 700;
  }
  :global(.handheld-drawer .v2-drawer__close) {
    width: 44px;
    min-width: 44px;
    min-height: 44px;
    border: 1px solid rgba(244, 239, 230, 0.16);
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.06);
    color: #f4efe6;
  }
  :global(.handheld-drawer .primary) {
    background: linear-gradient(135deg, #efe2c6 0%, #d5b880 100%) !important;
    color: #14110b !important;
    border-color: #f5ebd5 !important;
  }
  .local-results, .album-picks { border-top: 1px solid rgba(244, 239, 230, 0.1); }
  .local-results > span { color: #e6cfa1; font-weight: 680; }
  .local-results small, .album-picks small { color: rgba(244, 239, 230, 0.54); }
  .local-results button, .album-picks button { min-height: 50px; border-radius: 10px; background: #191c24; }

  @media (max-width: 960px) {
    .header { padding: 7px 10px; gap: 6px; }
    .brand, .nav-shoulder, .header-clock, .desktop-exit-btn span { display: none; }
    .handheld-shell .desktop-exit-btn { min-width: var(--hh-target); padding: 0; justify-content: center; }
    .header nav button, .handheld-shell .header nav button { min-width: 0; padding: 6px 11px; }
    .body:not(.inner) { padding: 10px; }
    .gallery-card { border-radius: 10px; }
    .collection.single .content-row { gap: 10px; }
    .collection.single .gallery-art { width: 35%; }
    .collection.single .row-copy { padding: 8px 7px 62px 0; }
    .collection.single .row-copy strong { font-size: 22px; }
    .tools { grid-template-columns: repeat(2, minmax(0, 1fr)); }
    .tools .tool-tile { min-height: 92px; padding: 12px; gap: 10px; }
    .tool-icon { width: 40px; height: 40px; }
    .tool-copy strong { font-size: 15px; }
    .mine-hero { padding: 12px 14px; gap: 10px; }
    .library-spotlight { padding: 10px 14px; gap: 10px; }
    .spotlight-tags { display: none; }
  }
  @media (max-height: 550px) {
    .body:not(.inner) { gap: 5px; }
    .section-heading { min-height: 36px; }
    .collection.single .row-copy { gap: 3px; }
    .collection.single .row-copy strong { font-size: 19px; }
    .collection.single .card-action { bottom: 8px; right: 9px; }
    .mine-hero { display: none; }
  }
</style>
