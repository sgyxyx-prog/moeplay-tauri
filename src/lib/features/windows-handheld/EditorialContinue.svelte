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
      ? Math.max(190, Math.floor((availableWidth - 88 - (recent.length - 1) * 14) / Math.max(1, recent.length)))
      : 214,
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
  const metaLine = $derived.by(() => {
    const item = effectiveSelected;
    if (!item) return "";
    const parts = [kinds[item.kind]];
    if (item.metadata?.developer) parts.push(item.metadata.developer);
    if (item.metadata?.releaseYear) parts.push(String(item.metadata.releaseYear));
    if (item.metadata?.rating && item.metadata.rating > 0) parts.push(`${item.metadata.rating.toFixed(1)} 分`);
    return parts.join(" · ");
  });
  const displayTags = $derived((effectiveSelected?.metadata?.tags ?? []).slice(0, 3));
  const summaryLine = $derived(
    effectiveSelected?.description?.trim()
      || (effectiveSelected?.subtitle && effectiveSelected.subtitle !== effectiveSelected.progressLabel ? effectiveSelected.subtitle : ""),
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
    <!-- Full-bleed PS5/Switch-inspired stage — zero box border, seamless dissolve into dark canvas -->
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
          <strong>{Array.from(effectiveSelected.title).slice(0, 1).join("")}</strong>
        </div>
      {/if}
      <div class="stage-copy">
        <p class="meta-line">{metaLine}{#if effectiveSelected.favorite} · 已收藏{/if}</p>
        <h1 title={effectiveSelected.title}>{effectiveSelected.title}</h1>
        <p class="progress-label">
          {effectiveSelected.progressLabel}{#if displayTags.length} · {displayTags.join(" / ")}{/if}
        </p>
        {#if summaryLine}
          <p class="stage-synopsis">{summaryLine}</p>
        {/if}
        {#if effectiveSelected.progress !== null}
          <progress value={effectiveSelected.progress} max="1" aria-label="内容进度"></progress>
        {/if}
        <div class="stage-actions">
          <button
            class="primary"
            disabled={!effectiveSelected.actions.some((action) => (action.id === "open" || action.id === "launch") && action.enabled)}
            onclick={() => onopen(effectiveSelected)}
          >
            <Icon name={effectiveSelected.kind === "game" ? "play" : "play"} size={18} />
            {effectiveSelected.primaryLabel}
          </button>
          <button class="secondary" onclick={onmore}>
            作品操作
          </button>
          {#if usingFallback}
            <button class="quiet" onclick={onlibrary}>
              全部藏馆 <Icon name="arrowRight" size={15} />
            </button>
          {/if}
        </div>
      </div>
    </section>

    {#if recent.length > 1}
      <section class="recent-section" aria-label="最近使用">
        <div class="section-heading">
          <h2>{usingFallback ? "你的藏馆" : "最近游玩"}</h2>
          <button onclick={onlibrary}>全部 <Icon name="arrowRight" size={14} /></button>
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
              <span>{album.title}</span>
              <small>{album.members.length}</small>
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
    gap: 12px;
    padding: 0;
    scrollbar-width: thin;
    scrollbar-color: rgba(255, 255, 255, 0.16) transparent;
  }

  /* Edge-to-edge borderless hero canvas — PS5 / SteamOS philosophy */
  .feature-stage {
    position: relative;
    isolation: isolate;
    flex: none;
    height: clamp(320px, 50vh, 540px);
    min-height: 310px;
    margin: calc(var(--hh-gap) * -1.05) calc(var(--hh-gap) * -1.7) 0;
    overflow: hidden;
    background: #0b0b0d;
  }
  .immersive-home.solo .feature-stage {
    height: auto;
    flex: 1;
    min-height: 350px;
    margin-bottom: calc(var(--hh-gap) * -1.05);
  }
  .feature-stage::after {
    content: "";
    position: absolute;
    inset: 0;
    pointer-events: none;
    background:
      linear-gradient(90deg, #0b0b0d 0%, rgba(11, 11, 13, 0.92) 32%, rgba(11, 11, 13, 0.45) 60%, rgba(11, 11, 13, 0.08) 88%),
      linear-gradient(180deg, rgba(11, 11, 13, 0.55) 0%, transparent 24%, transparent 62%, #0b0b0d 100%);
  }

  .stage-art {
    position: absolute;
    right: 0;
    top: 0;
    height: 100%;
    width: 62%;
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
    object-position: 78% 18%;
    opacity: 0.84;
  }

  .stage-pattern {
    position: absolute;
    right: 6%;
    top: 0;
    bottom: 0;
    width: 38%;
    display: grid;
    place-items: center;
    pointer-events: none;
  }
  .stage-pattern strong {
    font-family: "Shippori Mincho", "Noto Serif SC", Georgia, serif;
    font-size: clamp(120px, 16vw, 240px);
    font-weight: 500;
    color: rgba(255, 255, 255, 0.06);
    line-height: 1;
  }

  .stage-copy {
    position: relative;
    z-index: 1;
    width: min(58%, 680px);
    height: 100%;
    padding: 24px clamp(28px, 3.6vw, 56px) clamp(26px, 3.8vh, 44px);
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: flex-end;
    gap: 10px;
  }
  .meta-line {
    font-size: 13px;
    font-weight: 500;
    letter-spacing: 0.02em;
    color: rgba(245, 245, 247, 0.62);
  }
  h1, h2, p { margin: 0; }
  h1 {
    max-width: 100%;
    flex-shrink: 0;
    font-family: "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif;
    font-size: clamp(32px, 3.6vw, 58px);
    line-height: 1.08;
    font-weight: 600;
    letter-spacing: -0.025em;
    color: #ffffff;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    overflow-wrap: anywhere;
  }
  .progress-label {
    flex-shrink: 0;
    font-size: 14px;
    font-weight: 450;
    color: rgba(245, 245, 247, 0.72);
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .stage-synopsis {
    max-width: 46ch;
    font-size: 13px;
    line-height: 1.5;
    color: rgba(245, 245, 247, 0.48);
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 1;
    line-clamp: 1;
    overflow: hidden;
  }
  progress {
    width: min(320px, 100%);
    height: 3px;
    accent-color: #ffffff;
  }

  .stage-actions {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
    margin-top: 8px;
  }
  button {
    font: inherit;
    cursor: pointer;
    min-height: var(--hh-target, 44px);
  }
  /* PS5 iconic high-contrast pure white pill CTA — zero metallic gradients */
  .stage-actions button,
  .welcome-actions button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    border-radius: 999px;
    padding: 0 24px;
    font-size: 14px;
    font-weight: 650;
    transition: background 140ms ease, color 140ms ease, transform 140ms ease;
  }
  .primary {
    min-width: 144px;
    background: #ffffff;
    border: 1px solid #ffffff;
    color: #0b0b0d !important;
  }
  .primary:hover:not(:disabled) {
    background: #e5e5ea;
    border-color: #e5e5ea;
  }
  .primary:disabled { opacity: 0.4; cursor: default; }
  .secondary {
    background: rgba(255, 255, 255, 0.1);
    border: 1px solid rgba(255, 255, 255, 0.16);
    color: #f5f5f7;
  }
  .secondary:hover {
    background: rgba(255, 255, 255, 0.18);
  }
  .quiet {
    background: transparent;
    border: 0;
    padding-inline: 12px;
    color: rgba(245, 245, 247, 0.68);
  }
  .quiet:hover { color: #ffffff; }
  button:focus-visible { outline: 2px solid #ffffff; outline-offset: 3px; }

  /* Switch / PS5 clean bottom horizontal game shelf */
  .recent-section {
    flex: none;
    min-height: 0;
    padding: 6px 0 4px;
  }
  .section-heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 10px;
  }
  h2 {
    font-size: 15px;
    font-weight: 600;
    letter-spacing: 0.02em;
    color: rgba(245, 245, 247, 0.72);
  }
  .section-heading button {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-height: 32px;
    padding: 0 4px;
    border: 0;
    background: transparent;
    color: rgba(245, 245, 247, 0.56);
    font-size: 13px;
    font-weight: 500;
  }
  .section-heading button:hover { color: #ffffff; }

  .recent-rail {
    height: 174px;
    min-height: 174px;
    padding: 6px 0;
    box-sizing: border-box;
  }
  .recent-rail :global(.wh-virtual-list) { --wh-gap: 16px; }
  /* Crisp double-gap Switch/PS5 focus ring on clean flat tiles */
  .recent-card {
    position: relative;
    display: flex;
    flex-direction: column;
    width: 100%;
    height: calc(100% - 8px);
    padding: 0;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: #f5f5f7;
    text-align: left;
    transition: transform 180ms cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  .recent-card.selected {
    transform: translateY(-2px);
  }
  .thumb {
    position: relative;
    flex: 1;
    min-height: 0;
    width: 100%;
    display: grid;
    place-items: center;
    overflow: hidden;
    border-radius: 6px;
    background: #18181b;
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.08);
    transition: box-shadow 160ms ease;
  }
  .recent-card:hover .thumb {
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.28);
  }
  .recent-card.selected .thumb {
    box-shadow: 0 0 0 2px #0b0b0d, 0 0 0 4px #ffffff;
  }
  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .recent-meta {
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding: 8px 2px 0;
    min-width: 0;
  }
  .recent-title,
  .recent-card small {
    display: block;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .recent-title {
    font-size: 13px;
    font-weight: 600;
    color: rgba(245, 245, 247, 0.72);
    transition: color 140ms ease;
  }
  .recent-card.selected .recent-title { color: #ffffff; }
  .recent-card small { font-size: 11px; color: rgba(245, 245, 247, 0.42); }

  .pinned-section {
    flex: none;
    padding: 8px 0 4px;
  }
  .pinned-section > div {
    display: flex;
    gap: 10px;
    overflow: auto;
    margin-top: 8px;
  }
  .pinned-section button {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 38px;
    white-space: nowrap;
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 6px;
    background: #141417;
    color: #f5f5f7;
    padding: 0 14px;
    font-size: 13px;
  }
  .pinned-section button:hover { border-color: rgba(255, 255, 255, 0.36); }
  .pinned-section small { color: rgba(245, 245, 247, 0.45); }

  .welcome {
    position: relative;
    isolation: isolate;
    min-height: 100%;
    margin: calc(var(--hh-gap) * -1.05) calc(var(--hh-gap) * -1.7);
    display: flex;
    align-items: center;
    padding: clamp(32px, 5vw, 72px);
    box-sizing: border-box;
    overflow: hidden;
    background: #0b0b0d;
    color: #f5f5f7;
  }
  .welcome-art {
    position: absolute;
    right: 0;
    top: 0;
    width: 64%;
    height: 100%;
    object-fit: cover;
    object-position: 75% 20%;
    opacity: 0.42;
    mask-image: linear-gradient(90deg, transparent 0%, #000 62%);
    -webkit-mask-image: linear-gradient(90deg, transparent 0%, #000 62%);
    z-index: -1;
  }
  .welcome-copy {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 14px;
    max-width: 540px;
  }
  .welcome p { color: rgba(245, 245, 247, 0.62); font-size: 15px; line-height: 1.6; }
  .welcome-actions { display: flex; gap: 10px; flex-wrap: wrap; margin-top: 6px; }

  @media (max-width: 960px) {
    .feature-stage { min-height: 280px; height: clamp(280px, 46vh, 400px); margin: -10px -10px 0; }
    .stage-copy { width: 78%; padding: 18px; }
    .stage-art:not(.wide) { width: 52%; }
    .stage-art.character { width: 68%; }
    .stage-synopsis { display: none; }
  }
  @media (max-height: 550px) {
    .feature-stage { min-height: 244px; height: 244px; }
    .immersive-home.solo .feature-stage { min-height: 244px; }
    .stage-copy { width: 82%; padding: 14px 18px; gap: 5px; justify-content: center; }
    .meta-line, .stage-synopsis { display: none; }
    .stage-copy h1 { font-size: 26px; -webkit-line-clamp: 2; line-clamp: 2; }
    .stage-actions { margin-top: 2px; }
    .stage-actions button { min-height: 40px; padding: 0 14px; min-width: 0; }
    .recent-rail { height: 144px; min-height: 144px; }
  }
  @media (prefers-reduced-motion: reduce) {
    .recent-card, .thumb, .stage-actions button { transition: none; }
  }
</style>
