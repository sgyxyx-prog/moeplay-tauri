<script lang="ts">
  import { onMount } from "svelte";
  import { coverOf as gameCoverOf } from "../../utils/game";
  import type { Game } from "../../stores/games.svelte";
  import { fileSrc } from "../../utils";
  import Icon from "../Icon.svelte";
  import { attachGamepad, type GamepadAttachment } from "../switch/useGamepad.svelte";

  let {
    games,
    focusIdx,
    filterMode = "all",
    prefersReducedMotion,
    active = false,
    onSelect,
    onActivate,
    onLaunch,
    onFavorite,
    onMoveToHero,
    onMoveToTop,
    onBack,
    onTabPrevious,
    onTabNext,
    onToggleFilter,
    onOpenImport,
  }: {
    games: Game[];
    focusIdx: number;
    /** 转盘视图：全部 / 本机已装 / 最近游玩 */
    filterMode?: "all" | "local" | "recent";
    prefersReducedMotion: boolean;
    active?: boolean;
    onSelect: (idx: number) => void;
    onActivate: (idx: number) => void;
    onLaunch: (idx: number) => void;
    onFavorite: (idx: number) => void;
    onMoveToHero: () => void;
    onMoveToTop: () => void;
    onBack: () => void;
    onTabPrevious: () => void;
    onTabNext: () => void;
    onToggleFilter: () => void;
    onOpenImport: () => void;
  } = $props();

  let reelEl = $state<HTMLDivElement>();
  let scope: GamepadAttachment | null = null;

  const REEL_RADIUS = 3;
  const reelRange = $derived({
    start: Math.max(0, focusIdx - REEL_RADIUS),
    end: Math.min(games.length - 1, focusIdx + REEL_RADIUS),
  });
  const visibleGames = $derived(
    games.slice(reelRange.start, reelRange.end + 1).map((game, localIndex) => ({
      game,
      originalIndex: localIndex + reelRange.start,
    })),
  );

  function move(delta: number) {
    if (games.length === 0) return;
    onSelect(Math.max(0, Math.min(games.length - 1, focusIdx + delta)));
  }

  function focusSelected() {
    if (!active) return;
    queueMicrotask(() => reelEl?.querySelector<HTMLElement>(`[data-idx="${focusIdx}"]`)?.focus({ preventScroll: true }));
  }

  function onCardKeydown(event: KeyboardEvent, index: number) {
    switch (event.key) {
      case "ArrowLeft":
      case "ArrowDown": event.preventDefault(); move(-1); break;
      case "ArrowRight": event.preventDefault(); move(1); break;
      case "ArrowUp": event.preventDefault(); onMoveToHero(); break;
      case "PageUp": event.preventDefault(); move(-5); break;
      case "PageDown": event.preventDefault(); move(5); break;
      case "Home": event.preventDefault(); onSelect(0); break;
      case "End": event.preventDefault(); onSelect(games.length - 1); break;
      case "Enter": event.preventDefault(); onActivate(index); break;
      case " ": event.preventDefault(); onLaunch(index); break;
      case "Escape": event.preventDefault(); onBack(); break;
    }
  }

  $effect(() => { focusIdx; active; focusSelected(); });

  onMount(() => {
    scope = attachGamepad({
      left: () => move(-1),
      right: () => move(1),
      down: () => move(1),
      up: () => onMoveToHero(),
      launch: () => onLaunch(focusIdx),
      start: () => onLaunch(focusIdx),
      activate: () => onActivate(focusIdx),
      favorite: () => onFavorite(focusIdx),
      filter: () => onToggleFilter(),
      back: () => onBack(),
      pageLeft: () => onTabPrevious(),
      pageRight: () => onTabNext(),
    }, { id: "big-picture-wheel", zone: "wheel", priority: 20 });
    return () => { scope?.(); scope = null; };
  });

  const monogram = (game: Game) => (game.name?.trim()?.[0] ?? "?").toUpperCase();
  const posterTone = (game: Game) => {
    let hash = 0;
    const key = `${game.id}:${game.name}`;
    for (let i = 0; i < key.length; i += 1) hash = ((hash << 5) - hash + key.charCodeAt(i)) | 0;
    return Math.abs(hash) % 6;
  };
  const filterLabel = $derived(
    filterMode === "all" ? "全部作品" : filterMode === "local" ? "本机安装" : "最近游玩",
  );
</script>

<aside
  class="bp-reel"
  data-focus-zone="wheel"
  data-active={active ? "true" : "false"}
  data-reduced-motion={prefersReducedMotion ? "true" : "false"}
  aria-label="滚动游戏舞台"
  style={`--progress:${games.length ? (focusIdx + 1) / games.length : 0}`}
>
  <div class="bp-reel-window" bind:this={reelEl} role="listbox" aria-label="大屏游戏列表">
    {#each visibleGames as item (item.game.id)}
      {@const index = item.originalIndex}
      {@const game = item.game}
      {@const offset = index - focusIdx}
      {@const cover = fileSrc(gameCoverOf(game))}
      <button
        class="bp-reel-card"
        class:focus={index === focusIdx}
        style={`--offset:${offset};--abs:${Math.abs(offset)}`}
        data-idx={index}
        data-abs={Math.abs(offset)}
        role="option"
        aria-selected={index === focusIdx}
        aria-current={index === focusIdx ? "true" : undefined}
        aria-label={game.name}
        tabindex={active && index === focusIdx ? 0 : -1}
        onclick={() => onSelect(index)}
        ondblclick={() => { onSelect(index); onActivate(index); }}
        onfocus={() => onSelect(index)}
        onkeydown={(event) => onCardKeydown(event, index)}
      >
        <span class="bp-poster" class:is-monogram={!cover} data-tone={!cover ? posterTone(game) : undefined}>
          {#if cover}
            <img src={cover} alt="" draggable="false" />
          {:else}
            <span class="bp-poster-frame" aria-hidden="true"></span>
            <span class="bp-monogram">{monogram(game)}</span>
            <span class="bp-poster-meta" aria-hidden="true">{game.metadata?.release_date?.slice(0, 4) || "ARCHIVE"}</span>
          {/if}
        </span>
        <span class="bp-sleeve-caption">
          <span class="bp-sleeve-title">{game.name}</span>
          {#if game.favorite}
            <span class="bp-sleeve-fav" aria-label="已收藏"><Icon name="heartFill" size={11} /></span>
          {/if}
        </span>
      </button>
    {/each}

    {#if games.length === 0}
      <div class="bp-empty">
        <strong>游戏库为空</strong>
        <p>导入游戏后，封面将陈列于此。</p>
        <button onclick={onOpenImport}>导入游戏</button>
      </div>
    {/if}
  </div>

  {#if games.length > 0}
    <button
      class="bp-filter-label"
      onclick={onToggleFilter}
      tabindex="-1"
      aria-label="切换转盘视图（全部/本机/最近游玩）"
    >
      {filterLabel}
    </button>
  {/if}
</aside>

<style>
  .bp-reel {
    position: absolute;
    left: 37%;
    right: 0;
    bottom: clamp(64px, 7.8vh, 88px);
    height: min(60vh, 620px);
    min-width: 0;
    overflow: hidden;
    pointer-events: none;
  }

  .bp-reel-window {
    position: absolute;
    inset: 0;
    pointer-events: auto;
    -webkit-mask-image: linear-gradient(90deg, transparent 0%, #000 8%, #000 94%, transparent 100%);
    mask-image: linear-gradient(90deg, transparent 0%, #000 8%, #000 94%, transparent 100%);
  }

  .bp-reel-card {
    --offset: 0;
    --abs: 0;
    --stride: clamp(174px, 16.2vw, 304px);
    position: absolute;
    left: 50%;
    bottom: 28px;
    z-index: calc(20 - var(--abs));
    display: flex;
    flex-direction: column;
    align-items: stretch;
    width: clamp(152px, 14.2vw, 268px);
    padding: 0;
    border: 0;
    color: #F2EFE9;
    background: transparent;
    cursor: pointer;
    opacity: 0.46;
    transform:
      translateX(calc(-50% + var(--offset) * var(--stride)))
      scale(calc(1 - var(--abs) * 0.08));
    transform-origin: center bottom;
    transition:
      transform 460ms cubic-bezier(0.22, 1, 0.36, 1),
      opacity 320ms ease,
      filter 320ms ease;
    filter: saturate(0.8) brightness(0.86);
  }

  .bp-reel-card[data-abs="1"] {
    opacity: 0.72;
    filter: saturate(0.9) brightness(0.94);
  }

  .bp-reel-card:not(.focus):hover {
    opacity: 0.9;
    filter: saturate(0.98) brightness(0.98);
  }

  .bp-reel-card.focus {
    z-index: 30;
    opacity: 1;
    filter: none;
    transform: translateX(-50%) translateY(-10px) scale(1);
  }

  .bp-reel-card:focus,
  .bp-reel-card:focus-visible {
    outline: none !important;
    box-shadow: none !important;
  }

  .bp-poster {
    position: relative;
    display: block;
    width: 100%;
    aspect-ratio: 2 / 3;
    flex: 0 0 auto;
    overflow: hidden;
    border: 1px solid rgba(242, 239, 233, 0.12);
    border-radius: 3px;
    background: #141416;
    box-shadow: 0 18px 36px -18px rgba(0, 0, 0, 0.65);
    transition: border-color 320ms ease, box-shadow 360ms ease;
  }

  .bp-poster.is-monogram {
    background: linear-gradient(155deg, #171923 0%, #242b3d 54%, #101116 100%);
  }
  .bp-poster.is-monogram[data-tone="1"] { background: linear-gradient(155deg, #211519 0%, #3a222c 54%, #120d10 100%); }
  .bp-poster.is-monogram[data-tone="2"] { background: linear-gradient(155deg, #111d1f 0%, #1e373c 54%, #0c1214 100%); }
  .bp-poster.is-monogram[data-tone="3"] { background: linear-gradient(155deg, #1f1a13 0%, #382d1f 54%, #12100c 100%); }
  .bp-poster.is-monogram[data-tone="4"] { background: linear-gradient(155deg, #1b1726 0%, #302644 54%, #100e17 100%); }
  .bp-poster.is-monogram[data-tone="5"] { background: linear-gradient(155deg, #141e18 0%, #23362a 54%, #0d120f 100%); }

  .bp-poster-frame {
    position: absolute;
    inset: 10px;
    border: 1px solid rgba(244, 239, 230, 0.12);
    border-radius: 2px;
    pointer-events: none;
  }

  .bp-poster-meta {
    position: absolute;
    left: 16px;
    right: 16px;
    bottom: 15px;
    display: flex;
    justify-content: space-between;
    font: 500 9px/1 var(--font-mono);
    letter-spacing: 0.2em;
    color: rgba(216, 191, 140, 0.56);
    pointer-events: none;
  }

  .bp-reel-card.focus .bp-poster {
    border-color: rgba(216, 191, 140, 0.62);
    box-shadow:
      0 28px 60px -18px rgba(0, 0, 0, 0.84),
      0 0 0 1px rgba(216, 191, 140, 0.28),
      0 10px 30px -10px rgba(216, 191, 140, 0.16);
  }

  .bp-reel[data-active="true"] .bp-reel-card.focus:focus-visible .bp-poster {
    outline: 1.5px solid #e6cfa1;
    outline-offset: 5px;
  }

  .bp-poster img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .bp-monogram {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    color: rgba(244, 239, 230, 0.78);
    font: 500 clamp(56px, 6.2vw, 112px)/1 "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif;
    text-shadow: 0 12px 28px rgba(0, 0, 0, 0.5);
  }

  .bp-sleeve-caption {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-width: 0;
    margin-top: 12px;
    padding: 0 2px;
    color: rgba(242, 239, 233, 0.56);
    transition: color 300ms ease;
  }

  .bp-reel-card.focus .bp-sleeve-caption {
    color: #F4F1EA;
  }

  .bp-sleeve-title {
    overflow: hidden;
    font: 400 clamp(11px, 0.78vw, 13px)/1.3 var(--font-ui);
    letter-spacing: 0.03em;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .bp-reel-card.focus .bp-sleeve-title {
    font-weight: 500;
  }

  .bp-sleeve-fav {
    display: inline-flex;
    flex: 0 0 auto;
    color: rgba(244, 241, 234, 0.72);
  }

  .bp-filter-label {
    position: absolute;
    right: var(--bp-safe-x, 48px);
    bottom: 0;
    z-index: 40;
    padding: 4px 0;
    border: 0;
    background: transparent;
    color: rgba(242, 239, 233, 0.48);
    font: 400 clamp(11px, 0.74vw, 12px)/1.2 var(--font-ui);
    letter-spacing: 0.14em;
    cursor: pointer;
    pointer-events: auto;
    transition: color 180ms ease;
  }

  .bp-filter-label:hover {
    color: #F4F1EA;
  }

  .bp-empty {
    position: absolute;
    left: 50%;
    top: 50%;
    width: min(380px, 72%);
    padding: 36px 28px;
    border: 1px solid rgba(242, 239, 233, 0.14);
    border-radius: 3px;
    background: rgba(11, 11, 12, 0.88);
    transform: translate(-50%, -50%);
    text-align: center;
  }

  .bp-empty strong {
    display: block;
    color: #F4F1EA;
    font: 500 clamp(20px, 1.8vw, 28px)/1.2 "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif;
  }

  .bp-empty p {
    margin: 10px 0 22px;
    color: rgba(242, 239, 233, 0.56);
    font-size: 13px;
  }

  .bp-empty button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-height: 40px;
    padding: 0 24px;
    border: 0;
    border-radius: 2px;
    color: #0B0B0C;
    background: #F4F1EA;
    font: 500 13px/1 var(--font-ui);
    letter-spacing: 0.04em;
    cursor: pointer;
  }

  .bp-empty button:hover {
    background: #FFFFFF;
  }

  @media (max-width: 1180px) {
    .bp-reel { left: 39%; bottom: 56px; height: min(56vh, 480px); }
    .bp-reel-card {
      --stride: clamp(152px, 16.4vw, 224px);
      width: clamp(132px, 14.4vw, 196px);
    }
    .bp-reel-card.focus { transform: translateX(-50%) translateY(-8px) scale(1); }
  }

  @media (max-width: 850px) {
    .bp-reel { left: 42%; }
    .bp-sleeve-caption { display: none; }
  }

  @media (max-height: 760px) {
    .bp-reel { bottom: 54px; height: min(54vh, 390px); }
    .bp-reel-card {
      --stride: clamp(148px, 14.8vw, 214px);
      bottom: 22px;
      width: clamp(128px, 13vw, 188px);
    }
    .bp-reel-card.focus { transform: translateX(-50%) translateY(-8px) scale(1); }
    .bp-sleeve-caption { margin-top: 9px; }
  }

  @media (min-width: 2800px) {
    .bp-reel { left: 36%; height: min(60vh, 860px); }
    .bp-reel-card {
      --stride: clamp(304px, 15.8vw, 468px);
      width: clamp(268px, 14vw, 412px);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .bp-reel-card,
    .bp-poster,
    .bp-sleeve-caption,
    .bp-filter-label { transition: none; }
  }

  :global([data-motion="reduce"]) .bp-reel-card,
  :global([data-motion="reduce"]) .bp-poster,
  :global([data-motion="reduce"]) .bp-sleeve-caption,
  :global([data-motion="reduce"]) .bp-filter-label,
  .bp-reel[data-reduced-motion="true"] .bp-reel-card,
  .bp-reel[data-reduced-motion="true"] .bp-poster,
  .bp-reel[data-reduced-motion="true"] .bp-sleeve-caption { transition: none; }

  /* ── 掌机适配 ── */
  :global(:root[data-handheld="true"]) .bp-reel-card {
    --stride: clamp(192px, 17.6vw, 316px);
    width: clamp(168px, 15.4vw, 276px);
  }
  :global(:root[data-handheld="true"]) .bp-sleeve-title { font-size: clamp(13px, 0.95vw, 16px); }
  :global(:root[data-handheld="true"]) .bp-filter-label { font-size: clamp(12px, 0.9vw, 15px); }
</style>
