<script lang="ts">
  import { untrack } from "svelte";
  import Icon from "../../components/Icon.svelte";
  import VirtualList from "./VirtualList.svelte";
  import { discoverySearch } from "./search.svelte";
  import type { ContentKind } from "./types";
  import animeArt from "../../assets/handheld/anime-ambient.webp";
  import comicArt from "../../assets/handheld/comic-ambient.webp";
  import novelArt from "../../assets/handheld/novel-ambient.webp";
  import gameArt from "../../assets/default-library-backdrop.webp";

  let {
    query,
    kind,
    request,
    onselected,
    onsearch,
    onquicksearch,
    onnavigate,
  }: {
    query: string;
    kind: ContentKind | "all";
    request: number;
    onselected?: (id: string) => void;
    onsearch?: () => void;
    onquicksearch?: (keyword: string, nextKind: ContentKind | "all") => void;
    onnavigate?: (view: string) => void;
  } = $props();

  const results = $derived(discoverySearch.results);
  const labels = { game: "游戏", anime: "番剧", comic: "漫画", novel: "小说" };

  const hotQueries: { keyword: string; kind: ContentKind }[] = [
    { keyword: "Summer Pockets", kind: "game" },
    { keyword: "ATRI", kind: "game" },
    { keyword: "进击的巨人", kind: "anime" },
    { keyword: "葬送的芙莉莲", kind: "anime" },
    { keyword: "鬼灭之刃", kind: "comic" },
    { keyword: "三体", kind: "novel" },
  ];

  const spaces = [
    { view: "anime", index: "01", title: "番剧", desc: "6 个活跃内置源 · 番剧检索与直连播放", art: animeArt },
    { view: "comic", index: "02", title: "漫画", desc: "MangaDex · 包子 · DM5 · 1kkk", art: comicArt },
    { view: "novel", index: "03", title: "小说", desc: "维基文库 · Gutenberg OPDS · 书架续读", art: novelArt },
    { view: "discovery", index: "04", title: "游戏探索", desc: "Bangumi · AniList · Steam 目录", art: gameArt },
  ] as const;

  $effect(() => {
    const next = { query, kind, request };
    untrack(() => {
      void discoverySearch.ensure(next.query, next.kind, next.request);
    });
  });
</script>

<section class="discovery" aria-label="发现搜索结果">
  {#if !query.trim()}
    <div class="hub">
      <!-- Clean Apple TV / PS Store style search prompt strip — zero bubbly SaaS card chrome -->
      <div class="search-bar-strip">
        {#if onsearch}
          <button class="search-trigger" onclick={onsearch}>
            <Icon name="search" size={18} />
            <span class="search-placeholder">搜索游戏、番剧、漫画或小说…</span>
            <span class="search-action">搜索作品</span>
          </button>
        {/if}

        {#if onquicksearch}
          <div class="hot-line" aria-label="热门搜索词">
            <span class="hot-prefix">大家在搜</span>
            {#each hotQueries as item (item.keyword)}
              <button class="hot-link" onclick={() => onquicksearch(item.keyword, item.kind)}>
                {item.keyword}
              </button>
            {/each}
          </div>
        {/if}
      </div>

      {#if onnavigate}
        <div class="space-grid">
          {#each spaces as space (space.view)}
            <button class="space-card" onclick={() => onnavigate(space.view)}>
              <img class="space-art" src={space.art} alt="" aria-hidden="true" />
              <span class="space-scrim" aria-hidden="true"></span>
              <span class="space-index">{space.index}</span>
              <span class="space-bottom">
                <strong>{space.title}</strong>
                <small>{space.desc}</small>
              </span>
            </button>
          {/each}
        </div>
      {/if}
    </div>
  {:else}
    <div class="status" aria-live="polite">
      {discoverySearch.pending.length
        ? `正在查询 ${discoverySearch.pending.map((k) => labels[k]).join("、")}…`
        : `找到 ${results.length} 项`}
    </div>
    {#each discoverySearch.errors as error}
      <p role="status">{labels[error.kind]}{error.source ? ` · ${error.source}` : ""}：{error.message}</p>
    {/each}
    <VirtualList
      items={results}
      itemKey={(item) => item.id}
      estimateSize={76}
      focusId={discoverySearch.focusId}
      initialScrollOffset={discoverySearch.scrollOffset}
      onscroll={(offset) => discoverySearch.scroll(offset)}
      onselect={(item) => {
        discoverySearch.select(item.id);
        onselected?.(item.id);
      }}
    >
      {#snippet children(item)}
        <button
          class="result"
          data-focus-key={item.id}
          onclick={() => {
            discoverySearch.select(item.id);
            onselected?.(item.id);
            void item.open();
          }}
        >
          <span class="type">{labels[item.kind]}</span>
          <span>
            <strong>{item.title}</strong>
            <small>{item.source}</small>
          </span>
          <Icon name="arrowRight" size={16} />
        </button>
      {/snippet}
    </VirtualList>
    {#if results.length === 0 && discoverySearch.pending.length === 0}
      <div class="empty-result">
        <h2>没有找到作品</h2>
        <p>可修改关键词，或在“我的 → 来源”检查可用来源。</p>
      </div>
    {/if}
  {/if}
</section>

<style>
  .discovery {
    min-height: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 14px;
    overflow: auto;
  }
  .hub {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 20px;
    padding-bottom: 6px;
  }
  .status, p, small {
    color: rgba(245, 245, 247, 0.56);
    font-size: 13px;
  }
  p { margin: 0; max-height: 80px; overflow: auto; }

  .search-bar-strip {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .search-trigger {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 14px;
    min-height: 56px;
    padding: 0 8px 0 20px;
    border: 1px solid rgba(255, 255, 255, 0.14);
    border-radius: 8px;
    background: #141417;
    color: #f5f5f7;
    text-align: left;
    font: inherit;
    cursor: pointer;
    transition: border-color 140ms ease, background 140ms ease;
  }
  .search-trigger:hover,
  .search-trigger:focus-visible {
    background: #1a1a1f;
    border-color: #ffffff;
    outline: none;
  }
  .search-placeholder {
    flex: 1;
    font-size: 15px;
    color: rgba(245, 245, 247, 0.48);
  }
  .search-action {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: 40px;
    padding: 0 20px;
    border-radius: 6px;
    background: #ffffff;
    color: #0b0b0d;
    font-size: 13px;
    font-weight: 650;
  }

  .hot-line {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px 16px;
    padding-inline: 2px;
  }
  .hot-prefix {
    font-size: 12px;
    color: rgba(245, 245, 247, 0.4);
    margin-right: 4px;
  }
  .hot-link {
    min-height: 32px;
    padding: 0 2px;
    border: 0;
    background: transparent;
    color: rgba(245, 245, 247, 0.72);
    font: inherit;
    font-size: 13px;
    cursor: pointer;
    border-bottom: 1px solid transparent;
    transition: color 120ms ease, border-color 120ms ease;
  }
  .hot-link:hover,
  .hot-link:focus-visible {
    color: #ffffff;
    border-bottom-color: rgba(255, 255, 255, 0.6);
    outline: none;
  }

  /* 4 clean photographic editorial gallery channels — zero neon bars, zero LED dots */
  .space-grid {
    flex: 1;
    min-height: 260px;
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 16px;
  }
  .space-card {
    position: relative;
    isolation: isolate;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    padding: 20px;
    overflow: hidden;
    border: 0;
    border-radius: 8px;
    background: #141417;
    color: #ffffff;
    text-align: left;
    font: inherit;
    cursor: pointer;
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.09);
    transition: transform 200ms cubic-bezier(0.2, 0.8, 0.2, 1), box-shadow 160ms ease;
  }
  .space-art {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0.62;
    filter: saturate(0.88);
    transition: transform 380ms cubic-bezier(0.2, 0.8, 0.2, 1), opacity 220ms ease, filter 220ms ease;
    z-index: -2;
  }
  .space-scrim {
    position: absolute;
    inset: 0;
    background: linear-gradient(180deg, rgba(11, 11, 13, 0.24) 0%, rgba(11, 11, 13, 0.56) 54%, rgba(11, 11, 13, 0.94) 100%);
    z-index: -1;
  }
  .space-card:hover,
  .space-card:focus-visible {
    transform: translateY(-3px);
    box-shadow: 0 0 0 2px #0b0b0d, 0 0 0 4px #ffffff;
    outline: none;
  }
  .space-card:hover .space-art,
  .space-card:focus-visible .space-art {
    transform: scale(1.04);
    opacity: 0.78;
    filter: saturate(1);
  }
  .space-index {
    font-family: var(--font-mono, monospace);
    font-size: 12px;
    font-weight: 500;
    letter-spacing: 0.08em;
    color: rgba(255, 255, 255, 0.5);
  }
  .space-bottom {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .space-bottom strong {
    font-family: "Shippori Mincho", "Noto Serif SC", Georgia, serif;
    font-size: clamp(22px, 2vw, 28px);
    font-weight: 600;
    color: #ffffff;
    letter-spacing: -0.01em;
  }
  .space-bottom small {
    font-size: 12px;
    color: rgba(245, 245, 247, 0.66);
    line-height: 1.45;
  }

  .result {
    display: flex;
    align-items: center;
    gap: 16px;
    width: 100%;
    min-height: 68px;
    padding: 12px 16px;
    text-align: left;
    border: 0;
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
    border-radius: 0;
    background: transparent;
    color: #f5f5f7;
    cursor: pointer;
    font: inherit;
  }
  .result:hover,
  .result:focus-visible {
    background: rgba(255, 255, 255, 0.07);
    outline: none;
  }
  .result > span:nth-child(2) { flex: 1; min-width: 0; }
  .result strong, .result small { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .type {
    font-size: 12px;
    color: rgba(245, 245, 247, 0.54);
    min-width: 36px;
  }
  .empty-result {
    margin: auto;
    text-align: center;
    padding: 32px;
    color: #f5f5f7;
  }
  .empty-result h2 { margin: 0 0 8px; font-size: 20px; }

  @media (max-width: 1020px) {
    .space-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
    .space-card { min-height: 148px; }
  }
  @media (max-width: 720px) {
    .space-grid { grid-template-columns: 1fr; }
    .space-card { min-height: 112px; }
  }
  @media (max-height: 550px) {
    .hot-line { display: none; }
    .space-card { min-height: 118px; padding: 14px; }
  }
</style>
