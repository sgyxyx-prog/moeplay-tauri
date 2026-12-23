<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon from "../../../components/Icon.svelte";
  import MediaModeSwitcher from "../components/MediaModeSwitcher.svelte";
  import type { ContentMode } from "../model";

  interface Props {
    mode: ContentMode;
    searching?: boolean;
    count?: number;
    searchValue?: string;
    searchInput?: HTMLInputElement;
    healthLegacy?: boolean;
    healthOpen?: boolean;
    localOnly?: boolean;
    localCount?: number;
    content?: Snippet;
    onModeChange?: (mode: ContentMode) => void;
    onSearchInput?: (value: string) => void;
    onClearSearch?: () => void;
    onOpenHealth?: () => void;
    onImport?: () => void;
    onToggleLocal?: () => void;
  }

  let {
    mode,
    searching = false,
    count = 0,
    searchValue = "",
    searchInput = $bindable<HTMLInputElement>(),
    healthLegacy = false,
    healthOpen = false,
    localOnly = false,
    localCount = 0,
    content,
    onModeChange,
    onSearchInput,
    onClearSearch,
    onOpenHealth,
    onImport,
    onToggleLocal,
  }: Props = $props();
</script>

<div class="mw-shell" class:mw-shell--browse={!searching && mode !== "index"} data-mode={mode} data-module-style="cinematic" data-testid="switch-home">
  <header class="mw-shell__topline" aria-label="游戏库工具栏">
    {#if searching || mode === "index"}
      <div class="mw-shell__module">
        <strong>游戏库</strong>
        <small>{count}</small>
      </div>
    {/if}
    <label class="mw-shell__search" for="library-search">
      <Icon name="search" size={14} />
      <input id="library-search" bind:this={searchInput} type="search" value={searchValue} oninput={(event) => onSearchInput?.(event.currentTarget.value)} placeholder="搜索游戏" aria-label="搜索游戏库" data-search-scope="home" data-route-search />
      {#if searching}<button type="button" onclick={onClearSearch} aria-label="清空搜索"><Icon name="x" size={13} /></button>{/if}
    </label>
    <div class="mw-shell__utilities">
      <button type="button" class="scope-toggle" class:active={localOnly} aria-pressed={localOnly} onclick={onToggleLocal} title={localOnly ? "正在只显示本地已安装游戏" : "切换为只显示本地已安装游戏"}><Icon name="monitor" size={14}/><span>{localOnly ? `本地 ${localCount}` : "全部"}</span></button>
      <button type="button" class:legacy={healthLegacy} aria-haspopup="dialog" aria-expanded={healthOpen} onclick={onOpenHealth} title="库健康检查"><Icon name="database" size={14}/><span>库健康</span></button>
      <button type="button" class="import-action" onclick={onImport} aria-label="添加游戏" title="导入游戏"><Icon name="plus" size={15}/><span>导入</span></button>
    </div>
  </header>

  <main class="mw-shell__stage">{@render content?.()}</main>

  <footer class="mw-shell__director" aria-label="浏览模式切换">
    <MediaModeSwitcher {mode} onModeChange={onModeChange} compact label="游戏库显示模式" />
  </footer>
</div>

<style>
  .mw-shell {
    position: relative;
    width: 100%;
    height: 100%;
    min-height: 0;
    display: grid;
    grid-template-rows: 42px minmax(0, 1fr);
    overflow: hidden;
    isolation: isolate;
    background: color-mix(in srgb, var(--bg-deep) 74%, transparent);
    color: var(--text-primary);
  }
  .mw-shell--browse {
    grid-template-rows: minmax(0, 1fr);
  }
  .mw-shell::before {
    content: "";
    position: absolute;
    inset: 0;
    z-index: -1;
    pointer-events: none;
    background: var(--bg-deep);
  }
  .mw-shell__topline {
    z-index: 22;
    display: grid;
    grid-template-columns: auto minmax(180px, 1fr) auto;
    align-items: center;
    gap: 20px;
    padding: 0 clamp(20px, 3vw, 40px);
    border-top: 1px solid var(--border);
    border-bottom: 1px solid var(--border);
    background: var(--bg-deep);
  }
  .mw-shell--browse .mw-shell__topline {
    position: absolute;
    top: 16px;
    right: clamp(20px, 3vw, 40px);
    left: auto;
    display: flex;
    align-items: center;
    gap: 18px;
    padding: 0;
    border: 0;
    background: transparent;
    pointer-events: none;
  }
  .mw-shell--browse .mw-shell__topline > * {
    pointer-events: auto;
  }
  .mw-shell__module {
    min-width: 0;
    display: inline-flex;
    align-items: baseline;
    gap: 8px;
  }
  .mw-shell__module strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif;
    font-size: 15px;
    font-weight: 500;
    letter-spacing: 0.01em;
  }
  .mw-shell__module small {
    color: var(--text-muted);
    font-family: var(--v2-font-body, var(--font-ui));
    font-size: 11px;
    font-variant-numeric: tabular-nums;
  }
  .mw-shell__search {
    min-width: 0;
    height: 28px;
    max-width: 320px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 2px;
    border: 0;
    border-bottom: 1px solid color-mix(in srgb, var(--border) 90%, transparent);
    border-radius: 0;
    background: transparent;
    color: var(--text-muted);
    transition: width var(--v2-motion-base, 180ms) var(--v2-ease-standard, ease),
      border-color var(--v2-motion-fast, 120ms) ease,
      opacity var(--v2-motion-fast, 120ms) ease;
  }
  .mw-shell--browse .mw-shell__search {
    position: absolute;
    width: 1px;
    height: 1px;
    margin: -1px;
    padding: 0;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border: 0;
    opacity: 0;
    pointer-events: none;
  }
  .mw-shell--browse .mw-shell__search:focus-within {
    position: static;
    width: 210px;
    height: 28px;
    margin: 0;
    padding: 0 2px;
    overflow: visible;
    clip: auto;
    white-space: normal;
    border: 0;
    border-bottom: 1px solid var(--text-primary);
    background: transparent;
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
    box-shadow: none;
    opacity: 1;
    pointer-events: auto;
  }
  .mw-shell__search:focus-within {
    border-bottom-color: var(--text-primary);
    color: var(--text-primary);
  }
  .mw-shell__search input {
    min-width: 0;
    flex: 1;
    border: 0;
    outline: 0;
    background: transparent;
    color: var(--text-primary);
    font: 400 12.5px/1 var(--v2-font-body, var(--font-ui));
  }
  .mw-shell__search input::placeholder {
    color: var(--text-muted);
  }
  .mw-shell__search button {
    display: grid;
    place-items: center;
    border: 0;
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }
  .mw-shell__utilities {
    display: inline-flex;
    align-items: center;
    gap: 18px;
  }
  .mw-shell--browse .mw-shell__utilities {
    padding: 0;
    border: 0;
    border-radius: 0;
    background: transparent;
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
    box-shadow: none;
  }
  .mw-shell__utilities button {
    height: 28px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    padding: 0 1px;
    border: 0;
    border-bottom: 1px solid transparent;
    border-radius: 0;
    background: transparent;
    color: color-mix(in srgb, var(--text-primary) 72%, transparent);
    font: 400 12px/1 var(--v2-font-body, var(--font-ui));
    letter-spacing: 0.02em;
    cursor: pointer;
    white-space: nowrap;
    transition: color var(--v2-motion-fast, 120ms) ease, border-color var(--v2-motion-fast, 120ms) ease;
  }
  .mw-shell__utilities button:hover {
    color: var(--text-primary);
    border-bottom-color: color-mix(in srgb, var(--text-primary) 55%, transparent);
  }
  .mw-shell__utilities button.legacy {
    color: var(--text-muted);
  }
  .mw-shell__utilities button.scope-toggle.active {
    color: var(--accent);
    border-bottom-color: var(--accent);
  }
  .mw-shell__utilities button.import-action {
    color: var(--text-primary);
  }
  .mw-shell__utilities button.import-action:hover {
    border-bottom-color: var(--text-primary);
  }
  .mw-shell__utilities button:focus-visible {
    outline: 1px solid var(--text-primary);
    outline-offset: 4px;
  }
  .mw-shell__stage {
    position: relative;
    grid-row: 1 / -1;
    min-height: 0;
    overflow: hidden;
  }
  .mw-shell:not(.mw-shell--browse) .mw-shell__stage {
    grid-row: 2;
  }
  .mw-shell__director {
    position: absolute;
    left: 50%;
    bottom: 20px;
    z-index: 26;
    transform: translateX(-50%);
    max-width: calc(100% - 32px);
    pointer-events: auto;
  }
  .mw-shell__director :global(.mw-mode-switcher) {
    width: auto;
    min-width: 0;
    min-height: 0;
    border: 0;
    border-radius: 0;
    background: transparent;
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
    box-shadow: none;
  }
  @media (max-width: 980px) {
    .mw-shell--browse .mw-shell__search:focus-within { width: 180px; }
    .mw-shell__utilities { gap: 12px; }
    .mw-shell__utilities button span { display: none; }
    .mw-shell__utilities button { width: 26px; padding: 0; }
  }
  @media (max-width: 700px) {
    .mw-shell:not(.mw-shell--browse) { grid-template-rows: auto minmax(0, 1fr); }
    .mw-shell:not(.mw-shell--browse) .mw-shell__topline {
      grid-template-columns: 1fr auto;
      padding: 8px 16px;
      gap: 8px;
    }
    .mw-shell:not(.mw-shell--browse) .mw-shell__search { grid-column: 1 / -1; grid-row: 2; max-width: none; }
    .mw-shell--browse .mw-shell__topline { top: 12px; right: 16px; left: 16px; justify-content: flex-end; }
    .mw-shell--browse .mw-shell__search:focus-within { flex: 1; width: auto; max-width: 180px; }
    .mw-shell__director { bottom: 14px; }
  }
  @media (prefers-reduced-motion: reduce) {
    .mw-shell__search, .mw-shell__utilities button { transition: none; }
  }
  :global([data-motion="reduce"]) .mw-shell__search,
  :global([data-motion="reduce"]) .mw-shell__utilities button { transition: none; }
</style>
