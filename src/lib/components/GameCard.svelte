<script lang="ts">
  import { gameStore } from "../stores/games.svelte";
  import { uiStore } from "../stores/ui.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import { navigateTo, openOverlay, closeOverlay } from "../stores/router.svelte";
  import type { Game } from "../stores/games.svelte";
  import { fileSrc } from "../utils";
  import {
    coverOf,
    developerOf,
    gameCompletionStatus,
    gameRating,
    releaseYearOf,
    tagsOf,
  } from "../utils/game";
  import { focusTrap } from "../actions/a11y/focusTrap";
  import { portal } from "../actions/portal";
  import { MediaCard } from "./ui-v2";
  import Icon from "./Icon.svelte";

  let {
    game,
    selected: selectedProp,
    disabled = false,
    loading = false,
    itemRole,
  }: {
    game: Game;
    selected?: boolean;
    disabled?: boolean;
    loading?: boolean;
    itemRole?: "listitem" | "gridcell" | "article" | "none";
  } = $props();

  let hostEl = $state<HTMLDivElement>();
  let interactiveEl = $state<HTMLElement>();
  let deleteTrigger = $state<HTMLButtonElement>();
  let deleteOpen = $state(false);
  let deleteLoading = $state(false);
  let favoriteLoading = $state(false);

  const statusLabels: Record<string, string> = {
    playing: "游玩中",
    completed: "已通关",
    on_hold: "搁置",
    dropped: "已放弃",
    plan_to_play: "计划中",
    replaying: "重温中",
    not_started: "未开始",
  };
  const statusIcons: Record<string, string> = {
    playing: "play",
    completed: "check",
    on_hold: "chevronDown",
    dropped: "x",
    plan_to_play: "star",
    replaying: "refresh",
    not_started: "circle",
  };

  const focusKey = $derived(`game-card-${game.id}`);
  const monogram = $derived((game.name?.trim()?.[0] ?? "?").toUpperCase());
  const monogramTone = $derived.by(() => {
    const src = `${game.id || ""}:${game.name || ""}`;
    let h = 0;
    for (let i = 0; i < src.length; i += 1) h = ((h << 5) - h + src.charCodeAt(i)) | 0;
    return Math.abs(h) % 6;
  });
  const coverSource = $derived(coverOf(game));
  const imageSource = $derived(coverSource ? (fileSrc(coverSource) ?? coverSource) : undefined);
  const completionStatus = $derived(gameCompletionStatus(game));
  const showStatusBadge = $derived(Boolean(statusLabels[completionStatus]));
  const developer = $derived(developerOf(game));
  const year = $derived(releaseYearOf(game));
  const subtitle = $derived([developer && developer !== "未知社团" ? developer : "", year ? String(year) : ""].filter(Boolean).join(" · "));
  const rating = $derived(gameRating(game));
  const tags = $derived(tagsOf(game));
  const isNsfw = $derived(tags.some((tag) => /^(nsfw|18\+|r-?18|adult|成人|エロ|エロゲ)$/i.test(tag.trim())));
  const nsfwMode = $derived(settingsStore.settings.nsfw_display_mode ?? "show");
  const inSelectionMode = $derived(gameStore.selectionMode);
  const isSelected = $derived(selectedProp ?? gameStore.isSelected(game.id));
  const isList = $derived(uiStore.viewMode === "list");
  const displaySubtitle = $derived(isList || !imageSource ? (subtitle || undefined) : (year ? String(year) : undefined));
  const resolvedItemRole = $derived(itemRole ?? (isList ? "listitem" : "gridcell"));
  const deleteOverlayId = $derived(`delete-game-${game.id}`);

  $effect(() => {
    const node = interactiveEl;
    if (!node) return;
    node.dataset.focusKey = focusKey;
    node.dataset.gameId = game.id;
  });

  $effect(() => {
    if (!deleteOpen) return;
    openOverlay(
      { id: deleteOverlayId, kind: "dialog", returnFocusKey: focusKey },
      () => { deleteOpen = false; },
    );
    return () => closeOverlay(deleteOverlayId);
  });

  function activate(event: MouseEvent) {
    if (inSelectionMode || event.ctrlKey || event.metaKey) {
      gameStore.toggleSelection(game.id);
      return;
    }

    gameStore.selectGame(game.id);
    uiStore.libraryMode = "all";
    navigateTo("game-detail", {
      entity: { kind: "game", id: game.id },
      focus: "start",
    });
  }

  function handleHostKeydown(event: KeyboardEvent) {
    if (event.shiftKey && event.key === "Delete" && !disabled && !loading) {
      event.preventDefault();
      event.stopPropagation();
      openDeleteDialog();
    }
  }

  async function toggleFavorite(event: MouseEvent) {
    event.stopPropagation();
    if (favoriteLoading) return;
    favoriteLoading = true;
    try {
      await gameStore.toggleFavorite(game.id);
    } catch (error) {
      uiStore.notify(`收藏操作失败：${error}`, "error");
    } finally {
      favoriteLoading = false;
    }
  }

  function openDeleteDialog(event?: MouseEvent) {
    event?.stopPropagation();
    if (deleteLoading) return;
    deleteOpen = true;
  }

  function closeDeleteDialog() {
    if (deleteLoading) return;
    deleteOpen = false;
  }

  async function confirmDelete() {
    if (deleteLoading) return;
    deleteLoading = true;
    try {
      await gameStore.deleteGame(game.id);
      deleteOpen = false;
      uiStore.notify(`已删除 ${game.name}`, "success");
    } catch (error) {
      uiStore.notify(`删除失败：${error}`, "error");
    } finally {
      deleteLoading = false;
    }
  }
</script>

<svelte:window onkeydown={(event) => {
  if (hostEl?.contains(document.activeElement)) handleHostKeydown(event);
}} />

<div
  bind:this={hostEl}
  class="game-card-host"
  class:game-card-host--list={isList}
  data-testid={`game-card-${game.id}`}
>
  {#snippet badges()}
    {#if inSelectionMode}
      <span class="select-check" class:checked={isSelected} aria-label={isSelected ? "已选择" : "未选择"}>
        {#if isSelected}<Icon name="check" size={14} />{/if}
      </span>
    {:else if showStatusBadge}
      <span class="status-badge" title={statusLabels[completionStatus]}>
        <Icon name={statusIcons[completionStatus] || "diamond"} size={12} />
        <span class="sr-only">{statusLabels[completionStatus]}</span>
      </span>
    {/if}
    {#if !imageSource}
      <span class={`cover-monogram cover-monogram--tone-${monogramTone}`} aria-hidden="true">
        <span class="cover-monogram__glyph">{monogram}</span>
        <span class="cover-monogram__label">{year ? `${year}` : "ARCHIVE"}</span>
      </span>
    {/if}
    {#if isNsfw && nsfwMode !== "show"}
      <span class="nsfw-shield" data-mode={nsfwMode}>NSFW</span>
    {/if}
  {/snippet}

  {#snippet meta()}
    {#if rating > 0}
      <span class="rating">{rating.toFixed(1)}</span>
    {/if}
    {#if tags.length > 0}<span class="tag">{tags[0]}</span>{/if}
  {/snippet}

  {#snippet actions()}
    {#if !inSelectionMode}
      <button
        type="button"
        class="card-action favorite"
        data-gamepad-secondary-action
        data-gamepad-activate={game.favorite ? "取消收藏" : "收藏"}
        class:active={game.favorite}
        disabled={favoriteLoading || disabled || loading}
        aria-label={game.favorite ? `取消收藏 ${game.name}` : `收藏 ${game.name}`}
        aria-busy={favoriteLoading}
        title={game.favorite ? "取消收藏" : "收藏"}
        onclick={toggleFavorite}
      >
        <Icon name={game.favorite ? "heartFill" : "heart"} size={14} />
      </button>
      <button
        bind:this={deleteTrigger}
        type="button"
        class="card-action delete"
        disabled={deleteLoading || disabled || loading}
        aria-label={`删除 ${game.name}`}
        aria-haspopup="dialog"
        aria-expanded={deleteOpen}
        title="删除游戏"
        onclick={openDeleteDialog}
      >
        <Icon name="trash" size={14} />
      </button>
    {/if}
  {/snippet}

  <MediaCard
    title={game.name}
    subtitle={displaySubtitle}
    imageSrc={imageSource}
    imageAlt={imageSource ? game.name : ""}
    onActivate={activate}
    badges={badges}
    meta={meta}
    actions={actions}
    variant={isList ? "landscape" : "poster"}
    density={uiStore.viewMode === "compact" ? "compact" : "comfortable"}
    selected={isSelected}
    {disabled}
    {loading}
    gamepadActivateLabel={inSelectionMode ? (isSelected ? "取消选择" : "选择") : "打开档案"}
    ariaLabel={inSelectionMode ? `${isSelected ? "取消选择" : "选择"} ${game.name}` : `打开 ${game.name} 详情`}
    itemRole={resolvedItemRole}
    class={`game-card ${isList ? "game-card--list" : ""} ${!imageSource ? "game-card--no-cover" : ""} ${isNsfw && nsfwMode === "blur" ? "game-card--blur" : ""} ${isNsfw && nsfwMode === "hide" ? "game-card--hidden-cover" : ""}`}
    bind:interactiveRef={interactiveEl}
  />

  {#if deleteOpen}
    <div class="delete-dialog-root" data-testid={`delete-dialog-${game.id}`} use:portal>
      <button class="delete-dialog-backdrop" type="button" tabindex="-1" data-gamepad-skip="true" aria-label="取消删除" onclick={closeDeleteDialog}></button>
      <dialog
        open
        class="delete-dialog"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby={`delete-title-${game.id}`}
        aria-describedby={`delete-description-${game.id}`}
        aria-busy={deleteLoading}
        tabindex="-1"
        use:focusTrap={{
          initialFocus: "[data-safe-cancel]",
          returnFocus: () => deleteTrigger,
          closeOnEscape: true,
          onEscape: closeDeleteDialog,
        }}
      >
        <span class="delete-dialog-icon" aria-hidden="true"><Icon name="trash" size={24} /></span>
        <div>
          <h2 id={`delete-title-${game.id}`}>从游戏库删除？</h2>
          <p id={`delete-description-${game.id}`}>
            将移除「{game.name}」的库记录，但不会删除本地游戏文件。此操作无法在应用内撤销。
          </p>
        </div>
        <footer>
          <button type="button" class="safe-cancel" data-safe-cancel disabled={deleteLoading} onclick={closeDeleteDialog}>取消</button>
          <button type="button" class="danger-confirm" disabled={deleteLoading} aria-busy={deleteLoading} onclick={confirmDelete}>
            {deleteLoading ? "正在删除…" : "确认删除"}
          </button>
        </footer>
      </dialog>
    </div>
  {/if}
</div>

<style>
  .game-card-host { min-width: 0; }
  .game-card-host--list { min-height: 5.75rem; }

  :global(.game-card.v2-media-card) {
    --v2-media-card-accent: var(--text-primary);
    position: relative;
    min-height: 0;
    border: 0;
    border-radius: 0;
    background: transparent;
    box-shadow: none;
    overflow: visible;
    transition: opacity 160ms ease;
  }
  :global(.game-card:not(.game-card--list).v2-media-card) {
    display: flex;
    flex-direction: column;
    width: 100%;
    height: auto;
  }
  :global(.game-card.v2-media-card:hover) {
    border-color: transparent;
    box-shadow: none;
  }
  :global(.game-card.v2-media-card.is-selected) {
    border-color: transparent;
    box-shadow: none;
  }
  :global(.game-card:not(.game-card--list).v2-media-card.is-selected .v2-media-card__media) {
    outline: 1.5px solid var(--text-primary);
    outline-offset: 2px;
  }
  :global(.game-card:not(.game-card--list) .v2-media-card__primary) {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
    width: 100%;
    height: auto;
    min-height: 0;
    padding: 0;
    border: 0;
    background: transparent;
    text-align: left;
  }
  :global(.game-card:not(.game-card--list) .v2-media-card__media) {
    position: relative;
    width: 100%;
    height: auto;
    aspect-ratio: 2 / 3;
    overflow: hidden;
    border: 0;
    border-radius: 2px;
    background: var(--bg-card);
    box-shadow: 0 2px 10px rgba(0, 0, 0, 0.22);
    transition: opacity 180ms ease, box-shadow 180ms ease;
  }
  :global(html[data-theme-pack="shift-editorial"] .game-card:not(.game-card--list) .v2-media-card__media) {
    box-shadow: 0 0 0 1px rgba(26, 24, 22, 0.08);
  }
  :global(.game-card .v2-media-card__media img) {
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition: transform 280ms cubic-bezier(0.22, 1, 0.36, 1), opacity 180ms ease;
  }
  :global(.game-card:not(.game-card--list):hover .v2-media-card__media img) {
    transform: scale(1.02);
    opacity: 0.94;
  }
  :global(.game-card:not(.game-card--list) .v2-media-card__badges) {
    position: absolute;
    inset: 0;
    padding: 8px;
    align-items: flex-start;
    align-content: flex-start;
    pointer-events: none;
  }
  :global(.game-card:not(.game-card--list) .status-badge) {
    display: none;
  }
  :global(.game-card:not(.game-card--list) .v2-media-card__copy) {
    position: static;
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 3px 0;
    min-width: 0;
    min-height: 0;
    padding: 0 1px;
    border: 0;
    background: transparent;
    color: var(--text-primary);
  }
  :global(.game-card .v2-media-card__copy h3) {
    flex: 1 0 100%;
    min-width: 0;
    max-width: 100%;
    margin: 0;
    overflow: hidden;
    color: var(--text-primary);
    font-size: 13px;
    font-weight: 500;
    line-height: 1.3;
    letter-spacing: 0.005em;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  :global(.game-card .v2-media-card__subtitle) {
    min-width: 0;
    margin: 0;
    overflow: hidden;
    color: var(--text-muted);
    font-size: 11.5px;
    font-variant-numeric: tabular-nums;
    line-height: 1.3;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  :global(.game-card .v2-media-card__meta) {
    display: inline-flex;
    align-items: baseline;
    min-width: 0;
    gap: 0.4rem;
    overflow: hidden;
    line-height: 1.3;
  }
  :global(.game-card:not(.game-card--list) .v2-media-card__subtitle + .v2-media-card__meta:not(:empty)::before) {
    content: "·";
    margin: 0 5px;
    color: var(--text-muted);
    opacity: 0.6;
  }
  :global(.game-card:not(.game-card--list)) .tag { display: none; }
  :global(.game-card:not(.game-card--list)[data-density="compact"] .v2-media-card__copy h3) {
    font-size: 12.5px;
  }
  :global(.game-card:not(.game-card--list) .v2-media-card__actions) {
    position: absolute;
    top: 6px;
    right: 6px;
    z-index: 4;
    display: flex;
    align-items: center;
    gap: 4px;
    min-height: 0;
    padding: 0;
    pointer-events: none;
  }

  :global(.game-card--list.v2-media-card) {
    min-height: 5.75rem;
    display: grid;
    grid-template-columns: 3.75rem minmax(0, 1fr);
    align-items: center;
    border-bottom: 1px solid var(--border);
  }
  :global(.game-card--list .v2-media-card__primary) { display: contents; }
  :global(.game-card--list .v2-media-card__media) {
    width: 3.75rem;
    height: 5rem;
    aspect-ratio: 3 / 4;
    border-radius: 2px;
    overflow: hidden;
    background: var(--bg-card);
  }
  :global(.game-card--list .v2-media-card__copy) {
    align-self: center;
    padding: 0.5rem 4.75rem 0.5rem 1rem;
    display: grid;
    gap: 3px;
  }
  :global(.game-card--list .v2-media-card__actions) {
    position: absolute;
    top: 50%;
    right: 0.5rem;
    z-index: 4;
    display: flex;
    gap: 4px;
    min-height: 0;
    padding: 0;
    transform: translateY(-50%);
  }

  :global(.game-card--blur .v2-media-card__media img) { filter: blur(18px); transform: scale(1.08); }
  :global(.game-card--hidden-cover .v2-media-card__media img) { visibility: hidden; }

  .select-check,
  .status-badge,
  .cover-monogram,
  .nsfw-shield { display: inline-flex; align-items: center; justify-content: center; }
  .select-check {
    position: relative; z-index: 2;
    width: 1.4rem; height: 1.4rem; border: 1.5px solid rgba(240, 237, 230, 0.72); border-radius: 2px;
    background: rgba(11, 11, 12, 0.62); color: #F0EDE6;
  }
  .select-check.checked { border-color: #F0EDE6; background: #F0EDE6; color: #0B0B0C; }
  .status-badge {
    position: relative; z-index: 2;
    min-width: 1.35rem; min-height: 1.35rem; border: 0; border-radius: 2px;
    background: rgba(11, 11, 12, 0.62); color: #F0EDE6;
  }
  .cover-monogram {
    position: absolute; inset: 0; z-index: 1; padding: 14px;
    display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px;
    font: 500 2.6rem/1 "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif;
    color: rgba(240, 237, 230, 0.78);
    background: linear-gradient(155deg, #21222c 0%, #14151b 65%, #0e0f14 100%);
    box-shadow: inset 0 0 0 1px rgba(240, 237, 230, 0.08), inset 0 1px 0 rgba(255, 255, 255, 0.08);
  }
  .cover-monogram::before {
    content: "";
    position: absolute;
    inset: 8px;
    border: 1px solid rgba(240, 237, 230, 0.08);
    pointer-events: none;
  }
  .cover-monogram__glyph { position: relative; z-index: 1; text-shadow: 0 6px 20px rgba(0, 0, 0, 0.45); }
  .cover-monogram__label {
    position: absolute; bottom: 14px; left: 14px; right: 14px;
    text-align: center;
    font: 600 9.5px/1 var(--font-mono, monospace);
    letter-spacing: 0.18em;
    color: rgba(201, 184, 150, 0.62);
  }
  .cover-monogram--tone-0 { background: radial-gradient(circle at 26% 20%, rgba(201, 184, 150, 0.22), transparent 56%), linear-gradient(160deg, #1f1e29 0%, #121218 100%); }
  .cover-monogram--tone-1 { background: radial-gradient(circle at 75% 22%, rgba(104, 169, 159, 0.22), transparent 56%), linear-gradient(160deg, #162225 0%, #0f1417 100%); }
  .cover-monogram--tone-2 { background: radial-gradient(circle at 30% 24%, rgba(209, 88, 72, 0.22), transparent 58%), linear-gradient(160deg, #271a1c 0%, #141012 100%); }
  .cover-monogram--tone-3 { background: radial-gradient(circle at 72% 24%, rgba(139, 124, 198, 0.22), transparent 58%), linear-gradient(160deg, #1c1a2a 0%, #111018 100%); }
  .cover-monogram--tone-4 { background: radial-gradient(circle at 30% 26%, rgba(183, 136, 103, 0.24), transparent 58%), linear-gradient(160deg, #251e19 0%, #13110f 100%); }
  .cover-monogram--tone-5 { background: radial-gradient(circle at 70% 20%, rgba(114, 146, 179, 0.22), transparent 58%), linear-gradient(160deg, #171f29 0%, #0f1318 100%); }
  :global(.game-card--list) .cover-monogram { padding: 4px; font-size: 1.4rem; }
  :global(.game-card--list) .cover-monogram::before,
  :global(.game-card--list) .cover-monogram__label { display: none; }
  .nsfw-shield { position: absolute; inset: 0; z-index: 1; letter-spacing: .14em; font-size: .7rem; font-weight: 500; color: rgba(240, 237, 230, 0.8); }
  .nsfw-shield[data-mode="hide"] { background: var(--bg-card); color: var(--text-muted); }

  .rating { display: inline-flex; align-items: center; color: var(--text-muted); font: 400 11.5px/1.3 var(--v2-font-body, var(--font-ui)); font-variant-numeric: tabular-nums; }
  .tag { max-width: 7rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; padding: 0; background: transparent; color: var(--text-muted); font-size: 11px; }

  .card-action {
    display: inline-grid; place-items: center; width: 26px; height: 26px; min-height: 26px; padding: 0;
    border: 0; border-radius: 2px;
    background: rgba(11, 11, 12, 0.62); color: rgba(240, 237, 230, 0.88);
    cursor: pointer; backdrop-filter: blur(6px); -webkit-backdrop-filter: blur(6px);
    transition: opacity 150ms ease, background 140ms ease, color 140ms ease;
  }
  :global(.game-card:not(.game-card--list)) .card-action {
    opacity: 0;
    pointer-events: none;
  }
  :global(.game-card:not(.game-card--list):hover) .card-action,
  :global(.game-card:not(.game-card--list):focus-within) .card-action {
    opacity: 1;
    pointer-events: auto;
  }
  .card-action:hover:not(:disabled) { color: #F0EDE6; background: rgba(11, 11, 12, 0.84); }
  .card-action.favorite.active { color: var(--accent); }
  .card-action.delete:hover:not(:disabled) { color: var(--color-error); }
  .card-action:focus-visible { outline: 1px solid #F0EDE6; outline-offset: 2px; opacity: 1; pointer-events: auto; }
  .card-action:disabled { cursor: wait; opacity: .55; }

  .delete-dialog-root { position: fixed; inset: 0; z-index: 1500; display: grid; place-items: center; }
  .delete-dialog-backdrop { position: absolute; inset: 0; width: 100%; border: 0; background: rgba(2,5,3,.78); backdrop-filter: blur(8px); }
  .delete-dialog {
    position: relative; z-index: 1; width: min(calc(100vw - 2rem), 28rem); display: grid; grid-template-columns: auto 1fr;
    gap: 1rem; padding: 1.25rem; border: 1px solid rgba(255,113,132,.35); border-radius: var(--v2-radius-lg, 1rem);
    background: var(--v2-color-surface-raised, var(--bg-elev)); color: var(--text-primary); box-shadow: 0 1.5rem 5rem rgba(0,0,0,.55); outline: none;
  }
  .delete-dialog-icon { display: grid; place-items: center; width: 3rem; height: 3rem; border-radius: .8rem; background: color-mix(in srgb, var(--color-error) 12%, transparent); color: var(--color-error); }
  .delete-dialog h2 { margin: 0; font-size: 1.1rem; }
  .delete-dialog p { margin: .45rem 0 0; color: var(--text-secondary); font-size: .85rem; line-height: 1.65; }
  .delete-dialog footer { grid-column: 1 / -1; display: flex; justify-content: flex-end; gap: .65rem; margin-top: .25rem; }
  .delete-dialog footer button { min-height: 2.5rem; padding: 0 1rem; border-radius: .65rem; font: 650 .85rem/1 var(--font-ui); cursor: pointer; }
  .safe-cancel { border: 1px solid var(--border); background: var(--bg-hover); color: var(--text-primary); }
  .danger-confirm { border: 1px solid color-mix(in srgb, var(--color-error) 45%, transparent); background: #c83f55; color: white; }
  .delete-dialog footer button:focus-visible { outline: none; box-shadow: 0 0 0 3px var(--accent-ring); }
  .delete-dialog footer button:disabled { cursor: wait; opacity: .6; }

  .sr-only { position: absolute; width: 1px; height: 1px; padding: 0; margin: -1px; overflow: hidden; clip: rect(0,0,0,0); white-space: nowrap; border: 0; }

  @media (hover: none) {
    :global(.game-card:not(.game-card--list)) .card-action {
      opacity: 1;
      transform: translateY(0);
      pointer-events: auto;
    }
  }
  @media (max-width: 760px) {
    :global(.game-card:not(.game-card--list) .v2-media-card__copy) { padding: 0 1px; }
    :global(.game-card .v2-media-card__copy h3) { font-size: 12.5px; }
    :global(.game-card--list .v2-media-card__copy) { padding: 0.5rem 4.25rem 0.5rem 0.75rem; }
    :global(.game-card--list .v2-media-card__actions) { right: 0.4rem; padding: 0; }
    .card-action { width: 26px; height: 26px; min-height: 26px; }
  }
  @media (prefers-reduced-motion: reduce) {
    :global(.game-card.v2-media-card),
    :global(.game-card .v2-media-card__media img),
    .card-action { transition: none; }
    :global(.game-card:not(.game-card--list).v2-media-card:hover),
    :global(.game-card:not(.game-card--list):hover .v2-media-card__media img) { transform: none; }
  }
  :global([data-motion="reduce"]) :global(.game-card.v2-media-card),
  :global([data-motion="reduce"]) :global(.game-card .v2-media-card__media img),
  :global([data-motion="reduce"]) .card-action { transition: none; }
  :global([data-motion="reduce"]) :global(.game-card:not(.game-card--list).v2-media-card:hover),
  :global([data-motion="reduce"]) :global(.game-card:not(.game-card--list):hover .v2-media-card__media img) { transform: none; }
</style>