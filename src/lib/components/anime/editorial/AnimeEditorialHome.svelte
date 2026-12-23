<script lang="ts">
  import type { AnimeHistory, BangumiSubject, BangumiCalendarDay } from "../../../stores/anime.svelte";

  interface Props {
    history?: readonly AnimeHistory[];
    seasonal?: readonly BangumiSubject[];
    trending?: readonly BangumiSubject[];
    topRated?: readonly BangumiSubject[];
    seasonalLoading?: boolean;
    trendingLoading?: boolean;
    topRatedLoading?: boolean;
    seasonalMore?: boolean;
    trendingMore?: boolean;
    topRatedMore?: boolean;
    getImage: (url: string) => string;
    onOpenSubject: (subject: BangumiSubject, trigger: HTMLElement) => void;
    onResumeHistory: (item: AnimeHistory, trigger: HTMLElement) => void;
    onMoreSeasonal?: () => void | Promise<void>;
    onMoreTrending?: () => void | Promise<void>;
    onMoreTopRated?: () => void | Promise<void>;
    /** Bangumi 放送表（7 天）；主页只展示「今日」条目 */
    schedule?: readonly BangumiCalendarDay[];
    scheduleLoading?: boolean;
    onOpenScheduleSubject?: (subject: BangumiSubject, trigger: HTMLElement) => void;
    onOpenCalendarTab?: () => void;
  }

  let {
    history = [],
    seasonal = [],
    trending = [],
    topRated = [],
    seasonalLoading = false,
    trendingLoading = false,
    topRatedLoading = false,
    seasonalMore = false,
    trendingMore = false,
    topRatedMore = false,
    getImage,
    onOpenSubject,
    onResumeHistory,
    onMoreSeasonal,
    onMoreTrending,
    onMoreTopRated,
    schedule,
    scheduleLoading = false,
    onOpenScheduleSubject,
    onOpenCalendarTab,
  }: Props = $props();

  const continueItem = $derived(history[0] ?? null);
  const leadSubject = $derived(seasonal[0] ?? trending[0] ?? topRated[0] ?? null);
  const leadTitle = $derived(continueItem?.name || leadSubject?.name_cn || leadSubject?.name || "本季节目档案");
  const leadImage = $derived.by(() => {
    const source = continueItem?.image || leadSubject?.image || "";
    return source ? (getImage(source) || source) : "";
  });
  const leadMeta = $derived(continueItem
    ? `${continueItem.ruleName} / ${continueItem.lastEpisodeName || `第 ${continueItem.lastEpisode + 1} 集`}`
    : leadSubject
      ? [leadSubject.air_date, leadSubject.eps_count > 0 ? `${leadSubject.eps_count} 话` : "", leadSubject.rating > 0 ? `评分 ${leadSubject.rating.toFixed(1)}` : ""].filter(Boolean).join(" / ")
      : "等待节目数据");
  const leadDescription = $derived(leadSubject?.summary || "从最近观看位置继续，或进入节目档案选择剧集与播放来源。");
  const indexItems = $derived((trending.length ? trending : seasonal).slice(0, 12));
  const mosaicItems = $derived([...seasonal.slice(1, 5), ...topRated.slice(0, 4)].slice(0, 8));

  function openLead(event: MouseEvent) {
    const trigger = event.currentTarget as HTMLElement;
    if (continueItem) onResumeHistory(continueItem, trigger);
    else if (leadSubject) onOpenSubject(leadSubject, trigger);
  }

  function imageOf(subject: BangumiSubject): string {
    return subject.image ? getImage(subject.image) : "";
  }

  // 「今日放送」：按本地日期取出今日条目，放送表未就绪时返回空数组
  const todayWeekday = $derived(new Date().getDay() || 7);
  const todayItems = $derived((schedule ?? []).find((day) => day.weekday === todayWeekday)?.items ?? []);
</script>

<div class="editorial-home" data-testid="anime-editorial-home">
  <section class="editorial-lead" aria-labelledby="editorial-lead-title">
    <div class="lead-media" data-has-image={Boolean(leadImage)}>
      {#if leadImage}
        <img src={leadImage} alt="" loading="eager" decoding="async" />
      {:else}
        <div class="media-fallback" aria-hidden="true"></div>
      {/if}
    </div>
    <div class="lead-copy">
      <p class="lead-kicker">{continueItem ? "继续观看" : "本季精选"}</p>
      <h1 id="editorial-lead-title">{leadTitle}</h1>
      <p class="lead-meta">{leadMeta}</p>
      <p class="lead-description">{leadDescription}</p>
      <div class="lead-actions">
        <button class="lead-action" type="button" onclick={openLead} disabled={!continueItem && !leadSubject}>
          <span>{continueItem ? "继续观看" : "查看节目"}</span>
        </button>
        {#if history.length > 0}
          <span class="lead-count">观看记录 {history.length} 部</span>
        {/if}
      </div>
    </div>
  </section>

  {#if scheduleLoading || todayItems.length > 0}
    <section class="editorial-today" aria-labelledby="editorial-today-title">
      <header class="section-heading">
        <h2 id="editorial-today-title">今日放送</h2>
        {#if onOpenCalendarTab}
          <button class="more-link" type="button" onclick={() => onOpenCalendarTab?.()}>查看完整时间表</button>
        {/if}
      </header>
      {#if todayItems.length}
        <div class="today-grid">
          {#each todayItems.slice(0, 12) as subject (subject.id)}
            <button class="today-card" type="button" onclick={(event) => onOpenScheduleSubject?.(subject, event.currentTarget)}>
              <span class="today-art">
                {#if imageOf(subject)}<img src={imageOf(subject)} alt="" loading="lazy" decoding="async" />{:else}<span class="today-art-empty">暂无封面</span>{/if}
              </span>
              <span class="today-name"><strong>{subject.name_cn || subject.name}</strong><small>{subject.eps_count > 0 ? subject.eps_count + " 话" : "连载"}{subject.rating > 0 ? " · " + subject.rating.toFixed(1) : ""}</small></span>
            </button>
          {/each}
        </div>
      {:else}
        <div class="editorial-empty" role="status">正在加载今日放送…</div>
      {/if}
    </section>
  {/if}

  <section class="editorial-index" aria-labelledby="editorial-index-title">
    <header class="section-heading">
      <h2 id="editorial-index-title">热度节目</h2>
      <p>按标题、放送日期、评分与话数快速浏览。</p>
    </header>
    {#if indexItems.length}
      <div class="index-table">
        {#each indexItems as subject, index (subject.id)}
          <button type="button" onclick={(event) => onOpenSubject(subject, event.currentTarget)}>
            <span class="index-no">{index + 1}</span>
            <span class="index-title"><strong>{subject.name_cn || subject.name}</strong>{#if subject.name_cn && subject.name !== subject.name_cn}<small>{subject.name}</small>{/if}</span>
            <span class="index-air">{subject.air_date || "日期待定"}</span>
            <span class="index-eps">{subject.eps_count > 0 ? `${subject.eps_count} 话` : "连载"}</span>
            <span class="index-score">{subject.rating > 0 ? subject.rating.toFixed(1) : "—"}</span>
          </button>
        {/each}
      </div>
    {:else}
      <div class="editorial-empty" role="status">{trendingLoading ? "正在加载节目…" : "暂无热度节目数据"}</div>
    {/if}
    {#if trendingMore && onMoreTrending}
      <button class="more-action" type="button" disabled={trendingLoading} onclick={() => void onMoreTrending?.()}>{trendingLoading ? "加载中…" : "展开更多"}</button>
    {/if}
  </section>

  <section class="editorial-mosaic" aria-labelledby="editorial-mosaic-title">
    <header class="section-heading">
      <h2 id="editorial-mosaic-title">本季画报</h2>
      <div class="mosaic-actions">
        {#if seasonalMore && onMoreSeasonal}<button class="more-link" type="button" disabled={seasonalLoading} onclick={() => void onMoreSeasonal?.()}>更多本季</button>{/if}
        {#if topRatedMore && onMoreTopRated}<button class="more-link" type="button" disabled={topRatedLoading} onclick={() => void onMoreTopRated?.()}>更多高分</button>{/if}
      </div>
    </header>
    {#if mosaicItems.length}
      <div class="mosaic-grid">
        {#each mosaicItems as subject (subject.id)}
          <button class="mosaic-item" type="button" onclick={(event) => onOpenSubject(subject, event.currentTarget)}>
            <span class="mosaic-art">
              {#if imageOf(subject)}<img src={imageOf(subject)} alt="" loading="lazy" decoding="async" />{:else}<span class="mosaic-fallback">暂无封面</span>{/if}
            </span>
            <span class="mosaic-caption"><strong>{subject.name_cn || subject.name}</strong><small>{subject.air_date || "—"}{subject.rating > 0 ? ` · ${subject.rating.toFixed(1)}` : ""}</small></span>
          </button>
        {/each}
      </div>
    {:else}
      <div class="editorial-empty" role="status">{seasonalLoading || topRatedLoading ? "正在加载节目画报…" : "暂无可用节目媒体"}</div>
    {/if}
  </section>
</div>

<style>
  .editorial-home{
    --ed-serif:var(--v2-font-heading,"Shippori Mincho","Noto Serif SC","Songti SC",Georgia,serif);
    display:grid;
    background:var(--bg-deep,#0b0b0c);
    color:var(--text-primary,#f0ede6);
    font-family:var(--font-ui,"Noto Sans SC",system-ui,sans-serif);
  }
  .editorial-lead{
    position:relative;
    display:grid;
    align-items:end;
    min-height:clamp(24rem,56vh,36rem);
    overflow:hidden;
    border-bottom:1px solid var(--border,rgba(240,237,230,.12));
  }
  .lead-media{position:absolute;inset:0;background:var(--bg-surface,#101012);overflow:hidden}
  .lead-media img{width:100%;height:100%;display:block;object-fit:cover;object-position:center 28%;filter:saturate(.9) contrast(1.03)}
  .lead-media::after{
    content:"";position:absolute;inset:0;
    background:
      linear-gradient(90deg,color-mix(in srgb,var(--bg-deep,#0b0b0c) 88%,transparent) 0%,color-mix(in srgb,var(--bg-deep,#0b0b0c) 45%,transparent) 48%,transparent 100%),
      linear-gradient(0deg,var(--bg-deep,#0b0b0c) 0%,color-mix(in srgb,var(--bg-deep,#0b0b0c) 24%,transparent) 55%,transparent 100%);
  }
  .media-fallback{height:100%;background:var(--bg-elev,#161619)}
  .lead-copy{position:relative;z-index:2;max-width:36rem;padding:clamp(2rem,5vw,4rem) clamp(1.5rem,4vw,3.5rem)}
  .lead-kicker{margin:0 0 10px;color:var(--text-muted,#78736a);font-size:12px;letter-spacing:.04em}
  .lead-copy h1{margin:0;color:var(--text-primary,#f0ede6);font:500 clamp(2.2rem,4.4vw,3.6rem)/1.08 var(--ed-serif);letter-spacing:-.02em;text-wrap:balance}
  .lead-meta{margin:12px 0 0;color:var(--text-secondary,#aba59b);font-size:13px;font-variant-numeric:tabular-nums}
  .lead-description{max-width:44ch;margin:14px 0 24px;color:var(--text-secondary,#aba59b);font-size:14px;line-height:1.75;display:-webkit-box;overflow:hidden;line-clamp:2;-webkit-line-clamp:2;-webkit-box-orient:vertical}
  .lead-actions{display:flex;align-items:center;gap:20px;flex-wrap:wrap}
  .lead-action{
    display:inline-flex;align-items:center;justify-content:center;
    min-height:40px;padding:0 22px;border:0;border-radius:2px;
    background:var(--text-primary,#f0ede6);color:var(--bg-deep,#0b0b0c);
    font:500 13.5px/1 var(--font-ui,sans-serif);letter-spacing:.02em;cursor:pointer;
    transition:opacity 160ms ease;
  }
  .lead-action:hover:not(:disabled){opacity:.88}
  .lead-action:disabled{opacity:.38;cursor:not-allowed}
  .lead-count{color:var(--text-muted,#78736a);font-size:12.5px;font-variant-numeric:tabular-nums}

  .editorial-today,.editorial-index,.editorial-mosaic{
    padding:clamp(2rem,4vw,3.25rem) clamp(1.5rem,4vw,3.5rem);
    background:var(--bg-deep,#0b0b0c);
    color:var(--text-primary,#f0ede6);
    border-bottom:1px solid var(--border,rgba(240,237,230,.12));
  }
  .section-heading{display:flex;align-items:baseline;justify-content:space-between;gap:1.5rem;margin-bottom:1.5rem;padding-bottom:.85rem;border-bottom:1px solid var(--border,rgba(240,237,230,.12))}
  .section-heading h2{margin:0;font:500 clamp(1.3rem,2vw,1.65rem)/1.2 var(--ed-serif);letter-spacing:-.015em}
  .section-heading p{margin:0;color:var(--text-muted,#78736a);font-size:12.5px}
  .more-link{padding:0;border:0;background:transparent;color:var(--text-secondary,#aba59b);font-size:12.5px;cursor:pointer;text-underline-offset:4px}
  .more-link:hover,.more-link:focus-visible{color:var(--text-primary,#f0ede6);text-decoration:underline;outline:none}

  .today-grid,.mosaic-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(9.5rem,1fr));gap:1.6rem 1.25rem}
  .today-card,.mosaic-item{display:grid;gap:.65rem;min-width:0;padding:0;border:0;background:transparent;color:inherit;text-align:left;cursor:pointer}
  .today-art,.mosaic-art{display:block;aspect-ratio:2/3;overflow:hidden;border-radius:2px;background:var(--bg-elev,#161619)}
  .today-art img,.mosaic-art img{width:100%;height:100%;display:block;object-fit:cover;transition:transform 260ms ease}
  .today-card:hover .today-art img,.mosaic-item:hover .mosaic-art img{transform:scale(1.03)}
  .today-art-empty,.mosaic-fallback{height:100%;display:grid;place-items:center;color:var(--text-muted,#78736a);font-size:12px}
  .today-name,.mosaic-caption{display:grid;gap:.2rem;min-width:0}
  .today-name strong,.mosaic-caption strong{overflow:hidden;font-size:13px;font-weight:500;color:var(--text-primary,#f0ede6);text-overflow:ellipsis;white-space:nowrap}
  .today-name small,.mosaic-caption small{overflow:hidden;color:var(--text-muted,#78736a);font-size:11.5px;font-variant-numeric:tabular-nums;text-overflow:ellipsis;white-space:nowrap}

  .index-table{display:grid}
  .index-table button{
    width:100%;display:grid;grid-template-columns:2.2rem minmax(10rem,1fr) 7.5rem 4.5rem 3rem;
    align-items:center;gap:1rem;min-height:3.6rem;padding:.55rem .25rem;
    border:0;border-bottom:1px solid var(--border,rgba(240,237,230,.12));
    background:transparent;color:inherit;text-align:left;cursor:pointer;
    transition:background 160ms ease;
  }
  .index-table button:hover,.index-table button:focus-visible{background:color-mix(in srgb,var(--text-primary,#f0ede6) 5%,transparent);outline:none}
  .index-no,.index-air,.index-eps,.index-score{font-size:12.5px;color:var(--text-muted,#78736a);font-variant-numeric:tabular-nums}
  .index-title{display:grid;gap:.15rem;min-width:0}
  .index-title strong{overflow:hidden;font-size:14px;font-weight:500;text-overflow:ellipsis;white-space:nowrap}
  .index-title small{overflow:hidden;color:var(--text-muted,#78736a);font-size:11.5px;text-overflow:ellipsis;white-space:nowrap}
  .index-score{color:var(--text-primary,#f0ede6);text-align:right}
  .more-action{margin-top:1.25rem;min-height:34px;padding:0 16px;border:1px solid var(--border,rgba(240,237,230,.16));border-radius:2px;background:transparent;color:var(--text-secondary,#aba59b);font-size:12.5px;cursor:pointer}
  .more-action:hover{border-color:var(--text-primary,#f0ede6);color:var(--text-primary,#f0ede6)}
  .mosaic-actions{display:flex;gap:1.2rem}
  .editorial-empty{padding:3rem 0;border-bottom:1px solid var(--border,rgba(240,237,230,.12));color:var(--text-muted,#78736a);font-size:13px;text-align:center}

  @media(max-width:760px){
    .section-heading{flex-direction:column;align-items:flex-start;gap:.4rem}
    .index-table button{grid-template-columns:1.8rem minmax(0,1fr) 3rem}
    .index-air,.index-eps{display:none}
    .today-grid,.mosaic-grid{grid-template-columns:repeat(2,minmax(0,1fr));gap:1.2rem .9rem}
  }
  @media(prefers-reduced-motion:reduce){.today-art img,.mosaic-art img,.lead-action,.index-table button{transition:none}}
  :global([data-motion="reduce"]) .today-art img,:global([data-motion="reduce"]) .mosaic-art img,:global([data-motion="reduce"]) .lead-action,:global([data-motion="reduce"]) .index-table button{transition:none}
</style>
