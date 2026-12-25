<script lang="ts">
  import Icon from "../../components/Icon.svelte";
  import VirtualList from "./VirtualList.svelte";
  import WorkFallback from "./WorkFallback.svelte";
  import animeBackdrop from "../../assets/themes/borderless-lumen/wallpaper-1-v245.webp";
  import { catalogStore } from "./catalog.svelte";
  import type { HandheldContentItem } from "./types";

  let {
    items,
    fallbackItems = [],
    selected,
    recentOffset,
    availableWidth,
    onrecentScroll,
    onselect,
    onopen,
    onmore,
    onalbum,
    onlibrary,
    onsearch,
    onimport,
  }: {
    items: HandheldContentItem[];
    fallbackItems?: HandheldContentItem[];
    selected: HandheldContentItem | null;
    recentOffset: number;
    availableWidth: number;
    onrecentScroll: (offset: number) => void;
    onselect: (item: HandheldContentItem) => void;
    onopen: (item: HandheldContentItem) => void;
    onmore: () => void;
    onalbum: (id: string) => void;
    onlibrary: () => void;
    onsearch: () => void;
    onimport: () => void;
  } = $props();

  const kinds = { game: "游戏", anime: "番剧", comic: "漫画", novel: "小说" };
  const kindIcon = { game: "gamepad", anime: "film", comic: "image", novel: "book" };

  let fallbackSelectedId = $state<string | null>(null);
  const usingFallback = $derived(!selected && items.length === 0 && fallbackItems.length > 0);
  const effectiveItems = $derived(usingFallback ? fallbackItems : items);
  const effectiveSelected = $derived(
    usingFallback
      ? (fallbackItems.find((item) => item.id === fallbackSelectedId) ?? fallbackItems[0] ?? null)
      : selected,
  );

  const recent = $derived(effectiveItems.slice(0, 24));
  const recentCardWidth = $derived(
    recent.length <= 4
      ? Math.max(190, Math.floor((availableWidth - 80 - (recent.length - 1) * 14) / Math.max(1, recent.length)))
      : 236,
  );
  const pinned = $derived(catalogStore.albums.filter((album) => album.pinned).slice(0, 4));
  let failedImages = $state<string[]>([]);
  let fallbackFailed = $state(false);
  const coverSrc = $derived(
    effectiveSelected?.cover?.src && !failedImages.includes(effectiveSelected.cover.src)
      ? effectiveSelected.cover.src
      : null,
  );
  const backdropSrc = $derived(
    effectiveSelected?.hero?.src && !failedImages.includes(effectiveSelected.hero.src)
      ? effectiveSelected.hero.src
      : coverSrc,
  );
  const wideArt = $derived(
    Boolean(
      effectiveSelected?.hero?.src
      && effectiveSelected.hero.src !== effectiveSelected.cover?.src
      && backdropSrc === effectiveSelected.hero.src,
    ),
  );
  function imageFailed(src: string) {
    if (!failedImages.includes(src)) failedImages = [...failedImages, src];
  }
  function handleSelect(item: HandheldContentItem) {
    if (usingFallback) fallbackSelectedId = item.id;
    onselect(item);
  }
</script>

{#if effectiveSelected}
  <div class="immersive-home" class:solo={recent.length === 1 && !pinned.length}>
    <section class="feature-stage" aria-label="继续当前作品">
      {#if backdropSrc}
        <img
          class:wide={wideArt}
          class="stage-art"
          src={backdropSrc}
          alt=""
          decoding="async"
          onerror={() => imageFailed(backdropSrc)}
        />
      {:else if !fallbackFailed}
        <img
          class="stage-art character"
          src={animeBackdrop}
          alt=""
          decoding="async"
          onerror={() => (fallbackFailed = true)}
        />
      {:else}
        <div class="stage-pattern" aria-hidden="true">
          <span>{kinds[effectiveSelected.kind]}</span>
          <strong>{Array.from(effectiveSelected.title).slice(0, 2).join("")}</strong>
          <i></i>
        </div>
      {/if}
      <div class="stage-copy">
        <span class="type-pill">
          <Icon name={kindIcon[effectiveSelected.kind]} size={15} />
          {kinds[effectiveSelected.kind]} · {usingFallback ? "精选直达" : "接着上次"}
        </span>
        <h1 title={effectiveSelected.title}>{effectiveSelected.title}</h1>
        <p class="progress-label">{effectiveSelected.progressLabel}</p>
        {#if effectiveSelected.progress !== null}
          <progress value={effectiveSelected.progress} max="1" aria-label="内容进度"></progress>
        {/if}
        <div class="stage-actions">
          <button
            class="primary"
            disabled={!effectiveSelected.actions.some((action) => (action.id === "open" || action.id === "launch") && action.enabled)}
            onclick={() => onopen(effectiveSelected)}
          >
            <Icon name={effectiveSelected.kind === "game" ? "gamepad" : "play"} size={19} />
            {effectiveSelected.primaryLabel}
          </button>
          <button class="secondary" onclick={onmore}>
            <Icon name="grid" size={17} />
            作品操作
          </button>
          {#if usingFallback}
            <button class="ghost" onclick={onlibrary}>
              <Icon name="collection" size={17} />
              全部藏馆
            </button>
          {/if}
        </div>
      </div>
    </section>

    {#if recent.length > 1}
      <section class="recent-section" aria-label="最近使用">
        <div class="section-heading">
          <div>
            <h2>{usingFallback ? "随时开玩" : "继续探索"}</h2>
            <span>{usingFallback ? "从你的收藏库里选一部开始" : "你的故事，从这里接上"}</span>
          </div>
          <button onclick={onlibrary}>进入藏馆 <Icon name="arrowRight" size={16} /></button>
        </div>
        <div class="recent-rail">
          <VirtualList
            items={recent}
            itemKey={(item) => item.id}
            orientation="horizontal"
            estimateSize={recentCardWidth}
            focusId={effectiveSelected.id}
            initialScrollOffset={recentOffset}
            onscroll={onrecentScroll}
            label="最近使用作品"
            onselect={handleSelect}
          >
            {#snippet children(item)}
              <button
                class="recent-card"
                class:selected={effectiveSelected.id === item.id}
                aria-label={item.title + "，" + item.progressLabel}
                onclick={() => handleSelect(item)}
                ondblclick={() => onopen(item)}
              >
                <span class="thumb">
                  {#if item.cover?.src && !failedImages.includes(item.cover.src)}
                    <img
                      src={item.cover.src}
                      alt=""
                      loading="lazy"
                      decoding="async"
                      onerror={() => imageFailed(item.cover!.src)}
                    />
                  {:else}
                    <WorkFallback title={item.title} kind={item.kind} />
                  {/if}
                </span>
                <span class="recent-meta">
                  <span class="recent-title">{item.title}</span>
                  <small>{item.progressLabel}</small>
                </span>
              </button>
            {/snippet}
          </VirtualList>
        </div>
      </section>
    {/if}

    {#if pinned.length}
      <section class="pinned-section" aria-label="置顶专题">
        <h2>置顶专题</h2>
        <div>
          {#each pinned as album}
            <button onclick={() => onalbum(album.id)}>
              <Icon name="collection" size={17} />
              <span>{album.title}</span>
              <small>{album.members.length} 部作品</small>
            </button>
          {/each}
        </div>
      </section>
    {/if}
  </div>
{:else}
  <div class="welcome">
    <img class="welcome-art" src={animeBackdrop} alt="" aria-hidden="true" />
    <div class="welcome-copy">
      <span class="welcome-eyebrow">MOEGAME · HANDHELD CONSOLE</span>
      <h1>从喜欢的作品开始</h1>
      <p>游玩、观看番剧或阅读漫画小说后，这里会自动接上你的进度。</p>
      <div class="welcome-actions">
        <button class="primary" onclick={onlibrary}>打开藏馆</button>
        <button class="secondary" onclick={onimport}>导入游戏</button>
        <button class="secondary" onclick={onsearch}>搜索作品</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .immersive-home {
    min-height: 0;
    height: 100%;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 0 0 12px;
    scrollbar-width: thin;
    scrollbar-color: rgba(216, 191, 140, 0.28) transparent;
  }

  .feature-stage {
    position: relative;
    isolation: isolate;
    flex: none;
    height: clamp(300px, 46vh, 520px);
    min-height: 300px;
    overflow: hidden;
    border-radius: 16px;
    border: 1px solid rgba(244, 239, 230, 0.11);
    background:
      radial-gradient(circle at 82% 24%, color-mix(in srgb, var(--hh-accent, #d8bf8c) 26%, transparent), transparent 48%),
      linear-gradient(125deg, #0b0c10 0%, #121319 64%, #19181f 100%);
    box-shadow: 0 24px 64px rgba(0, 0, 0, 0.56);
  }
  .immersive-home.solo .feature-stage {
    height: auto;
    flex: 1;
    min-height: 350px;
  }
  .feature-stage::after {
    content: "";
    position: absolute;
    inset: 0;
    pointer-events: none;
    background:
      linear-gradient(90deg, #090a0e 0%, rgba(9, 10, 14, 0.92) 26%, rgba(9, 10, 14, 0.62) 52%, rgba(9, 10, 14, 0.16) 80%),
      linear-gradient(0deg, rgba(9, 10, 14, 0.72), transparent 46%);
  }
  .feature-stage::before {
    content: "";
    position: absolute;
    inset: auto auto 0 0;
    width: 34%;
    height: 2px;
    background: linear-gradient(90deg, #d8bf8c, transparent);
    z-index: 2;
  }

  .stage-art {
    position: absolute;
    right: 0;
    top: 0;
    height: 100%;
    width: 57%;
    object-fit: contain;
    object-position: center right;
  }
  .stage-art.wide {
    right: 0;
    width: 100%;
    object-fit: cover;
    object-position: center;
  }
  .stage-art.character {
    right: 0;
    width: 70%;
    object-fit: cover;
    object-position: 75% 20%;
    opacity: 0.72;
  }

  .stage-pattern {
    position: absolute;
    right: 5%;
    top: 10%;
    bottom: 10%;
    width: 42%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    overflow: hidden;
    border: 1px solid rgba(216, 191, 140, 0.22);
    border-radius: 18px;
    background: radial-gradient(circle at 50% 35%, rgba(216, 191, 140, 0.14), rgba(14, 15, 20, 0.85));
    color: #f4efe6;
  }
  .stage-pattern span {
    font-size: 12px;
    font-weight: 700;
    letter-spacing: 0.24em;
    color: #d8bf8c;
  }
  .stage-pattern strong {
    font-family: "Shippori Mincho", "Noto Serif SC", Georgia, serif;
    font-size: clamp(56px, 8vw, 132px);
    line-height: 1;
    letter-spacing: -0.06em;
  }
  .stage-pattern i {
    width: 24%;
    height: 2px;
    background: linear-gradient(90deg, transparent, #d8bf8c, transparent);
  }

  .stage-copy {
    position: relative;
    z-index: 1;
    width: min(58%, 680px);
    height: 100%;
    padding: clamp(24px, 3.4vw, 56px);
    padding-bottom: clamp(28px, 4.5vh, 62px);
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: flex-end;
    gap: clamp(8px, 1.2vh, 14px);
  }
  .type-pill {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 5px 11px;
    border-radius: 999px;
    background: rgba(216, 191, 140, 0.12);
    border: 1px solid rgba(216, 191, 140, 0.34);
    color: #e6cfa1;
    font-size: 12px;
    font-weight: 650;
    letter-spacing: 0.1em;
  }
  h1, h2, p { margin: 0; }
  h1 {
    max-width: 100%;
    flex-shrink: 0;
    font-family: "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif;
    font-size: clamp(30px, 3.4vw, 58px);
    line-height: 1.1;
    font-weight: 600;
    letter-spacing: -0.03em;
    color: #f7f3eb;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    overflow: hidden;
    overflow-wrap: anywhere;
    text-shadow: 0 4px 24px rgba(0, 0, 0, 0.65);
  }
  .progress-label {
    flex-shrink: 0;
    font-size: var(--hh-aux);
    font-weight: 500;
    color: rgba(244, 239, 230, 0.72);
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  progress {
    width: min(380px, 100%);
    height: 4px;
    accent-color: #d8bf8c;
    border-radius: 999px;
  }
  .stage-actions {
    flex-shrink: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    margin-top: 8px;
  }
  button {
    font: inherit;
    cursor: pointer;
    min-height: var(--hh-target, 48px);
  }
  .stage-actions button,
  .welcome-actions button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-width: 132px;
    border-radius: 10px;
    padding: 10px 20px;
    font-weight: 650;
    transition: transform 160ms ease, background 160ms ease, border-color 160ms ease;
  }
  .primary {
    background: linear-gradient(135deg, #efe2c6 0%, #d5b880 100%);
    border: 1px solid #f5ebd5;
    color: #14110b !important;
    box-shadow: 0 8px 24px rgba(216, 191, 140, 0.24);
  }
  .primary:hover:not(:disabled) {
    background: linear-gradient(135deg, #f7edd7 0%, #e0c590 100%);
    transform: translateY(-1px);
  }
  .primary:disabled {
    opacity: 0.45;
    box-shadow: none;
    cursor: default;
  }
  .secondary {
    background: rgba(18, 19, 24, 0.78);
    border: 1px solid rgba(244, 239, 230, 0.24);
    color: #f4efe6;
    backdrop-filter: blur(12px);
  }
  .secondary:hover {
    background: rgba(34, 36, 44, 0.9);
    border-color: rgba(216, 191, 140, 0.5);
  }
  .ghost {
    background: transparent;
    border: 1px solid rgba(244, 239, 230, 0.14);
    color: rgba(244, 239, 230, 0.8);
  }
  .ghost:hover {
    background: rgba(255, 255, 255, 0.06);
    border-color: rgba(244, 239, 230, 0.3);
  }
  button:focus-visible {
    outline: 2px solid #e6cfa1;
    outline-offset: 3px;
  }

  .recent-section {
    flex: none;
    min-height: 0;
    padding: 15px 18px 16px;
    border: 1px solid rgba(244, 239, 230, 0.08);
    border-radius: 16px;
    background: rgba(16, 17, 22, 0.84);
  }
  .section-heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 12px;
    gap: 16px;
  }
  .section-heading > div {
    display: flex;
    align-items: baseline;
    gap: 12px;
    min-width: 0;
  }
  h2 {
    font-size: clamp(18px, 1.5vw, 24px);
    font-weight: 680;
    letter-spacing: -0.02em;
    color: #f4efe6;
  }
  .section-heading span {
    color: rgba(244, 239, 230, 0.52);
    font-size: var(--hh-aux);
  }
  .section-heading button {
    display: flex;
    align-items: center;
    gap: 5px;
    min-height: 40px;
    padding: 0 10px;
    border: 1px solid rgba(216, 191, 140, 0.24);
    border-radius: 999px;
    background: rgba(216, 191, 140, 0.08);
    color: #e6cfa1;
    font-size: 13px;
    font-weight: 600;
    white-space: nowrap;
  }
  .section-heading button:hover {
    background: rgba(216, 191, 140, 0.16);
  }

  .recent-rail {
    height: 170px;
    min-height: 170px;
  }
  .recent-rail :global(.wh-virtual-list) {
    --wh-gap: 12px;
  }
  .recent-card {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 0;
    width: 100%;
    height: 100%;
    padding: 0;
    border: 1px solid rgba(244, 239, 230, 0.1);
    border-radius: 12px;
    background: #14161c;
    color: #f4efe6;
    text-align: left;
    overflow: hidden;
    transition: border-color 180ms ease, transform 180ms ease, box-shadow 180ms ease;
  }
  .recent-card:hover {
    border-color: rgba(216, 191, 140, 0.4);
  }
  .recent-card.selected {
    border: 2px solid #d8bf8c;
    box-shadow: 0 0 0 3px rgba(216, 191, 140, 0.18), 0 10px 26px rgba(0, 0, 0, 0.45);
  }
  .thumb {
    height: 104px;
    flex: none;
    display: grid;
    place-items: center;
    overflow: hidden;
    background: #111218;
  }
  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .recent-meta {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 2px;
    flex: 1;
    min-width: 0;
    padding: 6px 11px;
  }
  .recent-title,
  .recent-card small {
    display: block;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .recent-title {
    font-size: var(--hh-aux);
    font-weight: 650;
    color: #f4efe6;
  }
  .recent-card small {
    font-size: 12px;
    color: rgba(244, 239, 230, 0.54);
  }

  .pinned-section {
    flex: none;
    padding: 14px 18px;
    border: 1px solid rgba(244, 239, 230, 0.08);
    border-radius: 16px;
    background: rgba(16, 17, 22, 0.84);
  }
  .pinned-section > div {
    display: flex;
    gap: 10px;
    overflow: auto;
    margin-top: 10px;
  }
  .pinned-section button {
    display: flex;
    align-items: center;
    gap: 8px;
    white-space: nowrap;
    border: 1px solid rgba(244, 239, 230, 0.12);
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.04);
    color: #f4efe6;
    padding: 8px 14px;
  }
  .pinned-section button:hover {
    border-color: rgba(216, 191, 140, 0.45);
  }
  .pinned-section small {
    color: rgba(244, 239, 230, 0.52);
  }

  .welcome {
    position: relative;
    isolation: isolate;
    min-height: 100%;
    display: flex;
    align-items: center;
    padding: clamp(28px, 5vw, 68px);
    box-sizing: border-box;
    overflow: hidden;
    border: 1px solid rgba(244, 239, 230, 0.1);
    border-radius: 18px;
    background: linear-gradient(135deg, #0b0c10 0%, #14151c 62%, #1d1915 100%);
    color: #f4efe6;
  }
  .welcome-art {
    position: absolute;
    right: 0;
    top: 0;
    width: 64%;
    height: 100%;
    object-fit: cover;
    object-position: 75% 20%;
    opacity: 0.34;
    mask-image: linear-gradient(90deg, transparent 0%, #000 65%);
    -webkit-mask-image: linear-gradient(90deg, transparent 0%, #000 65%);
    z-index: -1;
  }
  .welcome-copy {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 14px;
    max-width: 580px;
  }
  .welcome-eyebrow {
    font-family: var(--font-mono, monospace);
    font-size: 11px;
    letter-spacing: 0.22em;
    color: #d8bf8c;
  }
  .welcome p {
    color: rgba(244, 239, 230, 0.66);
    font-size: var(--hh-body);
    line-height: 1.6;
  }
  .welcome-actions {
    display: flex;
    gap: 10px;
    flex-wrap: wrap;
    margin-top: 6px;
  }

  @media (max-width: 960px) {
    .feature-stage { min-height: 300px; height: clamp(300px, 48vh, 440px); }
    .stage-copy { width: 76%; padding: 22px; }
    .stage-art:not(.wide) { width: 52%; }
    .stage-art.character { width: 70%; }
    .section-heading span { display: none; }
    .recent-section { padding: 12px; }
  }
  @media (max-height: 550px) {
    .feature-stage { min-height: 246px; height: 246px; }
    .immersive-home.solo .feature-stage { min-height: 246px; }
    .stage-copy { width: 82%; padding: 15px; gap: 5px; justify-content: center; }
    .stage-copy .type-pill { display: none; }
    .stage-copy h1 { font-size: 26px; -webkit-line-clamp: 2; line-clamp: 2; }
    .stage-actions { margin-top: 2px; }
    .stage-actions button { min-height: 44px; padding: 6px 12px; min-width: 0; }
    .recent-rail { height: 158px; min-height: 158px; }
    .thumb { height: 92px; }
  }
  @media (prefers-reduced-motion: reduce) {
    .feature-stage, .recent-card, .stage-actions button { transition: none; }
  }
</style>
