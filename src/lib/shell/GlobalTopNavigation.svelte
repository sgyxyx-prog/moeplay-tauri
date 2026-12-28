<script module lang="ts">
  export interface GlobalTopNavigationItem {
    id: string;
    label: string;
    view: string;
    ariaLabel?: string;
    icon?: string;
    shortcut?: string;
  }

  export interface GlobalTopNavigationProps {
    currentView: string;
    contentItems: readonly GlobalTopNavigationItem[];
    onNavigate: (view: string) => void;
    onSearch: () => void;
    onStatus: () => void;
    onTools: () => void;
    onSettings: () => void;
    onToggleFullscreen: () => void;
    onBigPicture: () => void;
    onHandheld?: () => void;
    windowFullscreen: boolean;
    toolsOpen: boolean;
    taskActiveCount: number;
    taskFailedCount: number;
    updateAvailableVersion?: string | null;
    onOpenUpdate?: () => void;
  }
</script>

<script lang="ts">
  import Icon from "../components/Icon.svelte";
  import { i18n } from "../stores/i18n.svelte";

  let {
    currentView,
    contentItems,
    onNavigate,
    onSearch,
    onStatus,
    onTools,
    onSettings,
    onToggleFullscreen,
    onBigPicture,
    onHandheld,
    windowFullscreen,
    toolsOpen,
    taskActiveCount,
    taskFailedCount,
    updateAvailableVersion = null,
    onOpenUpdate,
  }: GlobalTopNavigationProps = $props();

  let menuOpen = $state(false);

  // i18n 接线：内容模块标签走 menu.* 词条，未收录的模块回退到路由自带文案。
  const MENU_KEY_BY_ID: Record<string, string> = {
    home: "menu.games",
    records: "menu.records",
    anime: "menu.anime",
    comic: "menu.comic",
    novel: "menu.novel",
  };

  function itemLabel(item: GlobalTopNavigationItem): string {
    const key = MENU_KEY_BY_ID[item.id];
    return key ? i18n.t(key) : item.label;
  }

  const currentItem = $derived(
    contentItems.find((item) => item.view === currentView),
  );
  const statusTotal = $derived(taskActiveCount + taskFailedCount);
  const hasTaskActivity = $derived(statusTotal > 0);
  const hasFailures = $derived(taskFailedCount > 0);

  function navigate(view: string) {
    menuOpen = false;
    onNavigate(view);
  }

  function closeMenu() {
    menuOpen = false;
  }

  function handleNavKeydown(event: KeyboardEvent) {
    if (event.key === "Escape" && menuOpen) {
      event.preventDefault();
      closeMenu();
      document.getElementById("global-top-navigation-menu-toggle")?.focus();
    }
  }
</script>

<svelte:window onkeydown={handleNavKeydown} />

<header class="top-navigation" data-current-view={currentView}>
  <a class="brand" href="#main-content" aria-label="萌游，跳到主要内容">
    <span class="brand-type">萌游</span>
  </a>

  <nav class="content-navigation" aria-label="主要模块">
    <div class="desktop-content-items">
      {#each contentItems as item, idx (item.id)}
        <button
          type="button"
          class="content-link"
          data-nav-view={item.view}
          data-gamepad-nav-right={idx === contentItems.length - 1
            ? (updateAvailableVersion && onOpenUpdate ? '[data-nav-action="update"]' : '[data-nav-action="search"]')
            : undefined}
          class:active={item.view === currentView}
          aria-label={item.ariaLabel ?? `打开${itemLabel(item)}`}
          aria-current={item.view === currentView ? "page" : undefined}
          onclick={() => navigate(item.view)}
        >
          <span>{itemLabel(item)}</span>
        </button>
      {/each}
    </div>

    <div class="compact-content-items">
      <button
        id="global-top-navigation-menu-toggle"
        type="button"
        class="current-module"
        aria-label="切换主要模块"
        aria-haspopup="menu"
        aria-expanded={menuOpen}
        aria-controls="global-top-navigation-menu"
        onclick={() => (menuOpen = !menuOpen)}
      >
        <span class="current-label">{currentItem ? itemLabel(currentItem) : "导航"}</span>
        <Icon name="chevronDown" size={14} stroke={1.6} />
      </button>

      {#if menuOpen}
        <div id="global-top-navigation-menu" class="module-menu" role="menu" aria-label="选择主要模块">
          {#each contentItems as item (item.id)}
            <button
              type="button"
              role="menuitem"
              data-nav-view={item.view}
              class="module-menu-item"
              class:active={item.view === currentView}
              aria-current={item.view === currentView ? "page" : undefined}
              onclick={() => navigate(item.view)}
            >
              <span>{itemLabel(item)}</span>
              {#if item.view === currentView}<span class="menu-state">当前</span>{/if}
            </button>
          {/each}
        </div>
      {/if}
    </div>
  </nav>

  <div class="utility-navigation" aria-label="全局功能">
    {#if updateAvailableVersion && onOpenUpdate}
      <button
        type="button"
        class="utility-button update-pill-button"
        data-nav-action="update"
        data-gamepad-nav-left=".desktop-content-items .content-link:last-of-type"
        aria-label={`发现新版本 ${updateAvailableVersion}，点击更新`}
        title={`发现新版本 v${updateAvailableVersion}`}
        onclick={onOpenUpdate}
      >
        <Icon name="download" size={14} stroke={1.8} />
        <span class="utility-label">更新 v{updateAvailableVersion}</span>
      </button>
    {/if}

    <button
      type="button"
      class="utility-button search-button"
      data-nav-action="search"
      data-gamepad-nav-left={updateAvailableVersion && onOpenUpdate ? '[data-nav-action="update"]' : ".desktop-content-items .content-link:last-of-type"}
      aria-label="全局搜索"
      title="搜索 (/ 或 Ctrl+K)"
      onclick={onSearch}
    >
      <Icon name="search" size={14} stroke={1.6} />
      <span class="utility-label search-placeholder">搜索</span>
    </button>

    <button
      type="button"
      class="utility-button status-button"
      data-nav-action="status"
      class:has-activity={hasTaskActivity}
      class:has-failures={hasFailures}
      aria-label={`任务状态：进行中 ${taskActiveCount}，失败 ${taskFailedCount}`}
      title={hasTaskActivity ? `进行中 ${taskActiveCount} · 失败 ${taskFailedCount}` : "任务状态"}
      onclick={onStatus}
    >
      <span class="status-dot" aria-hidden="true"></span>
      {#if hasTaskActivity}
        <span class="task-count" aria-hidden="true">{statusTotal > 99 ? "99+" : statusTotal}</span>
      {:else}
        <span class="utility-label sr-compact">状态</span>
      {/if}
    </button>

    <button id="system-dock-tools" type="button" class="utility-button" data-nav-action="tools" aria-label="打开工具抽屉" title="工具" aria-expanded={toolsOpen} aria-controls="tools-drawer" onclick={onTools}>
      <Icon name="grid" size={16} stroke={1.7} />
      <span class="utility-label">工具</span>
    </button>

    <button type="button" class="utility-button mode-button fullscreen-button" data-nav-action="fullscreen" class:active={windowFullscreen} aria-pressed={windowFullscreen} aria-label={windowFullscreen ? "退出应用全屏" : "进入应用全屏"} title={windowFullscreen ? "退出应用全屏" : "进入应用全屏"} onclick={onToggleFullscreen}>
      <Icon name={windowFullscreen ? "shrink" : "maximize"} size={16} stroke={1.7} />
      <span class="utility-label">全屏</span>
    </button>

    <button type="button" class="utility-button mode-button" data-nav-action="big-picture" aria-label="进入大屏模式" title="大屏模式" onclick={onBigPicture}>
      <Icon name="tv" size={16} stroke={1.7} />
      <span class="utility-label">大屏</span>
    </button>

    {#if onHandheld}
      <button type="button" class="utility-button mode-button" data-nav-action="handheld" aria-label="进入 Windows 掌机模式" title="掌机模式" onclick={onHandheld}>
        <Icon name="gamepad" size={16} stroke={1.7} />
        <span class="utility-label">掌机</span>
      </button>
    {/if}

    <button type="button" class="utility-button settings-button" data-nav-action="settings" aria-label="打开设置" title={i18n.t("menu.settings")} onclick={onSettings}>
      <Icon name="gear" size={16} stroke={1.7} />
      <span class="utility-label">{i18n.t("menu.settings")}</span>
    </button>
  </div>
</header>

{#if menuOpen}
  <button class="menu-scrim" type="button" aria-label="关闭模块菜单" onclick={closeMenu}></button>
{/if}

<style>
  .top-navigation {
    --nav-ink: var(--text-primary);
    --nav-muted: var(--text-secondary);
    --nav-dim: var(--text-muted);
    --nav-line: var(--border);
    --nav-line-strong: var(--border-hover);
    --nav-accent: var(--accent);
    position: relative;
    z-index: 50;
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: center;
    gap: clamp(16px, 2.4vw, 32px);
    width: 100%;
    height: 100%;
    min-height: 60px;
    margin: 0;
    padding: 0 clamp(24px, 3.2vw, 48px);
    border: 0;
    border-bottom: 1px solid color-mix(in srgb, var(--nav-ink) 10%, transparent);
    border-radius: 0;
    background: linear-gradient(
      180deg,
      color-mix(in srgb, var(--bg-void, #080809) 92%, transparent) 0%,
      color-mix(in srgb, var(--bg-deep, #0b0b0c) 82%, transparent) 100%
    );
    backdrop-filter: blur(22px) saturate(140%);
    -webkit-backdrop-filter: blur(22px) saturate(140%);
    box-shadow: 0 1px 0 rgba(0, 0, 0, 0.35);
    color: var(--nav-ink);
    font-family: var(--v2-font-body, var(--font-ui));
    box-sizing: border-box;
  }

  .brand {
    min-width: 0;
    display: inline-flex;
    align-items: center;
    color: var(--nav-ink);
    text-decoration: none;
    white-space: nowrap;
  }

  .brand-type {
    font-family: var(--v2-font-heading, var(--v2-font-serif-reading, Georgia, serif));
    font-size: 16px;
    font-weight: 500;
    letter-spacing: 0.14em;
    line-height: 1;
  }

  .content-navigation {
    position: relative;
    min-width: 0;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .desktop-content-items {
    display: inline-flex;
    align-items: center;
    gap: clamp(20px, 2.4vw, 34px);
    padding: 0;
    border: 0;
    border-radius: 0;
    background: transparent;
  }

  .content-link,
  .utility-button,
  .current-module,
  .module-menu-item {
    appearance: none;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }

  .content-link {
    position: relative;
    min-height: 34px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0 8px;
    border: 0;
    border-radius: 3px;
    background: transparent;
    color: var(--nav-ink);
    opacity: 0.64;
    font-size: 13.5px;
    font-weight: 450;
    letter-spacing: 0.05em;
    white-space: nowrap;
    transition: opacity var(--v2-motion-fast, 120ms) var(--v2-ease-standard, ease), background-color 140ms ease, color 140ms ease;
  }

  .content-link:hover {
    opacity: 0.96;
    background: color-mix(in srgb, var(--nav-ink) 6%, transparent);
  }

  .content-link.active {
    opacity: 1;
    font-weight: 550;
  }

  .content-link.active::after {
    content: "";
    position: absolute;
    left: 50%;
    bottom: 1px;
    width: 20px;
    height: 2px;
    border-radius: 1px;
    background: var(--nav-accent, currentColor);
    box-shadow: 0 0 10px color-mix(in srgb, var(--nav-accent, currentColor) 55%, transparent);
    transform: translateX(-50%);
  }

  .utility-navigation {
    min-width: 0;
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: clamp(6px, 0.9vw, 12px);
  }

  .utility-button {
    position: relative;
    min-height: 32px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    padding: 0 9px;
    border: 1px solid transparent;
    border-radius: 3px;
    background: transparent;
    color: var(--nav-ink);
    opacity: 0.78;
    font-size: 12px;
    font-weight: 450;
    white-space: nowrap;
    transition: opacity var(--v2-motion-fast, 120ms) var(--v2-ease-standard, ease), background-color 140ms ease, border-color 140ms ease;
  }

  .utility-button:hover {
    opacity: 1;
    background: color-mix(in srgb, var(--nav-ink) 8%, transparent);
    border-color: color-mix(in srgb, var(--nav-ink) 12%, transparent);
  }

  .fullscreen-button.active {
    opacity: 1;
  }

  .fullscreen-button.active::after {
    content: "";
    position: absolute;
    left: 50%;
    bottom: 2px;
    width: 12px;
    height: 1px;
    background: currentColor;
    transform: translateX(-50%);
  }

  .utility-label {
    font-size: 12px;
    font-weight: 450;
    letter-spacing: 0.04em;
  }

  .update-pill-button {
    padding: 4px 10px;
    border-radius: 999px;
    border: 1px solid rgba(216, 191, 140, 0.42);
    background: rgba(216, 191, 140, 0.14);
    color: #f3e4c3;
    opacity: 0.96;
  }

  .update-pill-button:hover {
    background: rgba(216, 191, 140, 0.24);
    border-color: #e6cfa1;
    color: #fff8ea;
  }

  .search-button {
    min-width: auto;
    justify-content: center;
    gap: 5px;
    margin: 0;
    padding: 0 2px;
    border: 0;
    border-radius: 0;
    background: transparent;
    color: var(--nav-ink);
  }

  .search-placeholder {
    text-align: left;
    font-size: 12px;
    font-weight: 450;
  }

  .status-button {
    min-width: 18px;
    padding: 0 2px;
    gap: 5px;
  }

  .status-dot {
    width: 5px;
    height: 5px;
    border-radius: 999px;
    background: currentColor;
    opacity: 0.65;
    transition: background var(--v2-motion-fast, 120ms) ease, opacity var(--v2-motion-fast, 120ms) ease;
  }

  .status-button.has-activity {
    opacity: 0.92;
  }

  .status-button.has-activity .status-dot {
    background: var(--v2-color-success, var(--nav-accent));
    opacity: 1;
  }

  .status-button.has-failures {
    color: var(--v2-color-danger, var(--nav-accent));
    opacity: 1;
  }

  .status-button.has-failures .status-dot {
    background: var(--v2-color-danger, var(--nav-accent));
    opacity: 1;
  }

  .task-count {
    font-size: 11px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    line-height: 1;
  }

  .sr-compact {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  .compact-content-items { display: none; }
  .menu-scrim { display: none; }

  :is(.brand, .content-link, .utility-button, .current-module, .module-menu-item):focus-visible {
    outline: none;
    opacity: 1;
    box-shadow: var(--v2-focus-ring, 0 0 0 1px var(--nav-ink));
  }

  @media (max-width: 1180px) {
    .top-navigation {
      gap: 14px;
      padding-inline: 24px;
    }
    .desktop-content-items { gap: 18px; }
    .utility-navigation { gap: 12px; }
    .utility-button:not(.search-button):not(.status-button) .utility-label { display: none; }
  }

  @media (max-width: 760px) {
    .top-navigation {
      grid-template-columns: auto minmax(88px, 1fr) auto;
      gap: 10px;
      width: 100%;
      height: 56px;
      margin: 0;
      padding: 0 16px;
      border: 0;
      border-radius: 0;
      box-shadow: none;
    }

    .brand-type { font-size: 15px; letter-spacing: 0.1em; }
    .desktop-content-items { display: none; }
    .compact-content-items { display: flex; align-items: center; justify-content: center; width: 100%; height: 100%; }

    .current-module {
      height: 36px;
      display: inline-flex;
      align-items: center;
      gap: 6px;
      padding: 0 6px;
      border: 0;
      border-radius: 0;
      text-align: center;
    }

    .current-label { font-size: 13px; font-weight: 500; letter-spacing: 0.04em; }
    .current-module :global(svg) { transition: transform 150ms ease; opacity: 0.7; }
    .current-module[aria-expanded="true"] :global(svg) { transform: rotate(180deg); }

    .module-menu {
      position: fixed;
      top: 56px;
      left: 16px;
      z-index: 98;
      width: min(220px, calc(100vw - 32px));
      border: 1px solid var(--nav-line);
      border-radius: 2px;
      background: var(--bg-deep);
      box-shadow: none;
      overflow: hidden;
    }

    .module-menu-item {
      width: 100%;
      min-height: 44px;
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
      padding: 0 16px;
      border-bottom: 1px solid var(--nav-line);
      color: var(--nav-ink);
      opacity: 0.72;
      text-align: left;
      font-size: 13px;
      letter-spacing: 0.04em;
    }

    .module-menu-item:last-child { border-bottom: 0; }
    .module-menu-item:hover, .module-menu-item.active {
      opacity: 1;
    }
    .menu-state { font-size: 11px; opacity: 0.65; }

    .utility-label { display: none; }
    .utility-button { min-width: 28px; padding: 0; }

    .menu-scrim {
      position: fixed;
      inset: 56px 0 0;
      z-index: 94;
      display: block;
      width: 100%;
      border: 0;
      background: color-mix(in srgb, var(--bg-deep) 60%, transparent);
      cursor: default;
    }
  }

  @media (max-width: 470px) {
    .utility-navigation { gap: 8px; }
    .utility-button, .search-button { min-width: 26px; }
  }

  @media (prefers-reduced-motion: reduce) {
    .content-link, .utility-button, .status-dot, .current-module :global(svg) { transition: none; }
  }

  :global([data-motion="reduce"]) .content-link,
  :global([data-motion="reduce"]) .utility-button,
  :global([data-motion="reduce"]) .status-dot,
  :global([data-motion="reduce"]) .current-module :global(svg) { transition: none; }

  @media (forced-colors: active) {
    .top-navigation, .module-menu { border-color: CanvasText; background: Canvas; }
    .content-link.active { outline: 1px solid Highlight; }
  }
</style>



