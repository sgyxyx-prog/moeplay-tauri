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
      : 228,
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
  const metaChips = $derived.by(() => {
    const item = effectiveSelected;
    if (!item) return [];
    const out: string[] = [];
    if (item.metadata?.developer) out.push(item.metadata.developer);
    if (item.metadata?.releaseYear) out.push(String(item.metadata.releaseYear));
    if (item.metadata?.rating && item.metadata.rating > 0) out.push(`★ ${item.metadata.rating.toFixed(1)}`);
    return out;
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
      <div class="stage-badge" aria-hidden="true">
        <span class="stage-badge-dot"></span>
        <span>{effectiveSelected.installed ? "READY TO PLAY" : "ARCHIVE"}</span>
      </div>
      <div class="stage-copy">
        <div class="stage-eyebrow-row">
          <span class="type-pill">
            <Icon name={kindIcon[effectiveSelected.kind]} size={14} />
            {kinds[effectiveSelected.kind]} · {usingFallback ? "精选直达" : "接着上次"}
          </span>
          {#if effectiveSelected.favorite}
            <span class="fav-pill"><Icon name="heartFill" size={12} /> 已收藏</span>
          {/if}
          {#each metaChips as chip (chip)}
            <span class="meta-chip">{chip}</span>
          {/each}
        </div>
        <h1 title={effectiveSelected.title}>{effectiveSelected.title}</h1>
        <p class="progress-label">
          <span>{effectiveSelected.progressLabel}</span>
          {#if displayTags.length}
            <span class="tag-sep" aria-hidden="true">·</span>
            <span class="tag-inline">{displayTags.join(" / ")}</span>
          {/if}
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
            <span>{usingFallback ? "切换焦点即刻预览 · 按 A 启动" : "你的故事，从这里接上"}</span>
          </div>
          <button onclick={onlibrary}>进入藏馆 <Icon name="arrowRight" size={15} /></button>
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
                  {#if item.favorite}
                    <span class="thumb-fav" aria-hidden="true"><Icon name="heartFill" size={11} /></span>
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
              <Icon name="collection" size={16} />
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
    padding: 0 0 8px;
    scrollbar-width: thin;
    scrollbar-color: rgba(216, 191, 140, 0.28) transparent;
  }

  /* Seamless cinema hero stage floating on the console canvas */
  .feature-stage {
    position: relative;
    isolation: isolate;
    flex: none;
    height: clamp(316px, 49vh, 540px);
    min-height: 310px;
    overflow: hidden;
    border-radius: 18px;
    border: 1px solid rgba(247, 243, 235, 0.09);
    background:
      radial-gradient(ellipse 64% 80% at 80% 30%, color-mix(in srgb, var(--hh-accent, #d8bf8c) 24%, transparent), transparent 62%),
      linear-gradient(120deg, rgba(10, 11, 16, 0.96) 0%, rgba(15, 16, 22, 0.88) 58%, rgba(20, 18, 24, 0.82) 100%);
    box-shadow: 0 28px 72px rgba(0, 0, 0, 0.56);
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
      linear-gradient(90deg, rgba(8, 9, 13, 0.98) 0%, rgba(8, 9, 13, 0.9) 30%, rgba(8, 9, 13, 0.52) 56%, rgba(8, 9, 13, 0.12) 84%),
      linear-gradient(0deg, rgba(8, 9, 13, 0.82) 0%, transparent 48%);
  }
  .feature-stage::before {
    content: "";
    position: absolute;
    inset: auto auto 0 0;
    width: 38%;
    height: 2px;
    background: linear-gradient(90deg, #e6cfa1, rgba(216, 191, 140, 0.2), transparent);
    z-index: 2;
  }

  .stage-art {
    position: absolute;
    right: 0;
    top: 0;
    height: 100%;
    width: 60%;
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
    width: 72%;
    object-fit: cover;
    object-position: 76% 18%;
    opacity: 0.78;
  }

  .stage-pattern {
    position: absolute;
    right: 5%;
    top: 10%;
    bottom: 10%;
    width: 40%;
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

  .stage-badge {
    position: absolute;
    top: 18px;
    right: 20px;
    z-index: 2;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 5px 12px;
    border-radius: 999px;
    background: rgba(10, 11, 16, 0.62);
    border: 1px solid rgba(244, 239, 230, 0.14);
    backdrop-filter: blur(12px);
    color: rgba(244, 239, 230, 0.8);
    font-family: var(--font-mono, monospace);
    font-size: 10px;
    font-weight: 650;
    letter-spacing: 0.16em;
  }
  .stage-badge-dot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: #6ee7b7;
    box-shadow: 0 0 10px rgba(110, 231, 183, 0.8);
  }
  .stage-copy {
    position: relative;
    z-index: 1;
    width: min(60%, 700px);
    height: 100%;
    padding: clamp(22px, 3vw, 48px);
    padding-bottom: clamp(24px, 3.8vh, 48px);
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: flex-end;
    gap: clamp(7px, 1.05vh, 12px);
  }
  .stage-eyebrow-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }
  .type-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 11px;
    border-radius: 999px;
    background: rgba(216, 191, 140, 0.14);
    border: 1px solid rgba(216, 191, 140, 0.36);
    color: #f0dbb0;
    font-size: 12px;
    font-weight: 660;
    letter-spacing: 0.08em;
  }
  .fav-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 4px 10px;
    border-radius: 999px;
    background: rgba(244, 125, 155, 0.14);
    border: 1px solid rgba(244, 125, 155, 0.34);
    color: #ffb3c6;
    font-size: 11px;
    font-weight: 650;
  }
  .meta-chip {
    padding: 4px 9px;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.06);
    border: 1px solid rgba(255, 255, 255, 0.09);
    color: rgba(244, 239, 230, 0.72);
    font-size: 11px;
    font-family: var(--font-mono, monospace);
  }

  h1, h2, p { margin: 0; }
  h1 {
    max-width: 100%;
    flex-shrink: 0;
    font-family: "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif;
    font-size: clamp(30px, 3.3vw, 56px);
    line-height: 1.08;
    font-weight: 600;
    letter-spacing: -0.025em;
    color: #faf6ee;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    overflow-wrap: anywhere;
    text-shadow: 0 6px 28px rgba(0, 0, 0, 0.72);
  }
  .progress-label {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--hh-aux);
    font-weight: 560;
    color: rgba(244, 239, 230, 0.78);
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tag-sep { opacity: 0.4; }
  .tag-inline { color: rgba(216, 191, 140, 0.84); font-size: 12px; letter-spacing: 0.04em; }
  .stage-synopsis {
    max-width: 48ch;
    font-size: 13px;
    line-height: 1.5;
    color: rgba(244, 239, 230, 0.56);
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 1;
    line-clamp: 1;
    overflow: hidden;
  }
  progress {
    width: min(360px, 100%);
    height: 4px;
    accent-color: #d8bf8c;
    border-radius: 999px;
  }
  .stage-actions {
    flex-shrink: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    margin-top: 6px;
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
    min-width: 134px;
    border-radius: 11px;
    padding: 10px 22px;
    font-weight: 680;
    transition: transform 160ms ease, background 160ms ease, border-color 160ms ease, box-shadow 160ms ease;
  }
  .primary {
    background: linear-gradient(135deg, #f3e6cb 0%, #d4b57a 100%);
    border: 1px solid #faf1de;
    color: #14110b !important;
    box-shadow: 0 10px 28px rgba(216, 191, 140, 0.28);
  }
  .primary:hover:not(:disabled) {
    background: linear-gradient(135deg, #faf1dd 0%, #e1c58d 100%);
    transform: translateY(-1px);
    box-shadow: 0 14px 34px rgba(216, 191, 140, 0.36);
  }
  .primary:disabled { opacity: 0.45; box-shadow: none; cursor: default; }
  .secondary {
    background: rgba(18, 20, 27, 0.72);
    border: 1px solid rgba(244, 239, 230, 0.24);
    color: #f7f3eb;
    backdrop-filter: blur(14px);
  }
  .secondary:hover {
    background: rgba(34, 37, 48, 0.88);
    border-color: rgba(216, 191, 140, 0.55);
  }
  .ghost {
    background: rgba(255, 255, 255, 0.04);
    border: 1px solid rgba(244, 239, 230, 0.14);
    color: rgba(244, 239, 230, 0.84);
    backdrop-filter: blur(10px);
  }
  .ghost:hover {
    background: rgba(255, 255, 255, 0.09);
    border-color: rgba(244, 239, 230, 0.34);
  }
  button:focus-visible { outline: 2px solid #e6cfa1; outline-offset: 3px; }

  /* Open-air floating console shelf — no heavy nested gray wrapper box */
  .recent-section {
    flex: none;
    min-height: 0;
    padding: 4px 2px 0;
    border: 0;
    background: transparent;
  }
  .section-heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 10px;
    gap: 16px;
  }
  .section-heading > div {
    display: flex;
    align-items: baseline;
    gap: 12px;
    min-width: 0;
  }
  h2 {
    font-size: clamp(17px, 1.35vw, 22px);
    font-weight: 700;
    letter-spacing: -0.015em;
    color: #f7f3eb;
  }
  .section-heading span {
    color: rgba(244, 239, 230, 0.46);
    font-size: 13px;
  }
  .section-heading button {
    display: flex;
    align-items: center;
    gap: 5px;
    min-height: 36px;
    padding: 0 12px;
    border: 1px solid rgba(216, 191, 140, 0.24);
    border-radius: 999px;
    background: rgba(216, 191, 140, 0.08);
    color: #ecd6a7;
    font-size: 12px;
    font-weight: 640;
    white-space: nowrap;
  }
  .section-heading button:hover {
    background: rgba(216, 191, 140, 0.18);
    border-color: rgba(216, 191, 140, 0.48);
  }

  .recent-rail {
    height: 174px;
    min-height: 174px;
    padding-top: 6px;
    box-sizing: border-box;
  }
  .recent-rail :global(.wh-virtual-list) { --wh-gap: 14px; }
  /* Full-bleed console deck tiles with frosted obsidian gradient scrim */
  .recent-card {
    position: relative;
    display: block;
    width: 100%;
    height: calc(100% - 6px);
    padding: 0;
    border: 1px solid rgba(244, 239, 230, 0.12);
    border-radius: 14px;
    background: #101218;
    color: #faf6ee;
    text-align: left;
    overflow: hidden;
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.42);
    transition: border-color 180ms ease, transform 220ms cubic-bezier(0.22, 1, 0.36, 1), box-shadow 220ms ease;
  }
  .recent-card::after {
    content: "";
    position: absolute;
    left: 16%;
    right: 16%;
    bottom: 0;
    height: 2px;
    background: linear-gradient(90deg, transparent, #f0dbb0, transparent);
    opacity: 0;
    transition: opacity 200ms ease;
    z-index: 3;
  }
  .recent-card:hover {
    border-color: rgba(216, 191, 140, 0.48);
    transform: translateY(-2px);
  }
  .recent-card.selected {
    border: 2px solid #ecd6a7;
    transform: translateY(-5px);
    box-shadow: 0 0 0 3px rgba(216, 191, 140, 0.2), 0 20px 42px rgba(0, 0, 0, 0.62);
  }
  .recent-card.selected::after { opacity: 1; }
  .thumb {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    overflow: hidden;
    background: #101218;
  }
  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition: transform 320ms ease;
  }
  .recent-card.selected .thumb img { transform: scale(1.05); }
  .thumb-fav {
    position: absolute;
    top: 9px;
    right: 9px;
    width: 24px;
    height: 24px;
    display: grid;
    place-items: center;
    border-radius: 999px;
    background: rgba(10, 11, 16, 0.74);
    color: #ff9eb5;
    backdrop-filter: blur(8px);
    z-index: 2;
  }
  .recent-meta {
    position: absolute;
    inset: auto 0 0 0;
    z-index: 2;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    gap: 2px;
    min-width: 0;
    padding: 26px 13px 11px;
    background: linear-gradient(180deg, transparent 0%, rgba(8, 9, 13, 0.84) 44%, rgba(7, 8, 12, 0.96) 100%);
  }
  .recent-title,
  .recent-card small {
    display: block;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .recent-title { font-size: 13.5px; font-weight: 700; color: #faf6ee; text-shadow: 0 1px 6px rgba(0, 0, 0, 0.6); }
  .recent-card small { font-size: 11px; color: rgba(244, 239, 230, 0.64); }

  .pinned-section {
    flex: none;
    padding: 8px 2px 4px;
  }
  .pinned-section > div {
    display: flex;
    gap: 10px;
    overflow: auto;
    margin-top: 8px;
  }
  .pinned-section button {
    display: flex;
    align-items: center;
    gap: 8px;
    white-space: nowrap;
    border: 1px solid rgba(244, 239, 230, 0.12);
    border-radius: 10px;
    background: rgba(18, 20, 27, 0.85);
    color: #f4efe6;
    padding: 8px 14px;
  }
  .pinned-section button:hover { border-color: rgba(216, 191, 140, 0.45); }
  .pinned-section small { color: rgba(244, 239, 230, 0.52); }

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
    opacity: 0.36;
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
  .welcome p { color: rgba(244, 239, 230, 0.66); font-size: var(--hh-body); line-height: 1.6; }
  .welcome-actions { display: flex; gap: 10px; flex-wrap: wrap; margin-top: 6px; }

  @media (max-width: 960px) {
    .feature-stage { min-height: 290px; height: clamp(290px, 46vh, 420px); }
    .stage-badge {
    position: absolute;
    top: 18px;
    right: 20px;
    z-index: 2;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 5px 12px;
    border-radius: 999px;
    background: rgba(10, 11, 16, 0.62);
    border: 1px solid rgba(244, 239, 230, 0.14);
    backdrop-filter: blur(12px);
    color: rgba(244, 239, 230, 0.8);
    font-family: var(--font-mono, monospace);
    font-size: 10px;
    font-weight: 650;
    letter-spacing: 0.16em;
  }
  .stage-badge-dot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: #6ee7b7;
    box-shadow: 0 0 10px rgba(110, 231, 183, 0.8);
  }
  .stage-copy { width: 78%; padding: 20px; }
    .stage-art:not(.wide) { width: 52%; }
    .stage-art.character { width: 70%; }
    .section-heading span, .stage-synopsis, .meta-chip { display: none; }
  }
  @media (max-height: 550px) {
    .feature-stage { min-height: 246px; height: 246px; }
    .immersive-home.solo .feature-stage { min-height: 246px; }
    .stage-badge {
    position: absolute;
    top: 18px;
    right: 20px;
    z-index: 2;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 5px 12px;
    border-radius: 999px;
    background: rgba(10, 11, 16, 0.62);
    border: 1px solid rgba(244, 239, 230, 0.14);
    backdrop-filter: blur(12px);
    color: rgba(244, 239, 230, 0.8);
    font-family: var(--font-mono, monospace);
    font-size: 10px;
    font-weight: 650;
    letter-spacing: 0.16em;
  }
  .stage-badge-dot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: #6ee7b7;
    box-shadow: 0 0 10px rgba(110, 231, 183, 0.8);
  }
  .stage-copy { width: 82%; padding: 15px; gap: 5px; justify-content: center; }
    .stage-eyebrow-row, .stage-synopsis { display: none; }
    .stage-copy h1 { font-size: 25px; -webkit-line-clamp: 2; line-clamp: 2; }
    .stage-actions { margin-top: 2px; }
    .stage-actions button { min-height: 44px; padding: 6px 12px; min-width: 0; }
    .recent-rail { height: 150px; min-height: 150px; }
    .stage-badge { display: none; }
  }
  @media (prefers-reduced-motion: reduce) {
    .feature-stage, .recent-card, .stage-actions button, .thumb img { transition: none; }
  }
</style>
