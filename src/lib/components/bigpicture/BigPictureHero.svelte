<script lang="ts">
  import { onMount } from "svelte";
  import Icon from "../Icon.svelte";
  import { formatPlayTime } from "../../api";
  import { developerOf, gameCompletionStatus, gameTotalSeconds, releaseYearOf, tagsOf as gameTagsOf } from "../../utils/game";
  import type { Game } from "../../stores/games.svelte";
  import { attachGamepad, type GamepadAttachment } from "../switch/useGamepad.svelte";

  let {
    game,
    weekHours: _weekHours,
    active = false,
    onLaunch,
    onFavorite,
    onDetail,
    onMoveToWheel,
    onMoveToTop,
    onTabPrevious,
    onTabNext,
    onToggleFilter,
  }: {
    game: Game;
    weekHours: string;
    active?: boolean;
    onLaunch: () => void;
    onFavorite: () => void;
    onDetail: () => void;
    onMoveToWheel: () => void;
    onMoveToTop: () => void;
    onTabPrevious: () => void;
    onTabNext: () => void;
    onToggleFilter: () => void;
  } = $props();

  let actionsEl = $state<HTMLDivElement>();
  let actionIdx = $state(0);
  let scope: GamepadAttachment | null = null;

  const STATUS: Record<string, string> = {
    not_started: "未开始",
    playing: "正在游玩",
    completed: "已通关",
    on_hold: "搁置",
    dropped: "已弃坑",
    plan_to_play: "计划中",
    replaying: "重温中",
  };
  const completion = $derived(STATUS[gameCompletionStatus(game)] ?? "馆藏作品");
  const allTags = $derived(gameTagsOf(game));
  const synopsis = $derived(game.description?.trim() ?? "");

  function metaLine(current: Game): string {
    const parts: string[] = [];
    const developer = developerOf(current);
    if (developer) parts.push(developer);
    const year = releaseYearOf(current);
    if (year) parts.push(String(year));
    const seconds = gameTotalSeconds(current);
    if (seconds > 0) parts.push(formatPlayTime(seconds));
    return parts.join(" · ");
  }

  function focusAction(index = actionIdx) {
    actionIdx = Math.max(0, Math.min(2, index));
    queueMicrotask(() => actionsEl?.querySelector<HTMLElement>(`[data-hero-index="${actionIdx}"]`)?.focus({ preventScroll: true }));
  }
  function moveAction(delta: number) { focusAction(Math.max(0, Math.min(2, actionIdx + delta))); }
  function activateAction() { if (actionIdx === 0) onLaunch(); else if (actionIdx === 1) onFavorite(); else onDetail(); }
  function onActionKeydown(event: KeyboardEvent) {
    switch (event.key) {
      case "ArrowLeft": event.preventDefault(); moveAction(-1); break;
      case "ArrowRight": event.preventDefault(); moveAction(1); break;
      case "ArrowUp": event.preventDefault(); onMoveToTop(); break;
      case "ArrowDown": event.preventDefault(); onMoveToWheel(); break;
      case "Escape": event.preventDefault(); onMoveToWheel(); break;
    }
  }

  $effect(() => { if (active) focusAction(); });

  onMount(() => {
    scope = attachGamepad({
      left: () => moveAction(-1), right: () => moveAction(1),
      up: () => onMoveToTop(), down: () => onMoveToWheel(),
      launch: () => activateAction(), start: () => onLaunch(), activate: () => activateAction(),
      favorite: () => onFavorite(), filter: () => onToggleFilter(), back: () => onMoveToWheel(),
      pageLeft: () => onTabPrevious(), pageRight: () => onTabNext(),
    }, { id: "big-picture-hero", zone: "hero", priority: 20 });
    return () => { scope?.(); scope = null; };
  });
</script>

<div class="bp-hero" data-focus-zone="hero" data-active={active ? "true" : "false"}>
  <div class="bp-copy">
    <p class="bp-eyebrow">{completion}</p>
    {#if game.metadata?.original_name}
      <p class="bp-original">{game.metadata.original_name}</p>
    {/if}
    <h1 class="bp-title">{game.name}</h1>
    {#if metaLine(game)}
      <p class="bp-meta">{metaLine(game)}</p>
    {/if}

    <div class="bp-actions" bind:this={actionsEl} role="toolbar" aria-label="游戏操作">
      <button
        class="bp-play"
        class:zone-focus={active && actionIdx === 0}
        data-hero-index="0"
        tabindex={active && actionIdx === 0 ? 0 : -1}
        onclick={onLaunch}
        onfocus={() => (actionIdx = 0)}
        onkeydown={onActionKeydown}
      >
        <Icon name="play" size={14} />
        <span>开始游戏</span>
      </button>
      <button
        class="bp-text-action"
        class:active={game.favorite}
        class:zone-focus={active && actionIdx === 1}
        data-hero-index="1"
        tabindex={active && actionIdx === 1 ? 0 : -1}
        onclick={onFavorite}
        onfocus={() => (actionIdx = 1)}
        onkeydown={onActionKeydown}
        aria-label={game.favorite ? "取消收藏" : "收藏"}
      >
        <Icon name={game.favorite ? "heartFill" : "heart"} size={14} />
        <span>{game.favorite ? "已收藏" : "收藏"}</span>
      </button>
      <button
        class="bp-text-action"
        class:zone-focus={active && actionIdx === 2}
        data-hero-index="2"
        tabindex={active && actionIdx === 2 ? 0 : -1}
        onclick={onDetail}
        onfocus={() => (actionIdx = 2)}
        onkeydown={onActionKeydown}
        aria-label="档案"
      >
        <span>档案</span>
      </button>
    </div>

    {#if synopsis}
      <p class="bp-description">{synopsis}</p>
    {/if}
    {#if allTags.length}
      <p class="bp-genres">{allTags.slice(0, 4).join(" · ")}</p>
    {/if}
  </div>
</div>

<style>
  .bp-hero {
    position: absolute;
    inset: 0 62% 0 0;
    z-index: 12;
    min-width: 0;
    color: #F4F1EA;
    pointer-events: none;
  }

  .bp-copy {
    position: absolute;
    left: var(--bp-safe-x);
    bottom: clamp(104px, 14vh, 168px);
    width: min(31vw, 520px);
    pointer-events: auto;
  }

  .bp-eyebrow {
    margin: 0 0 clamp(10px, 1.2vh, 14px);
    color: rgba(242, 239, 233, 0.62);
    font: 400 clamp(11px, 0.74vw, 12px)/1.2 var(--font-ui);
    letter-spacing: 0.18em;
  }

  .bp-original {
    max-width: 44ch;
    margin: 0 0 6px;
    overflow: hidden;
    color: rgba(242, 239, 233, 0.44);
    font: 400 clamp(11px, 0.72vw, 12px)/1.3 var(--font-ui);
    letter-spacing: 0.04em;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .bp-title {
    max-width: 12ch;
    margin: 0;
    color: #F4F1EA;
    font-family: "Shippori Mincho", "Noto Serif SC", "Songti SC", "STSong", Georgia, serif;
    font-weight: 500;
    font-size: clamp(38px, 4.1vw, 72px);
    line-height: 1.08;
    letter-spacing: -0.01em;
    text-wrap: balance;
    text-shadow: 0 2px 24px rgba(0, 0, 0, 0.36);
  }

  .bp-meta {
    margin: clamp(12px, 1.4vh, 18px) 0 0;
    color: rgba(242, 239, 233, 0.72);
    font: 400 clamp(12px, 0.8vw, 14px)/1.4 var(--font-ui);
    letter-spacing: 0.03em;
    font-variant-numeric: tabular-nums;
  }

  .bp-actions {
    display: flex;
    align-items: center;
    gap: clamp(18px, 1.6vw, 26px);
    margin-top: clamp(22px, 2.5vh, 30px);
  }

  .bp-actions button {
    cursor: pointer;
    transition: background 180ms ease, color 180ms ease, opacity 180ms ease;
  }

  .bp-actions button:focus {
    outline: none;
  }

  .bp-play {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
    min-height: 44px;
    padding: 0 28px;
    border: 0;
    border-radius: 2px;
    background: #F4F1EA;
    color: #0B0B0C;
    font: 500 clamp(13px, 0.84vw, 14px)/1 var(--font-ui);
    letter-spacing: 0.06em;
  }

  .bp-play:hover {
    background: #FFFFFF;
  }

  .bp-play.zone-focus {
    outline: 1.5px solid #F4F1EA;
    outline-offset: 4px;
  }

  .bp-text-action {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 10px 2px;
    border: 0;
    border-radius: 2px;
    background: transparent;
    color: rgba(242, 239, 233, 0.72);
    font: 400 clamp(13px, 0.84vw, 14px)/1 var(--font-ui);
    letter-spacing: 0.05em;
  }

  .bp-text-action:hover,
  .bp-text-action.active {
    color: #F4F1EA;
  }

  .bp-text-action:hover {
    text-decoration: underline;
    text-underline-offset: 5px;
    text-decoration-thickness: 1px;
  }

  .bp-text-action.zone-focus {
    color: #F4F1EA;
    outline: 1px solid rgba(244, 241, 234, 0.85);
    outline-offset: 5px;
  }

  .bp-description {
    display: -webkit-box;
    max-width: 44ch;
    margin: clamp(20px, 2.3vh, 28px) 0 0;
    overflow: hidden;
    color: rgba(242, 239, 233, 0.62);
    font: 400 clamp(12px, 0.82vw, 14px)/1.65 var(--font-ui);
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  .bp-genres {
    margin: 10px 0 0;
    color: rgba(242, 239, 233, 0.44);
    font: 400 clamp(11px, 0.74vw, 12px)/1.4 var(--font-ui);
    letter-spacing: 0.06em;
  }

  @media (max-width: 1180px) {
    .bp-hero { right: 59%; }
    .bp-copy { width: min(34vw, 420px); bottom: 88px; }
    .bp-title { font-size: clamp(32px, 4.2vw, 54px); }
    .bp-genres { display: none; }
  }

  @media (max-width: 850px) {
    .bp-hero { right: 55%; }
    .bp-copy { width: 38vw; bottom: 78px; }
    .bp-description { display: none; }
  }

  @media (max-height: 760px) {
    .bp-copy { bottom: 76px; width: min(33vw, 460px); }
    .bp-title { font-size: clamp(30px, 3.8vw, 50px); }
    .bp-actions { margin-top: 18px; }
    .bp-description { margin-top: 16px; }
    .bp-genres { display: none; }
  }

  @media (prefers-reduced-motion: reduce) {
    .bp-actions button { transition: none; }
  }

  :global([data-motion="reduce"]) .bp-actions button { transition: none; }

  /* ── 掌机适配 ── */
  :global(:root[data-handheld="true"]) .bp-copy { width: min(35vw, 490px); }
  :global(:root[data-handheld="true"]) .bp-title { font-size: clamp(40px, 4.8vw, 72px); }
  :global(:root[data-handheld="true"]) .bp-meta { font-size: clamp(12px, 0.86vw, 15px); }
  :global(:root[data-handheld="true"]) .bp-play { min-height: 48px; padding: 0 30px; font-size: clamp(14px, 0.95vw, 16px); }
  :global(:root[data-handheld="true"]) .bp-text-action { font-size: clamp(14px, 0.95vw, 16px); }
</style>
