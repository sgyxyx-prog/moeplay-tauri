<script lang="ts">
  import { untrack } from "svelte";
  import Icon from "../../components/Icon.svelte";
  import VirtualList from "./VirtualList.svelte";
  import { discoverySearch } from "./search.svelte";
  import type { ContentKind } from "./types";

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

  const hotQueries: { keyword: string; kind: ContentKind; tag: string }[] = [
    { keyword: "Summer Pockets", kind: "game", tag: "游戏" },
    { keyword: "ATRI", kind: "game", tag: "游戏" },
    { keyword: "进击的巨人", kind: "anime", tag: "番剧" },
    { keyword: "葬送的芙莉莲", kind: "anime", tag: "番剧" },
    { keyword: "鬼灭之刃", kind: "comic", tag: "漫画" },
    { keyword: "三体", kind: "novel", tag: "小说" },
  ];

  const spaces = [
    { view: "anime", title: "番剧画报", desc: "6 个活跃内置源 · 直连播放", icon: "film", accent: "#88a2ff" },
    { view: "comic", title: "漫画书架", desc: "MangaDex / 包子 / DM5 / 1kkk", icon: "image", accent: "#e892b5" },
    { view: "novel", title: "小说文库", desc: "维基文库 / Gutenberg OPDS", icon: "book", accent: "#d8bf8c" },
    { view: "discovery", title: "游戏探索", desc: "Bangumi / AniList / Steam", icon: "compass", accent: "#92d4bc" },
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
      <div class="empty">
        <span class="empty-mark"><Icon name="search" size={30} stroke={1.3} /></span>
        <div class="empty-copy">
          <h2>找一部想看的作品</h2>
          <p>跨游戏、番剧、漫画与小说多源聚合搜索，选中即可直接游玩或阅读。</p>
        </div>
        {#if onsearch}
          <button class="search-cta" onclick={onsearch}>
            搜索作品 <Icon name="arrowRight" size={17} />
          </button>
        {/if}
      </div>

      {#if onquicksearch}
        <div class="quick-block">
          <span class="block-label">热门直达</span>
          <div class="chip-row">
            {#each hotQueries as item (item.keyword)}
              <button class="hot-chip" onclick={() => onquicksearch(item.keyword, item.kind)}>
                <em>{item.tag}</em>
                <span>{item.keyword}</span>
              </button>
            {/each}
          </div>
        </div>
      {/if}

      {#if onnavigate}
        <div class="quick-block">
          <span class="block-label">进入内容展厅</span>
          <div class="space-grid">
            {#each spaces as space (space.view)}
              <button class="space-card" style={`--space-accent:${space.accent}`} onclick={() => onnavigate(space.view)}>
                <span class="space-icon"><Icon name={space.icon} size={22} /></span>
                <span class="space-copy">
                  <strong>{space.title}</strong>
                  <small>{space.desc}</small>
                </span>
                <Icon name="arrowRight" size={16} />
              </button>
            {/each}
          </div>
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
      estimateSize={84}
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
          <span aria-hidden="true">→</span>
        </button>
      {/snippet}
    </VirtualList>
    {#if results.length === 0 && discoverySearch.pending.length === 0}
      <div class="empty compact-empty">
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
    gap: 12px;
    overflow: auto;
  }
  .hub {
    display: flex;
    flex-direction: column;
    gap: 18px;
    padding-bottom: 12px;
  }
  .status, p, small {
    color: rgba(244, 239, 230, 0.58);
    font-size: var(--hh-aux, 14px);
  }
  p { margin: 0; max-height: 80px; overflow: auto; }

  .empty {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 18px;
    padding: 24px 28px;
    box-sizing: border-box;
    border: 1px solid rgba(216, 191, 140, 0.18);
    border-radius: 16px;
    background:
      radial-gradient(circle at 12% 18%, rgba(216, 191, 140, 0.12), transparent 46%),
      linear-gradient(135deg, #12141a 0%, #171922 100%);
    color: #f4efe6;
  }
  .empty.compact-empty {
    margin: auto;
    flex-direction: column;
    text-align: center;
    max-width: 560px;
  }
  .empty-mark {
    width: 60px;
    height: 60px;
    flex: none;
    display: grid;
    place-items: center;
    border: 1px solid rgba(216, 191, 140, 0.34);
    border-radius: 14px;
    background: rgba(216, 191, 140, 0.1);
    color: #e6cfa1;
  }
  .empty-copy {
    flex: 1;
    min-width: 220px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .empty h2 {
    margin: 0;
    font-size: clamp(20px, 1.8vw, 28px);
    color: #f7f3eb;
  }
  .empty p { max-height: none; }
  .search-cta {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 48px;
    padding: 10px 22px;
    border: 1px solid #f5ebd5;
    border-radius: 10px;
    background: linear-gradient(135deg, #efe2c6 0%, #d5b880 100%);
    color: #14110b;
    font: inherit;
    font-weight: 700;
    cursor: pointer;
  }
  .search-cta:hover { background: linear-gradient(135deg, #f7edd7 0%, #e0c590 100%); }
  .search-cta:focus-visible { outline: 2px solid #e6cfa1; outline-offset: 3px; }

  .quick-block {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .block-label {
    font-size: 12px;
    font-weight: 700;
    letter-spacing: 0.14em;
    color: rgba(216, 191, 140, 0.78);
  }
  .chip-row {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }
  .hot-chip {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 44px;
    padding: 6px 14px;
    border: 1px solid rgba(244, 239, 230, 0.12);
    border-radius: 999px;
    background: rgba(20, 22, 28, 0.9);
    color: #f4efe6;
    font: inherit;
    font-size: var(--hh-aux, 14px);
    cursor: pointer;
    transition: border-color 150ms ease, background 150ms ease;
  }
  .hot-chip em {
    font-style: normal;
    font-size: 11px;
    font-weight: 700;
    padding: 2px 7px;
    border-radius: 999px;
    background: rgba(216, 191, 140, 0.14);
    color: #e6cfa1;
  }
  .hot-chip:hover,
  .hot-chip:focus-visible {
    border-color: #d8bf8c;
    background: rgba(216, 191, 140, 0.12);
  }

  .space-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }
  .space-card {
    display: flex;
    align-items: center;
    gap: 14px;
    min-height: 82px;
    padding: 14px 18px;
    border: 1px solid rgba(244, 239, 230, 0.1);
    border-radius: 14px;
    background: rgba(18, 20, 26, 0.9);
    color: #f4efe6;
    text-align: left;
    font: inherit;
    cursor: pointer;
    transition: border-color 160ms ease, transform 160ms ease, background 160ms ease;
  }
  .space-card:hover,
  .space-card:focus-visible {
    border-color: var(--space-accent, #d8bf8c);
    background: rgba(26, 28, 36, 0.95);
    transform: translateY(-1px);
  }
  .space-icon {
    width: 44px;
    height: 44px;
    flex: none;
    display: grid;
    place-items: center;
    border-radius: 11px;
    border: 1px solid color-mix(in srgb, var(--space-accent, #d8bf8c) 38%, transparent);
    background: color-mix(in srgb, var(--space-accent, #d8bf8c) 12%, transparent);
    color: var(--space-accent, #d8bf8c);
  }
  .space-copy {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .space-copy strong {
    font-size: 16px;
    color: #f7f3eb;
  }
  .space-copy small {
    font-size: 12px;
    color: rgba(244, 239, 230, 0.56);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .result {
    display: flex;
    align-items: center;
    gap: 16px;
    width: 100%;
    min-height: 76px;
    padding: 12px 16px;
    text-align: left;
    border: 1px solid rgba(244, 239, 230, 0.11);
    border-radius: 12px;
    background: #14161c;
    color: #f4efe6;
    cursor: pointer;
    font: inherit;
  }
  .result:hover {
    background: #1d2028;
    border-color: rgba(216, 191, 140, 0.42);
  }
  .result:focus-visible {
    outline: 2px solid #e6cfa1;
    outline-offset: 2px;
  }
  .result > span:nth-child(2) { flex: 1; min-width: 0; }
  strong, small { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .type {
    font-size: 12px;
    font-weight: 700;
    padding: 4px 10px;
    border-radius: 999px;
    background: rgba(216, 191, 140, 0.12);
    color: #e6cfa1;
  }

  @media (max-width: 720px) {
    .space-grid { grid-template-columns: 1fr; }
    .empty { padding: 16px; }
  }
  @media (max-height: 550px) {
    .empty { padding: 14px 16px; gap: 10px; }
    .empty-mark { width: 44px; height: 44px; border-radius: 10px; }
    .empty h2 { font-size: 19px; }
  }
</style>
