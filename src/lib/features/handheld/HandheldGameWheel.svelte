<script lang="ts">
  import { onMount } from "svelte";
  import type { Game } from "../../stores/games.svelte";
  import { coverOf, isInstalled } from "../../utils/game";
  import { fileSrc } from "../../utils";
  import Icon from "../../components/Icon.svelte";

  interface Props {
    games: Game[];
    focusIdx?: number;
    platformLabel: string;
    active?: boolean;
    launching?: string | null;
    onSelect: (index: number) => void;
    onActivate: (index: number) => void;
    onFavorite?: (index: number) => void;
    onOpenImport?: () => void;
    onOpenLibrary?: () => void;
  }

  let {
    games,
    focusIdx = 0,
    platformLabel,
    active = true,
    launching = null,
    onSelect,
    onActivate,
    onFavorite,
    onOpenImport,
    onOpenLibrary,
  }: Props = $props();

  let wheelEl = $state<HTMLElement>();
  let pointerStartX = $state<number | null>(null);
  let swiping = $state(false);

  const REEL_RADIUS = 3;
  const visibleGames = $derived(
    games
      .slice(Math.max(0, focusIdx - REEL_RADIUS), Math.min(games.length, focusIdx + REEL_RADIUS + 1))
      .map((game, localIndex) => ({ game, index: localIndex + Math.max(0, focusIdx - REEL_RADIUS) })),
  );

  const currentGame = $derived(games[focusIdx] ?? null);

  function move(delta: number) {
    if (games.length === 0) return;
    onSelect(Math.max(0, Math.min(games.length - 1, focusIdx + delta)));
  }

  function monogram(game: Game): string {
    return (game.name?.trim()?.[0] ?? "?").toUpperCase();
  }

  function posterTone(game: Game): number {
    let hash = 2166136261;
    const key = game.name?.trim() || game.id;
    for (let i = 0; i < key.length; i += 1) {
      hash ^= key.charCodeAt(i);
      hash = Math.imul(hash, 16777619);
    }
    return (hash >>> 0) % 6;
  }

  function focusCurrent() {
    if (!active) return;
    requestAnimationFrame(() => {
      wheelEl?.querySelector<HTMLElement>(`[data-game-index="${focusIdx}"]`)?.focus({ preventScroll: true });
    });
  }

  function onCardKeydown(event: KeyboardEvent, index: number) {
    switch (event.key) {
      case "ArrowLeft":
      case "ArrowUp":
        event.preventDefault();
        move(-1);
        break;
      case "ArrowRight":
      case "ArrowDown":
        event.preventDefault();
        move(1);
        break;
      case "Home":
        event.preventDefault();
        onSelect(0);
        break;
      case "End":
        event.preventDefault();
        onSelect(Math.max(0, games.length - 1));
        break;
      case "Enter":
      case " ":
        event.preventDefault();
        onActivate(index);
        break;
      case "Escape":
        event.preventDefault();
        break;
    }
  }

  function onPointerDown(event: PointerEvent) {
    pointerStartX = event.clientX;
    swiping = false;
  }

  function onPointerUp(event: PointerEvent) {
    if (pointerStartX == null) return;
    const delta = event.clientX - pointerStartX;
    if (Math.abs(delta) >= 24) {
      swiping = true;
      move(delta < 0 ? 1 : -1);
    }
    pointerStartX = null;
  }

  function onCardClick(index: number) {
    if (swiping) {
      swiping = false;
      return;
    }
    if (index === focusIdx) onActivate(index);
    else onSelect(index);
  }

  $effect(() => {
    focusIdx;
    active;
    focusCurrent();
  });

  onMount(() => () => { pointerStartX = null; });
</script>

<section class="hh-game-wheel" bind:this={wheelEl} data-testid="handheld-game-wheel" aria-label={`${platformLabel}游戏转盘`}>
  <header class="hh-game-wheel__head">
    <div>
      <span class="hh-game-wheel__kicker">大屏选游</span>
      <h1>{currentGame?.name ?? "游戏库"}</h1>
    </div>
    <div class="hh-game-wheel__stats">
      <strong>{games.length ? focusIdx + 1 : "—"}</strong>
      <span>/ {games.length}</span>
      <small>{platformLabel}</small>
    </div>
  </header>

  {#if games.length > 0}
    <div
      class="hh-game-wheel__reel"
      role="listbox"
      tabindex="-1"
      aria-label="游戏列表"
      onpointerdown={onPointerDown}
      onpointerup={onPointerUp}
    >
      <div class="hh-game-wheel__line" aria-hidden="true"></div>
      {#each visibleGames as item (item.game.id)}
        {@const offset = item.index - focusIdx}
        {@const absoluteOffset = Math.abs(offset)}
        <button
          type="button"
          class="hh-game-wheel__card"
          class:focused={item.index === focusIdx}
          style={`--offset:${offset};--abs:${absoluteOffset}`}
          data-game-index={item.index}
          role="option"
          aria-selected={item.index === focusIdx}
          tabindex={active && item.index === focusIdx ? 0 : -1}
          aria-label={item.game.name}
          onclick={() => onCardClick(item.index)}
          onfocus={() => onSelect(item.index)}
          onkeydown={(event) => onCardKeydown(event, item.index)}
        >
          <span class="hh-game-wheel__poster" class:is-monogram={!fileSrc(coverOf(item.game))} data-tone={!fileSrc(coverOf(item.game)) ? posterTone(item.game) : undefined}>
            {#if fileSrc(coverOf(item.game))}
              <img src={fileSrc(coverOf(item.game))!} alt="" draggable="false" loading={absoluteOffset < 2 ? "eager" : "lazy"} />
            {:else}
              <span class="hh-game-wheel__frame" aria-hidden="true"></span>
              <span class="hh-game-wheel__monogram">{monogram(item.game)}</span>
            {/if}
            <span class="hh-game-wheel__wash"></span>
            {#if isInstalled(item.game)}<span class="hh-game-wheel__ready">已就绪</span>{/if}
            {#if item.game.favorite}<span class="hh-game-wheel__favorite"><Icon name="heartFill" size={12} /></span>{/if}
          </span>
          <strong>{item.game.name}</strong>
        </button>
      {/each}
    </div>
  {:else}
    <div class="hh-game-wheel__empty">
      <span><Icon name="gamepad" size={28} /></span>
      <div><strong>这个游戏平台还没有游戏</strong><small>导入 ROM，或打开完整游戏库补充你的掌机档案。</small></div>
      <div class="hh-game-wheel__empty-actions">
        {#if onOpenImport}<button type="button" onclick={onOpenImport}><Icon name="database" size={15} />模拟器导入</button>{/if}
        {#if onOpenLibrary}<button type="button" onclick={onOpenLibrary}>打开游戏库</button>{/if}
      </div>
    </div>
  {/if}

  <footer class="hh-game-wheel__foot">
    <span><b>LS / ← →</b>选择游戏</span>
    <span><b>A</b>{launching === currentGame?.id ? "启动中" : "启动"}</span>
    <span><b>Y</b>详情</span>
    {#if onFavorite}<span><b>X</b>收藏</span>{/if}
  </footer>
</section>

<style>
  .hh-game-wheel {
    --wheel-accent: var(--v2-color-accent, #d8bf8c);
    --wheel-ink: var(--v2-color-text, #f7f3eb);
    --wheel-line: var(--v2-color-border, rgba(244, 239, 230, .11));
    position: relative;
    display: flex;
    min-height: 0;
    height: 100%;
    flex-direction: column;
    overflow: hidden;
    border-top: 1px solid var(--wheel-line);
    border-bottom: 1px solid var(--wheel-line);
    background:
      radial-gradient(ellipse 68% 54% at 50% 62%, rgba(216, 191, 140, 0.12), transparent 64%),
      linear-gradient(180deg, rgba(10, 11, 16, 0.94), rgba(14, 15, 22, 0.96));
  }
  .hh-game-wheel__head { z-index: 5; display: flex; align-items: end; justify-content: space-between; gap: 12px; padding: 8px 12px 5px; }
  .hh-game-wheel__kicker { color: var(--wheel-accent); font: 600 10px/1 var(--v2-font-body, var(--font-ui, system-ui)); letter-spacing: .04em; }
  .hh-game-wheel__head h1 { max-width: min(48vw, 440px); margin: 5px 0 0; overflow: hidden; color: var(--wheel-ink); font: 700 clamp(1.05rem, 2.3vw, 1.8rem)/1.05 var(--v2-font-heading, var(--font-display, serif)); letter-spacing: -.02em; text-overflow: ellipsis; white-space: nowrap; }
  .hh-game-wheel__stats { display: grid; grid-template-columns: auto auto; align-items: baseline; gap: 0 4px; color: var(--v2-color-text-muted, #78736a); font-family: var(--v2-font-body, var(--font-ui, system-ui)); font-variant-numeric: tabular-nums; text-align: right; }
  .hh-game-wheel__stats strong { color: var(--wheel-ink); font-size: 1.25rem; }
  .hh-game-wheel__stats span { font-size: .72rem; }
  .hh-game-wheel__stats small { grid-column: 1 / -1; color: var(--wheel-accent); font-size: .62rem; letter-spacing: .04em; }
  .hh-game-wheel__reel { position: relative; flex: 1; min-height: 0; overflow: hidden; perspective: 900px; touch-action: pan-y; }
  .hh-game-wheel__line { position: absolute; right: 4%; bottom: 18px; left: 4%; height: 1px; background: var(--wheel-line); box-shadow: none; }
  .hh-game-wheel__card { --offset: 0; --abs: 0; position: absolute; bottom: 26px; left: 50%; z-index: calc(20 - var(--abs)); width: clamp(102px, 13vw, 162px); aspect-ratio: 2 / 3; padding: 0; border: 0; background: transparent; color: var(--v2-color-text-secondary, #aba59b); cursor: pointer; opacity: calc(1 - var(--abs) * .18); transform: translateX(calc(-50% + var(--offset) * clamp(76px, 9.6vw, 124px))) translateY(calc(var(--abs) * 10px)) rotateY(calc(var(--offset) * -7deg)) rotateZ(calc(var(--offset) * 1.1deg)) scale(calc(1 - var(--abs) * .12)); transform-origin: center bottom; filter: saturate(calc(1 - var(--abs) * .18)) brightness(calc(1 - var(--abs) * .14)); transition: transform 200ms ease, opacity 180ms ease, filter 180ms ease; }
  .hh-game-wheel__card.focused { z-index: 30; color: var(--wheel-ink); opacity: 1; filter: saturate(1) brightness(1); transform: translateX(-50%) translateY(-6px) rotateY(0) rotateZ(0) scale(1); }
  .hh-game-wheel__card:focus-visible { outline: none; }
  .hh-game-wheel__poster { position: absolute; inset: 0; display: block; overflow: hidden; border: 1px solid rgba(244, 239, 230, 0.14); border-radius: 10px; background: var(--v2-color-surface-raised, #161619); box-shadow: 0 18px 40px rgba(0, 0, 0, 0.56); }
  .hh-game-wheel__poster.is-monogram { background: linear-gradient(155deg, #101c38 0%, #1f396d 52%, #0a1020 100%); }
  .hh-game-wheel__poster.is-monogram[data-tone="1"] { background: linear-gradient(155deg, #2d101c 0%, #581e36 52%, #13080d 100%); }
  .hh-game-wheel__poster.is-monogram[data-tone="2"] { background: linear-gradient(155deg, #0c2622 0%, #174942 52%, #081311 100%); }
  .hh-game-wheel__poster.is-monogram[data-tone="3"] { background: linear-gradient(155deg, #2c1d0d 0%, #573a18 52%, #130d07 100%); }
  .hh-game-wheel__poster.is-monogram[data-tone="4"] { background: linear-gradient(155deg, #211538 0%, #40276e 52%, #0e0919 100%); }
  .hh-game-wheel__poster.is-monogram[data-tone="5"] { background: linear-gradient(155deg, #2e1812 0%, #592e22 52%, #140b09 100%); }
  .hh-game-wheel__frame { position: absolute; inset: 8px; border: 1px solid rgba(255, 250, 240, 0.18); border-radius: 6px; pointer-events: none; }
  .hh-game-wheel__card.focused .hh-game-wheel__poster,
  .hh-game-wheel__card:focus-visible .hh-game-wheel__poster { border-color: #e6cfa1; outline: 2px solid rgba(216, 191, 140, 0.45); outline-offset: 3px; box-shadow: 0 24px 54px rgba(0, 0, 0, 0.72), 0 0 28px rgba(216, 191, 140, 0.18); }
  .hh-game-wheel__poster img { display: block; width: 100%; height: 100%; object-fit: cover; }
  .hh-game-wheel__wash { position: absolute; inset: 0; background: linear-gradient(180deg, transparent 58%, rgba(11, 11, 12, .78)); }
  .hh-game-wheel__ready { position: absolute; bottom: 8px; left: 9px; display: flex; align-items: center; padding: 3px 7px; border-radius: 6px; background: rgba(10, 11, 16, .8); border: 1px solid rgba(216, 191, 140, 0.26); color: #f0dbb0; font: 600 9px/1 var(--v2-font-body, var(--font-ui, system-ui)); letter-spacing: .04em; }
  .hh-game-wheel__favorite { position: absolute; top: 8px; right: 8px; display: grid; width: 24px; height: 24px; place-items: center; border-radius: 999px; background: rgba(10, 11, 16, .8); color: #ff9eb5; }
  .hh-game-wheel__monogram { position: absolute; inset: 0; display: grid; place-items: center; color: rgba(255, 252, 245, 0.88); font: 600 3.6rem/1 var(--v2-font-heading, var(--font-display, serif)); text-shadow: 0 10px 26px rgba(0, 0, 0, 0.56); }
  .hh-game-wheel__card > strong { position: absolute; right: -16%; bottom: -21px; left: -16%; overflow: hidden; color: inherit; font: 600 10px/1.1 var(--v2-font-body, var(--font-ui, system-ui)); text-align: center; text-overflow: ellipsis; white-space: nowrap; }
  .hh-game-wheel__empty { display: flex; flex: 1; min-height: 0; align-items: center; justify-content: center; gap: 14px; padding: 20px; }
  .hh-game-wheel__empty > span { display: grid; width: 52px; height: 52px; place-items: center; border: 1px solid var(--wheel-line); border-radius: 2px; color: var(--wheel-accent); }
  .hh-game-wheel__empty > div:not(.hh-game-wheel__empty-actions) { display: grid; gap: 5px; min-width: 0; }
  .hh-game-wheel__empty strong { color: var(--wheel-ink); font-size: .88rem; }
  .hh-game-wheel__empty small { color: var(--v2-color-text-muted, #78736a); font-size: .68rem; }
  .hh-game-wheel__empty-actions { display: flex; flex-wrap: wrap; gap: 6px; }
  .hh-game-wheel__empty-actions button { display: inline-flex; align-items: center; gap: 5px; min-height: 36px; padding: 0 11px; border: 1px solid var(--wheel-line); border-radius: 2px; background: var(--v2-color-surface-raised, #161619); color: var(--wheel-ink); cursor: pointer; }
  .hh-game-wheel__empty-actions button:focus-visible { outline: 2px solid var(--wheel-ink); outline-offset: 2px; }
  .hh-game-wheel__foot { display: flex; justify-content: flex-end; gap: 12px; padding: 6px 12px 6px; color: var(--v2-color-text-muted, #78736a); font: 500 9px/1 var(--v2-font-body, var(--font-ui, system-ui)); font-variant-numeric: tabular-nums; }
  .hh-game-wheel__foot b { margin-right: 4px; color: var(--wheel-accent); font-family: var(--v2-font-mono, monospace); }
  @media (max-width: 900px), (max-height: 620px) {
    .hh-game-wheel__head { padding: 6px 9px 3px; }
    .hh-game-wheel__head h1 { font-size: 1rem; }
    .hh-game-wheel__card { width: clamp(96px, 14.5vw, 150px); transform: translateX(calc(-50% + var(--offset) * clamp(72px, 10vw, 116px))) translateY(calc(var(--abs) * 7px)) rotateY(calc(var(--offset) * -6deg)) scale(calc(1 - var(--abs) * .11)); }
    .hh-game-wheel__card.focused { transform: translateX(-50%) translateY(-5px) scale(1); }
    .hh-game-wheel__foot { gap: 7px; padding-inline: 9px; font-size: 7px; }
  }
  @media (prefers-reduced-motion: reduce) { .hh-game-wheel__card { transition: none; } }
  :global(:root[data-motion="reduce"]) .hh-game-wheel__card { transition: none; }
</style>
