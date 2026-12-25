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

  const hotQueries: { keyword: string; kind: ContentKind; tag: string }[] = [
    { keyword: "Summer Pockets", kind: "game", tag: "游戏" },
    { keyword: "ATRI", kind: "game", tag: "游戏" },
    { keyword: "进击的巨人", kind: "anime", tag: "番剧" },
    { keyword: "葬送的芙莉莲", kind: "anime", tag: "番剧" },
    { keyword: "鬼灭之刃", kind: "comic", tag: "漫画" },
    { keyword: "三体", kind: "novel", tag: "小说" },
  ];

  const spaces = [
    { view: "anime", kicker: "ANIME", kanji: "映", title: "番剧画报", desc: "6 个活跃内置源 · 直连播放", status: "6 源在线", icon: "film", accent: "#8cb8ff", art: animeArt },
    { view: "comic", kicker: "COMICS", kanji: "読", title: "漫画书架", desc: "MangaDex / 包子 / DM5 / 1kkk", status: "4 源直连", icon: "image", accent: "#ff9eb5", art: comicArt },
    { view: "novel", kicker: "NOVELS", kanji: "文", title: "小说文库", desc: "维基文库 / Gutenberg OPDS", status: "OPDS 就绪", icon: "book", accent: "#f2ca7e", art: novelArt },
    { view: "discovery", kicker: "GAMES", kanji: "遊", title: "游戏探索", desc: "Bangumi / AniList / Steam", status: "多库聚合", icon: "compass", accent: "#7ee3cc", art: gameArt },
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
        <div class="empty-top">
          <span class="empty-mark"><Icon name="search" size={26} stroke={1.4} /></span>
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
          <div class="chip-row" aria-label="热门搜索词">
            <span class="chip-prefix">热门直达</span>
            {#each hotQueries as item (item.keyword)}
              <button class="hot-chip" onclick={() => onquicksearch(item.keyword, item.kind)}>
                <em>{item.tag}</em>
                <span>{item.keyword}</span>
              </button>
            {/each}
          </div>
        {/if}
      </div>

      {#if onnavigate}
        <div class="portal-block">
          <div class="portal-head">
            <span class="block-label">内容展厅</span>
            <small>四个独立世界，一键沉浸进入</small>
          </div>
          <div class="space-grid">
            {#each spaces as space (space.view)}
              <button class="space-card" style={`--space-accent:${space.accent}`} onclick={() => onnavigate(space.view)}>
                <img class="space-art" src={space.art} alt="" aria-hidden="true" />
                <span class="space-scrim" aria-hidden="true"></span>
                <span class="space-kanji" aria-hidden="true">{space.kanji}</span>
                <span class="space-top">
                  <span class="space-icon"><Icon name={space.icon} size={20} /></span>
                  <span class="space-kicker">{space.kicker}</span>
                  <span class="space-live"><i aria-hidden="true"></i>{space.status}</span>
                </span>
                <span class="space-bottom">
                  <span class="space-copy">
                    <strong>{space.title}</strong>
                    <small>{space.desc}</small>
                  </span>
                  <span class="space-go"><Icon name="arrowRight" size={17} /></span>
                </span>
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
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding-bottom: 6px;
  }
  .status, p, small {
    color: rgba(244, 239, 230, 0.58);
    font-size: var(--hh-aux, 14px);
  }
  p { margin: 0; max-height: 80px; overflow: auto; }

  .empty {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 20px 24px;
    box-sizing: border-box;
    border: 1px solid rgba(216, 191, 140, 0.2);
    border-radius: 16px;
    background:
      radial-gradient(circle at 12% 16%, rgba(216, 191, 140, 0.14), transparent 44%),
      rgba(16, 18, 25, 0.86);
    backdrop-filter: blur(18px);
    color: #f4efe6;
  }
  .empty-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 16px;
  }
  .empty.compact-empty {
    margin: auto;
    align-items: center;
    text-align: center;
    max-width: 560px;
  }
  .empty-mark {
    width: 54px;
    height: 54px;
    flex: none;
    display: grid;
    place-items: center;
    border: 1px solid rgba(216, 191, 140, 0.36);
    border-radius: 13px;
    background: rgba(216, 191, 140, 0.12);
    color: #f0dbb0;
  }
  .empty-copy {
    flex: 1;
    min-width: 220px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .empty h2 {
    margin: 0;
    font-family: "Shippori Mincho", "Noto Serif SC", Georgia, serif;
    font-size: clamp(20px, 1.8vw, 26px);
    color: #faf6ee;
  }
  .empty p { max-height: none; font-size: 13px; }
  .search-cta {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 46px;
    padding: 9px 22px;
    border: 1px solid #faf1de;
    border-radius: 10px;
    background: linear-gradient(135deg, #f3e6cb 0%, #d4b57a 100%);
    color: #14110b;
    font: inherit;
    font-weight: 720;
    cursor: pointer;
    box-shadow: 0 8px 24px rgba(216, 191, 140, 0.24);
  }
  .search-cta:hover { background: linear-gradient(135deg, #faf1dd 0%, #e1c58d 100%); }
  .search-cta:focus-visible { outline: 2px solid #e6cfa1; outline-offset: 3px; }

  .chip-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    padding-top: 12px;
    border-top: 1px solid rgba(244, 239, 230, 0.08);
  }
  .chip-prefix {
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.14em;
    color: rgba(216, 191, 140, 0.72);
    margin-right: 4px;
  }
  .hot-chip {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    min-height: 36px;
    padding: 4px 12px;
    border: 1px solid rgba(244, 239, 230, 0.12);
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.04);
    color: #f4efe6;
    font: inherit;
    font-size: 13px;
    cursor: pointer;
    transition: border-color 150ms ease, background 150ms ease;
  }
  .hot-chip em {
    font-style: normal;
    font-size: 10px;
    font-weight: 700;
    padding: 2px 6px;
    border-radius: 999px;
    background: rgba(216, 191, 140, 0.14);
    color: #e6cfa1;
  }
  .hot-chip:hover,
  .hot-chip:focus-visible {
    border-color: #d8bf8c;
    background: rgba(216, 191, 140, 0.14);
  }

  .portal-block {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .portal-head {
    display: flex;
    align-items: baseline;
    gap: 12px;
  }
  .block-label {
    font-size: 13px;
    font-weight: 700;
    letter-spacing: 0.14em;
    color: #e6cfa1;
  }
  .portal-head small { font-size: 12px; color: rgba(244, 239, 230, 0.46); }

  .space-grid {
    flex: 1;
    min-height: 220px;
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 14px;
  }
  .space-card {
    position: relative;
    isolation: isolate;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    min-height: 210px;
    padding: 18px;
    overflow: hidden;
    border: 1px solid rgba(244, 239, 230, 0.12);
    border-radius: 16px;
    background: #101218;
    color: #faf6ee;
    text-align: left;
    font: inherit;
    cursor: pointer;
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.42);
    transition: border-color 180ms ease, transform 200ms cubic-bezier(0.22, 1, 0.36, 1), box-shadow 200ms ease;
  }
  .space-card::before {
    content: "";
    position: absolute;
    left: 0;
    top: 0;
    width: 46%;
    height: 3px;
    background: linear-gradient(90deg, var(--space-accent), transparent);
    z-index: 2;
  }
  .space-art {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0.44;
    transform: scale(1.02);
    transition: transform 360ms ease, opacity 240ms ease;
    z-index: -2;
  }
  .space-scrim {
    position: absolute;
    inset: 0;
    background:
      linear-gradient(180deg, rgba(10, 11, 16, 0.35) 0%, rgba(10, 11, 16, 0.72) 55%, rgba(8, 9, 13, 0.96) 100%),
      radial-gradient(circle at 18% 12%, color-mix(in srgb, var(--space-accent) 26%, transparent), transparent 56%);
    z-index: -1;
  }
  .space-kanji {
    position: absolute;
    right: 10px;
    top: 8px;
    font-family: "Shippori Mincho", "Noto Serif SC", Georgia, serif;
    font-size: clamp(72px, 7vw, 116px);
    line-height: 0.9;
    font-weight: 700;
    color: color-mix(in srgb, var(--space-accent) 16%, transparent);
    pointer-events: none;
    z-index: 0;
  }
  .space-card:hover,
  .space-card:focus-visible {
    border-color: var(--space-accent);
    transform: translateY(-4px);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--space-accent) 30%, transparent), 0 22px 46px rgba(0, 0, 0, 0.6);
  }
  .space-card:hover .space-art,
  .space-card:focus-visible .space-art {
    transform: scale(1.08);
    opacity: 0.62;
  }
  .space-top {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .space-icon {
    width: 38px;
    height: 38px;
    display: grid;
    place-items: center;
    border-radius: 10px;
    border: 1px solid color-mix(in srgb, var(--space-accent) 44%, transparent);
    background: rgba(10, 11, 16, 0.68);
    color: var(--space-accent);
    backdrop-filter: blur(8px);
  }
  .space-kicker {
    font-family: var(--font-mono, monospace);
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.2em;
    color: var(--space-accent);
  }
  .space-live {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 8px;
    border-radius: 999px;
    background: rgba(10, 11, 16, 0.72);
    border: 1px solid color-mix(in srgb, var(--space-accent) 32%, transparent);
    font-size: 10px;
    font-weight: 600;
    color: rgba(244, 239, 230, 0.84);
    backdrop-filter: blur(8px);
  }
  .space-live i {
    width: 5px;
    height: 5px;
    border-radius: 999px;
    background: var(--space-accent);
    box-shadow: 0 0 8px var(--space-accent);
  }
  .space-bottom {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 10px;
  }
  .space-copy {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .space-copy strong {
    font-family: "Shippori Mincho", "Noto Serif SC", Georgia, serif;
    font-size: 20px;
    font-weight: 660;
    color: #faf6ee;
  }
  .space-copy small {
    font-size: 12px;
    color: rgba(244, 239, 230, 0.68);
    line-height: 1.4;
    white-space: normal;
  }
  .space-go {
    width: 32px;
    height: 32px;
    flex: none;
    display: grid;
    place-items: center;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.08);
    color: var(--space-accent);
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
    background: rgba(18, 20, 27, 0.9);
    color: #f4efe6;
    cursor: pointer;
    font: inherit;
  }
  .result:hover { background: #1d2028; border-color: rgba(216, 191, 140, 0.42); }
  .result:focus-visible { outline: 2px solid #e6cfa1; outline-offset: 2px; }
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

  @media (max-width: 1020px) {
    .space-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
    .space-card { min-height: 140px; }
  }
  @media (max-width: 720px) {
    .empty { padding: 14px 16px; }
    .space-grid { grid-template-columns: 1fr; }
    .space-card { min-height: 110px; }
  }
  @media (max-height: 550px) {
    .empty { padding: 12px 14px; gap: 8px; }
    .chip-row { display: none; }
    .space-card { min-height: 112px; padding: 12px; }
    .space-kanji { font-size: 56px; }
  }
</style>
