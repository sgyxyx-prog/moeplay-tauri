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

  type HeroSlide = {
    id: string;
    kicker: string;
    title: string;
    image: string;
    description: string;
    metaPills: string[];
    actionLabel: string;
    historyItem?: AnimeHistory;
    subject?: BangumiSubject;
  };

  let activeSlideIdx = $state(0);

  function imageOf(subject: BangumiSubject): string {
    return subject.image ? getImage(subject.image) : "";
  }

  const heroSlides = $derived.by<HeroSlide[]>(() => {
    const slides: HeroSlide[] = [];
    const seen = new Set<string>();
    const addTitle = (t: string) => {
      const k = t.trim().toLowerCase();
      if (!k || seen.has(k)) return false;
      seen.add(k);
      return true;
    };

    const leadHistory = history[0];
    if (leadHistory && addTitle(leadHistory.name)) {
      slides.push({
        id: `hist-${leadHistory.key}`,
        kicker: "CONTINUE // 01",
        title: leadHistory.name,
        image: leadHistory.image ? (getImage(leadHistory.image) || leadHistory.image) : "",
        description: "从最近观看进度无缝续播，随时切换线路与来源。",
        metaPills: [
          leadHistory.ruleName,
          leadHistory.lastEpisodeName || `第 ${leadHistory.lastEpisode + 1} 集`,
        ].filter(Boolean),
        actionLabel: "继续观看",
        historyItem: leadHistory,
      });
    }

    const pool = [...seasonal, ...trending, ...topRated];
    for (const sub of pool) {
      if (slides.length >= 5) break;
      const title = sub.name_cn || sub.name;
      if (!addTitle(title)) continue;
      const slot = String(slides.length + 1).padStart(2, "0");
      slides.push({
        id: `sub-${sub.id}`,
        kicker: `SEASONAL FEATURE // ${slot}`,
        title,
        image: sub.image ? (getImage(sub.image) || sub.image) : "",
        description: sub.summary || "从封面、放送资料、评分与剧集线路进入这部作品。",
        metaPills: [
          sub.rating > 0 ? `★ ${sub.rating.toFixed(1)}` : "",
          sub.eps_count > 0 ? `${sub.eps_count} 话` : "",
          sub.air_date || "",
        ].filter(Boolean),
        actionLabel: "查看节目",
        subject: sub,
      });
    }
    return slides;
  });

  const currentSlide = $derived(
    heroSlides[Math.min(activeSlideIdx, Math.max(0, heroSlides.length - 1))] ?? null,
  );

  const indexItems = $derived((trending.length ? trending : seasonal).slice(0, 12));
  const mosaicItems = $derived.by(() => {
    const seen = new Set<number>();
    const out: BangumiSubject[] = [];
    for (const item of [...seasonal.slice(1, 5), ...topRated.slice(0, 4)]) {
      if (seen.has(item.id)) continue;
      seen.add(item.id);
      out.push(item);
      if (out.length >= 8) break;
    }
    return out;
  });
  const maxIndexScore = $derived(
    Math.max(10, ...indexItems.map((s) => s.rating || 0)),
  );

  const WEEKDAY_CN = ["", "周一", "周二", "周三", "周四", "周五", "周六", "周日"];
  const todayWeekday = $derived(new Date().getDay() || 7);
  const todayItems = $derived((schedule ?? []).find((day) => day.weekday === todayWeekday)?.items ?? []);

  function openLead(event: MouseEvent) {
    if (!currentSlide) return;
    const trigger = event.currentTarget as HTMLElement;
    if (currentSlide.historyItem) onResumeHistory(currentSlide.historyItem, trigger);
    else if (currentSlide.subject) onOpenSubject(currentSlide.subject, trigger);
  }
</script>

<div class="editorial-home" data-testid="anime-editorial-home">
  <section class="editorial-lead" aria-labelledby="editorial-lead-title">
    <div class="lead-media" data-has-image={Boolean(currentSlide?.image)}>
      {#if currentSlide?.image}
        <img src={currentSlide.image} alt="" loading="eager" decoding="async" />
      {:else}
        <div class="media-fallback" aria-hidden="true"></div>
      {/if}
    </div>
    <i class="hero-corner tl" aria-hidden="true"></i>
    <i class="hero-corner tr" aria-hidden="true"></i>
    <i class="hero-corner bl" aria-hidden="true"></i>
    <i class="hero-corner br" aria-hidden="true"></i>

    <div class="lead-copy">
      <p class="lead-kicker">{currentSlide?.kicker ?? "SEASONAL // 01"}</p>
      <h1 id="editorial-lead-title">{currentSlide?.title ?? "本季节目档案"}</h1>
      {#if currentSlide?.metaPills.length}
        <div class="lead-pills">
          {#each currentSlide.metaPills as pill, i (pill + i)}
            <span class="lead-pill" class:is-accent={pill.startsWith("★")}>{pill}</span>
          {/each}
        </div>
      {:else}
        <div class="lead-pills">
          <span class="lead-pill is-accent">6 个内置实测番剧源就绪</span>
          <span class="lead-pill">cyfz / lzizy / moonci / MXdm / 7sefun / mifun</span>
        </div>
      {/if}
      <p class="lead-description">{currentSlide?.description ?? "可直接通过顶部搜索栏聚合检索内置番剧源，或等待 Bangumi 推荐榜单加载完成后浏览本季新番。"}</p>
      <div class="lead-actions">
        <button class="lead-action" type="button" onclick={openLead} disabled={!currentSlide}>
          <span>{currentSlide?.actionLabel ?? "查看节目"}</span>
        </button>
        {#if history.length > 0}
          <span class="lead-count">观看记录 {history.length} 部</span>
        {/if}
      </div>
    </div>

    {#if heroSlides.length > 1}
      <nav class="lead-slides" aria-label="精选焦点切换">
        {#each heroSlides as slide, idx (slide.id)}
          <button
            type="button"
            class="slide-dot"
            class:is-active={idx === Math.min(activeSlideIdx, heroSlides.length - 1)}
            aria-label={`切换到第 ${idx + 1} 张精选：${slide.title}`}
            aria-current={idx === Math.min(activeSlideIdx, heroSlides.length - 1) ? "true" : undefined}
            onclick={() => (activeSlideIdx = idx)}
          >
            <span class="slide-num">{String(idx + 1).padStart(2, "0")}</span>
            <span class="slide-bar"></span>
          </button>
        {/each}
      </nav>
    {/if}
  </section>

  {#if history.length > 0}
    <section class="editorial-continue" aria-labelledby="editorial-continue-title">
      <header class="section-heading">
        <div>
          <span class="section-kicker">RESUME</span>
          <h2 id="editorial-continue-title">继续观看</h2>
        </div>
        <p>{history.length} 部最近进度</p>
      </header>
      <div class="continue-rail">
        {#each history.slice(0, 8) as item (item.key)}
          <button
            type="button"
            class="continue-card"
            onclick={(event) => onResumeHistory(item, event.currentTarget)}
          >
            <span class="continue-art">
              {#if item.image}
                <img src={getImage(item.image) || item.image} alt="" loading="lazy" decoding="async" />
              {:else}
                <span class="art-empty">{item.name.slice(0, 1)}</span>
              {/if}
              <span class="continue-ep">{item.lastEpisodeName || `第 ${item.lastEpisode + 1} 集`}</span>
            </span>
            <span class="continue-meta">
              <strong>{item.name}</strong>
              <small>{item.ruleName}</small>
            </span>
          </button>
        {/each}
      </div>
    </section>
  {/if}

  {#if scheduleLoading || todayItems.length > 0}
    <section class="editorial-today" aria-labelledby="editorial-today-title">
      <header class="section-heading">
        <div class="heading-with-pill">
          <h2 id="editorial-today-title">今日放送</h2>
          <span class="heading-pill">{WEEKDAY_CN[todayWeekday] || "今日"} · {todayItems.length} 部</span>
        </div>
        {#if onOpenCalendarTab}
          <button class="more-link" type="button" onclick={() => onOpenCalendarTab?.()}>查看完整时间表 →</button>
        {/if}
      </header>
      {#if todayItems.length}
        <div class="today-grid">
          {#each todayItems.slice(0, 12) as subject (subject.id)}
            <button class="today-card" type="button" onclick={(event) => onOpenScheduleSubject?.(subject, event.currentTarget)}>
              <span class="today-art">
                {#if imageOf(subject)}
                  <img src={imageOf(subject)} alt="" loading="lazy" decoding="async" />
                {:else}
                  <span class="today-art-empty">暂无封面</span>
                {/if}
                <span class="art-scrim" aria-hidden="true"></span>
                {#if subject.rating > 0}<span class="score-pill">★ {subject.rating.toFixed(1)}</span>{/if}
                {#if subject.eps_count > 0}<span class="eps-badge">{subject.eps_count} 话</span>{/if}
              </span>
              <span class="today-name">
                <strong>{subject.name_cn || subject.name}</strong>
                <small>{subject.air_date || "连载中"}</small>
              </span>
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
      <div>
        <span class="section-kicker">RANKING</span>
        <h2 id="editorial-index-title">热度节目</h2>
      </div>
      <p>按标题、放送日期、评分与话数快速浏览。</p>
    </header>
    {#if indexItems.length}
      <div class="index-table">
        {#each indexItems as subject, index (subject.id)}
          {@const scorePct = subject.rating > 0 ? Math.min(100, Math.round((subject.rating / maxIndexScore) * 100)) : 0}
          <button type="button" class="index-row" class:is-top={index < 3} onclick={(event) => onOpenSubject(subject, event.currentTarget)}>
            <span class="index-no">{String(index + 1).padStart(2, "0")}</span>
            <span class="index-thumb">
              {#if imageOf(subject)}<img src={imageOf(subject)} alt="" loading="lazy" decoding="async" />{:else}<span>{(subject.name_cn || subject.name).slice(0, 1)}</span>{/if}
            </span>
            <span class="index-title">
              <strong>{subject.name_cn || subject.name}</strong>
              {#if subject.name_cn && subject.name !== subject.name_cn}<small>{subject.name}</small>{/if}
            </span>
            <span class="index-air">{subject.air_date || "日期待定"}</span>
            <span class="index-eps">{subject.eps_count > 0 ? `${subject.eps_count} 话` : "连载"}</span>
            <span class="index-score-wrap">
              <span class="index-score">{subject.rating > 0 ? subject.rating.toFixed(1) : "—"}</span>
              <span class="index-meter"><i style={`width:${scorePct}%`}></i></span>
            </span>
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
      <div>
        <span class="section-kicker">ARCHIVE</span>
        <h2 id="editorial-mosaic-title">本季画报</h2>
      </div>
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
              <span class="art-scrim" aria-hidden="true"></span>
              {#if subject.rating > 0}<span class="score-pill">★ {subject.rating.toFixed(1)}</span>{/if}
            </span>
            <span class="mosaic-caption">
              <strong>{subject.name_cn || subject.name}</strong>
              <small>{subject.air_date || "—"}{subject.eps_count > 0 ? ` · ${subject.eps_count} 话` : ""}</small>
            </span>
          </button>
        {/each}
      </div>
    {:else}
      <div class="editorial-empty" role="status">{seasonalLoading || topRatedLoading ? "正在加载节目画报…" : "暂无可用节目媒体"}</div>
    {/if}
  </section>
</div>

<style>
  .editorial-home {
    --ed-serif: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    display: grid;
    background: var(--bg-deep, #0b0e14);
    color: var(--text-primary, #f2f4f8);
    font-family: var(--font-ui, "Noto Sans SC", system-ui, sans-serif);
  }
  .editorial-lead {
    position: relative;
    display: grid;
    align-items: end;
    min-height: clamp(26rem, 60vh, 40rem);
    overflow: hidden;
    border-bottom: 1px solid var(--border, rgba(255, 255, 255, 0.1));
  }
  .lead-media { position: absolute; inset: 0; background: var(--bg-surface, #11151f); overflow: hidden; }
  .lead-media img {
    width: 100%; height: 100%; display: block; object-fit: cover; object-position: center 26%;
    filter: saturate(0.95) contrast(1.06); transform: scale(1.02);
    transition: opacity 300ms ease;
  }
  .lead-media::after {
    content: ""; position: absolute; inset: 0;
    background:
      linear-gradient(90deg, color-mix(in srgb, var(--bg-deep, #0b0e14) 92%, transparent) 0%, color-mix(in srgb, var(--bg-deep, #0b0e14) 52%, transparent) 48%, color-mix(in srgb, var(--bg-deep, #0b0e14) 14%, transparent) 100%),
      linear-gradient(0deg, var(--bg-deep, #0b0e14) 0%, color-mix(in srgb, var(--bg-deep, #0b0e14) 30%, transparent) 52%, transparent 100%);
  }
  .media-fallback {
    height: 100%;
    background:
      radial-gradient(ellipse 58% 68% at 74% 34%, color-mix(in srgb, var(--accent, #d15848) 28%, transparent), transparent 62%),
      radial-gradient(circle at 24% 76%, rgba(208, 180, 95, 0.14), transparent 52%),
      linear-gradient(135deg, #171412 0%, #0e0d0c 54%, #141115 100%);
  }

  .hero-corner { position: absolute; z-index: 3; width: 16px; height: 16px; pointer-events: none; }
  .hero-corner.tl { top: 18px; left: 18px; border-top: 1.5px solid var(--accent, #e8557f); border-left: 1.5px solid var(--accent, #e8557f); }
  .hero-corner.tr { top: 18px; right: 18px; border-top: 1.5px solid var(--accent, #e8557f); border-right: 1.5px solid var(--accent, #e8557f); }
  .hero-corner.bl { bottom: 18px; left: 18px; border-bottom: 1.5px solid var(--accent, #e8557f); border-left: 1.5px solid var(--accent, #e8557f); }
  .hero-corner.br { bottom: 18px; right: 18px; border-bottom: 1.5px solid var(--accent, #e8557f); border-right: 1.5px solid var(--accent, #e8557f); }

  .lead-copy {
    position: relative; z-index: 2; max-width: 42rem;
    padding: clamp(2.2rem, 5vw, 4.2rem) clamp(1.5rem, 4.5vw, 3.8rem);
  }
  .lead-kicker {
    margin: 0 0 12px; color: var(--accent, #e8557f);
    font: 700 10.5px/1 var(--font-mono, monospace); letter-spacing: 0.16em;
  }
  .lead-copy h1 {
    margin: 0; color: var(--text-primary, #f2f4f8);
    font: 600 clamp(2.3rem, 4.9vw, 4.2rem)/1.06 var(--ed-serif);
    letter-spacing: -0.025em; text-wrap: balance;
    text-shadow: 0 8px 28px rgba(0, 0, 0, 0.45);
  }
  .lead-pills { display: flex; flex-wrap: wrap; gap: 7px; margin-top: 14px; }
  .lead-pill {
    padding: 4px 10px; border: 1px solid rgba(255, 255, 255, 0.18); border-radius: 999px;
    background: rgba(7, 9, 15, 0.45); backdrop-filter: blur(8px);
    color: var(--text-primary, #f2f4f8); font-size: 12px; font-variant-numeric: tabular-nums;
  }
  .lead-pill.is-accent {
    border-color: color-mix(in srgb, var(--accent, #e8557f) 60%, transparent);
    background: color-mix(in srgb, var(--accent, #e8557f) 20%, transparent);
    color: #fff; font-weight: 600;
  }
  .lead-description {
    max-width: 48ch; margin: 14px 0 24px; color: var(--text-secondary, #aeb6c6);
    font-size: 14px; line-height: 1.75; display: -webkit-box; overflow: hidden;
    line-clamp: 2; -webkit-line-clamp: 2; -webkit-box-orient: vertical;
  }
  .lead-actions { display: flex; align-items: center; gap: 18px; flex-wrap: wrap; }
  .lead-action {
    display: inline-flex; align-items: center; justify-content: center;
    min-height: 42px; padding: 0 26px; border: 0; border-radius: 3px;
    background: var(--accent, #e8557f); color: #fff;
    font: 600 13.5px/1 var(--font-ui, sans-serif); letter-spacing: 0.03em; cursor: pointer;
    box-shadow: 0 10px 26px -10px color-mix(in srgb, var(--accent, #e8557f) 75%, transparent);
    transition: transform 160ms ease, filter 160ms ease;
  }
  .lead-action:hover:not(:disabled) { transform: translateY(-1px); filter: brightness(1.08); }
  .lead-action:disabled { opacity: 0.38; cursor: not-allowed; }
  .lead-count { color: var(--text-muted, #6b7488); font-size: 12.5px; font-variant-numeric: tabular-nums; }

  .lead-slides {
    position: absolute; right: clamp(1.5rem, 4.5vw, 3.8rem); bottom: clamp(1.6rem, 4vw, 3rem);
    z-index: 3; display: flex; align-items: center; gap: 10px;
  }
  .slide-dot {
    display: grid; gap: 4px; padding: 4px 2px; border: 0; background: transparent;
    color: var(--text-muted, #6b7488); cursor: pointer; text-align: left;
  }
  .slide-num { font: 700 10.5px/1 var(--font-mono, monospace); transition: color 160ms ease; }
  .slide-bar { width: 24px; height: 2px; background: rgba(255, 255, 255, 0.22); transition: width 180ms ease, background 180ms ease; }
  .slide-dot.is-active { color: #fff; }
  .slide-dot.is-active .slide-bar { width: 42px; background: var(--accent, #e8557f); }

  .editorial-continue, .editorial-today, .editorial-index, .editorial-mosaic {
    padding: clamp(2rem, 4vw, 3.25rem) clamp(1.5rem, 4vw, 3.5rem);
    background: var(--bg-deep, #0b0e14);
    color: var(--text-primary, #f2f4f8);
    border-bottom: 1px solid var(--border, rgba(255, 255, 255, 0.08));
  }
  .section-heading {
    display: flex; align-items: flex-end; justify-content: space-between; gap: 1.5rem;
    margin-bottom: 1.5rem; padding-bottom: 0.85rem;
    border-bottom: 1px solid var(--border, rgba(255, 255, 255, 0.1));
  }
  .section-kicker {
    display: block; margin-bottom: 4px; color: var(--accent, #e8557f);
    font: 700 9.5px/1 var(--font-mono, monospace); letter-spacing: 0.16em;
  }
  .heading-with-pill { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  .heading-pill {
    padding: 3px 9px; border: 1px solid color-mix(in srgb, var(--accent, #e8557f) 45%, transparent);
    border-radius: 999px; background: color-mix(in srgb, var(--accent, #e8557f) 14%, transparent);
    color: var(--accent, #e8557f); font-size: 11.5px; font-weight: 600;
  }
  .section-heading h2 { margin: 0; font: 600 clamp(1.35rem, 2.2vw, 1.75rem)/1.2 var(--ed-serif); letter-spacing: -0.015em; }
  .section-heading p { margin: 0; color: var(--text-muted, #6b7488); font-size: 12.5px; }
  .more-link {
    padding: 0; border: 0; background: transparent; color: var(--text-secondary, #aeb6c6);
    font-size: 12.5px; cursor: pointer; text-underline-offset: 4px;
  }
  .more-link:hover, .more-link:focus-visible { color: var(--accent, #e8557f); text-decoration: underline; outline: none; }

  .continue-rail { display: grid; grid-template-columns: repeat(auto-fill, minmax(175px, 1fr)); gap: 14px; }
  .continue-card {
    display: grid; gap: 8px; padding: 0; border: 0; background: transparent;
    color: inherit; text-align: left; cursor: pointer;
  }
  .continue-art {
    position: relative; display: block; aspect-ratio: 16 / 10; border-radius: 8px;
    overflow: hidden; background: var(--bg-elev, #161b27);
    border: 1px solid var(--border, rgba(255, 255, 255, 0.08));
    transition: transform 200ms ease, border-color 200ms ease;
  }
  .continue-card:hover .continue-art { transform: translateY(-2px); border-color: var(--accent, #e8557f); }
  .continue-art img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .art-empty { display: grid; place-items: center; height: 100%; color: var(--text-muted, #6b7488); font-size: 24px; font-weight: 700; }
  .continue-ep {
    position: absolute; left: 8px; bottom: 8px; padding: 2px 8px; border-radius: 4px;
    background: var(--accent, #e8557f); color: #fff; font-size: 10.5px; font-weight: 650;
  }
  .continue-meta { display: grid; gap: 2px; min-width: 0; }
  .continue-meta strong { font-size: 13px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .continue-meta small { font-size: 11px; color: var(--text-muted, #6b7488); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

  .today-grid, .mosaic-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(10.5rem, 1fr)); gap: 1.7rem 1.25rem; }
  .today-card, .mosaic-item {
    display: grid; gap: 0.65rem; min-width: 0; padding: 0; border: 0;
    background: transparent; color: inherit; text-align: left; cursor: pointer;
  }
  .today-art, .mosaic-art {
    position: relative; display: block; aspect-ratio: 2 / 3; overflow: hidden; border-radius: 6px;
    background: var(--bg-elev, #161b27); border: 1px solid var(--border, rgba(255, 255, 255, 0.08));
    transition: border-color 200ms ease, box-shadow 200ms ease, transform 200ms ease;
  }
  .today-art img, .mosaic-art img { width: 100%; height: 100%; display: block; object-fit: cover; transition: transform 260ms ease; }
  .art-scrim {
    position: absolute; inset: 0; pointer-events: none;
    background: linear-gradient(180deg, transparent 58%, rgba(7, 9, 15, 0.68) 100%);
  }
  .score-pill {
    position: absolute; top: 8px; right: 8px; padding: 2px 7px; border-radius: 999px;
    background: rgba(7, 9, 15, 0.72); border: 1px solid rgba(255, 255, 255, 0.14);
    backdrop-filter: blur(8px); color: #fbbf24; font: 700 10.5px/1.3 var(--font-mono, monospace);
  }
  .eps-badge {
    position: absolute; bottom: 7px; left: 8px; color: #f2f4f8;
    font-size: 10.5px; font-weight: 600; text-shadow: 0 1px 4px rgba(0, 0, 0, 0.7);
  }
  .today-card:hover .today-art, .mosaic-item:hover .mosaic-art {
    transform: translateY(-3px);
    border-color: color-mix(in srgb, var(--accent, #e8557f) 60%, transparent);
    box-shadow: 0 12px 26px -10px color-mix(in srgb, var(--accent, #e8557f) 38%, transparent);
  }
  .today-card:hover .today-art img, .mosaic-item:hover .mosaic-art img { transform: scale(1.045); }
  .today-art-empty, .mosaic-fallback { height: 100%; display: grid; place-items: center; color: var(--text-muted, #6b7488); font-size: 12px; }
  .today-name, .mosaic-caption { display: grid; gap: 0.2rem; min-width: 0; }
  .today-name strong, .mosaic-caption strong { overflow: hidden; font-size: 13px; font-weight: 550; color: var(--text-primary, #f2f4f8); text-overflow: ellipsis; white-space: nowrap; }
  .today-name small, .mosaic-caption small { overflow: hidden; color: var(--text-muted, #6b7488); font-size: 11.5px; font-variant-numeric: tabular-nums; text-overflow: ellipsis; white-space: nowrap; }

  .index-table { display: grid; }
  .index-row {
    width: 100%;
    display: grid;
    grid-template-columns: 2.8rem 40px minmax(10rem, 1fr) 7.5rem 4.5rem 5.2rem;
    align-items: center; gap: 1rem; min-height: 4.3rem; padding: 0.5rem 0.6rem;
    border: 0; border-bottom: 1px solid var(--border, rgba(255, 255, 255, 0.08));
    background: transparent; color: inherit; text-align: left; cursor: pointer;
    transition: background 160ms ease, padding-left 160ms ease;
  }
  .index-row:hover, .index-row:focus-visible {
    background: color-mix(in srgb, var(--accent, #e8557f) 8%, transparent);
    padding-left: 1rem;
    outline: none;
  }
  .index-no { font: 700 1.25rem/1 var(--ed-serif); color: var(--text-muted, #6b7488); font-variant-numeric: tabular-nums; }
  .index-row.is-top .index-no { color: var(--accent, #e8557f); }
  .index-thumb {
    width: 38px; height: 52px; border-radius: 4px; overflow: hidden;
    background: var(--bg-elev, #161b27); display: grid; place-items: center;
    font-size: 14px; font-weight: 700; color: var(--text-muted, #6b7488);
  }
  .index-thumb img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .index-air, .index-eps { font-size: 12.5px; color: var(--text-muted, #6b7488); font-variant-numeric: tabular-nums; }
  .index-title { display: grid; gap: 0.15rem; min-width: 0; }
  .index-title strong { overflow: hidden; font-size: 14.5px; font-weight: 600; text-overflow: ellipsis; white-space: nowrap; }
  .index-title small { overflow: hidden; color: var(--text-muted, #6b7488); font-size: 11.5px; text-overflow: ellipsis; white-space: nowrap; }
  .index-score-wrap { display: grid; gap: 5px; justify-items: end; }
  .index-score { font: 700 13.5px/1 var(--font-mono, monospace); color: var(--text-primary, #f2f4f8); }
  .index-meter { width: 100%; height: 3px; border-radius: 999px; background: rgba(255, 255, 255, 0.1); overflow: hidden; }
  .index-meter i { display: block; height: 100%; background: var(--accent, #e8557f); }

  .more-action {
    margin-top: 1.25rem; min-height: 36px; padding: 0 18px;
    border: 1px solid var(--border, rgba(255, 255, 255, 0.16)); border-radius: 3px;
    background: transparent; color: var(--text-secondary, #aeb6c6); font-size: 12.5px; cursor: pointer;
  }
  .more-action:hover { border-color: var(--accent, #e8557f); color: var(--text-primary, #f2f4f8); }
  .mosaic-actions { display: flex; gap: 1.2rem; }
  .editorial-empty { padding: 3rem 0; border-bottom: 1px solid var(--border, rgba(255, 255, 255, 0.1)); color: var(--text-muted, #6b7488); font-size: 13px; text-align: center; }

  @media (max-width: 760px) {
    .section-heading { flex-direction: column; align-items: flex-start; gap: 0.4rem; }
    .lead-slides { position: static; padding: 0 1.5rem 1.4rem; }
    .index-row { grid-template-columns: 2.2rem 36px minmax(0, 1fr) 3.4rem; gap: 0.7rem; }
    .index-air, .index-eps { display: none; }
    .today-grid, .mosaic-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 1.2rem 0.9rem; }
  }
  @media (prefers-reduced-motion: reduce) {
    .lead-media img, .lead-action, .slide-num, .slide-bar, .continue-art, .today-art, .today-art img, .mosaic-art, .mosaic-art img, .index-row { transition: none; }
    .today-card:hover .today-art, .mosaic-item:hover .mosaic-art, .continue-card:hover .continue-art { transform: none; }
  }
  :global([data-motion="reduce"]) .lead-media img,
  :global([data-motion="reduce"]) .lead-action,
  :global([data-motion="reduce"]) .slide-num,
  :global([data-motion="reduce"]) .slide-bar,
  :global([data-motion="reduce"]) .continue-art,
  :global([data-motion="reduce"]) .today-art,
  :global([data-motion="reduce"]) .today-art img,
  :global([data-motion="reduce"]) .mosaic-art,
  :global([data-motion="reduce"]) .mosaic-art img,
  :global([data-motion="reduce"]) .index-row { transition: none; }
  :global([data-motion="reduce"]) .today-card:hover .today-art,
  :global([data-motion="reduce"]) .mosaic-item:hover .mosaic-art,
  :global([data-motion="reduce"]) .continue-card:hover .continue-art { transform: none; }
</style>
