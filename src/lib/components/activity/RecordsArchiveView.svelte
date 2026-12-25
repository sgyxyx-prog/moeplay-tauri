<script lang="ts">
  import type { DashboardChartPoint, DashboardMediaActivity, DashboardStat } from "./dashboard-model";

  let {
    items = [],
    stats = [],
    dailyPoints = [],
    monthlyPoints = [],
    warning = null,
    loading = false,
    onOpen,
    onImport,
  }: {
    items?: DashboardMediaActivity[];
    stats?: DashboardStat[];
    dailyPoints?: DashboardChartPoint[];
    monthlyPoints?: DashboardChartPoint[];
    warning?: string | null;
    loading?: boolean;
    onOpen: (item: DashboardMediaActivity) => void;
    onImport: () => void;
  } = $props();

  let activeId = $state<string | null>(null);
  const active = $derived(items.find((item) => item.id === activeId) ?? items[0] ?? null);
  const year = new Date().getFullYear();
  const maxDaily = $derived(Math.max(1, ...dailyPoints.map((item) => item.value)));
  const maxMonthly = $derived(Math.max(1, ...monthlyPoints.map((item) => item.value)));

  function kindCn(kind: DashboardMediaActivity["kind"]) {
    return kind === "game" ? "游戏" : kind === "anime" ? "番剧" : kind === "novel" ? "小说" : "漫画";
  }

  function setActive(item: DashboardMediaActivity) {
    activeId = item.id;
  }
</script>

<section class="archive" aria-labelledby="archive-title" data-testid="records-archive">
  <header class="archive-cover">
    <div class="cover-register">
      <span>个人媒体档案</span>
      <span>{year} 年鉴</span>
    </div>
    <div class="cover-title">
      <p>游戏、番剧、漫画与小说构成的私人媒体年鉴</p>
      <h1 id="archive-title"><span>ACTIVITY</span><span>ARCHIVE</span></h1>
    </div>
    <div class="cover-stats" aria-label="记录统计">
      {#each stats as stat (stat.id)}
        <article>
          <span>{stat.label}</span>
          <strong>{stat.value}</strong>
          {#if stat.detail}<p>{stat.detail}</p>{/if}
        </article>
      {/each}
    </div>
  </header>

  {#if warning}<p class="archive-warning" role="status">{warning}</p>{/if}

  {#if loading}
    <div class="archive-state" role="status">正在整理个人媒体档案…</div>
  {:else if items.length === 0}
    <div class="archive-state empty">
      <h2>档案还没有内容</h2>
      <p>开始游玩、观看或阅读后，活动会出现在这里。</p>
      <button type="button" onclick={onImport}>导入游戏</button>
    </div>
  {:else}
    <div class="archive-body">
      <div class="archive-index" role="list" aria-label="个人媒体活动档案">
        {#each items.slice(0, 30) as item (item.id)}
          <div role="listitem">
          <button
            type="button"
            class:active={active?.id === item.id}
            onmouseenter={() => setActive(item)}
            onfocus={() => setActive(item)}
            onclick={() => onOpen(item)}
          >
            <span class="entry-kind">{kindCn(item.kind)}</span>
            <span class="entry-title">{item.title}</span>
            <span class="entry-meta">{item.subtitle}</span>
            <time datetime={new Date(item.timestamp).toISOString()}>{item.timeLabel}</time>
            <span class="entry-arrow" aria-hidden="true">↗</span>
          </button>
          </div>
        {/each}
      </div>

      <aside class="media-stage" aria-live="polite">
        {#if active}
          <div class="stage-register"><span>{kindCn(active.kind)}</span><span>{active.timeLabel}</span></div>
          <div class="stage-image" class:no-image={!active.imageSrc}>
            {#if active.imageSrc}<img src={active.imageSrc} alt={`${active.title} 媒体封面`} />{:else}<span>{active.title.slice(0, 1)}</span>{/if}
          </div>
          <div class="stage-copy">
            <span>{kindCn(active.kind)}</span>
            <h2>{active.title}</h2>
            <p>{active.subtitle}</p>
            <button type="button" onclick={() => onOpen(active)}>打开记录</button>
          </div>
        {/if}
      </aside>
    </div>

    <section class="data-interlude" aria-labelledby="frequency-title">
      <header><h2 id="frequency-title">最近 14 天活动频率</h2></header>
      <div class="frequency-list">
        {#each dailyPoints as point}
          <div><span>{point.label}</span><i style={`--bar:${Math.max(2, point.value / maxDaily * 100)}%`}></i><strong>{point.valueLabel}</strong></div>
        {/each}
      </div>
    </section>

    <section class="month-interlude" aria-labelledby="month-title">
      <header><h2 id="month-title">月度媒体档案</h2></header>
      <div class="month-list">
        {#each monthlyPoints as point}
          <article style={`--weight:${Math.max(.12, point.value / maxMonthly)}`}>
            <h3>{point.label}</h3><strong>{point.valueLabel}</strong>
          </article>
        {/each}
      </div>
    </section>
  {/if}
</section>

<style>
  .archive { --archive-paper:var(--text-primary); --archive-muted:var(--text-muted); --archive-line:var(--border); --archive-accent:var(--accent); color:var(--archive-paper); background:var(--bg-deep); font-family:var(--v2-font-body,var(--font-ui)); }
  .archive-cover {
    position:relative;
    min-height:min(540px,calc(100dvh - 120px));
    display:grid;
    grid-template-columns:minmax(0,1.15fr) minmax(18rem,.85fr);
    grid-template-rows:auto 1fr;
    gap:clamp(2rem,4vw,4.5rem);
    padding:clamp(28px,4vw,56px);
    border-bottom:1px solid var(--archive-line);
    background:
      radial-gradient(ellipse 56% 64% at 18% 82%, color-mix(in srgb, var(--archive-accent) 12%, transparent), transparent 68%),
      radial-gradient(circle at 84% 20%, rgba(125, 154, 145, 0.09), transparent 52%),
      var(--bg-deep);
  }
  .cover-register { grid-column:1/-1; display:flex; justify-content:space-between; color:var(--archive-muted); font:500 11.5px/1.2 var(--font-mono, var(--v2-font-body,var(--font-ui))); letter-spacing:.12em; text-transform:uppercase; }
  .cover-title { align-self:end; }
  .cover-title p { max-width:28rem; margin:0 0 1.25rem; color:var(--text-secondary); font-size:13.5px; line-height:1.6; letter-spacing:.02em; }
  .cover-title h1 { margin:0; display:grid; gap:.04em; font-family:var(--v2-font-heading,"Shippori Mincho","Noto Serif SC","Songti SC",Georgia,serif); font-size:clamp(3.2rem,7.2vw,6.8rem); line-height:.92; letter-spacing:-.025em; font-weight:500; color:var(--archive-paper); }
  .cover-title h1 span:last-child { color:color-mix(in srgb, var(--archive-accent) 78%, var(--text-secondary)); }
  .cover-stats { align-self:end; display:grid; grid-template-columns:repeat(2,minmax(0,1fr)); gap:12px; border-top:0; }
  .cover-stats article {
    position:relative;
    min-height:7.2rem;
    padding:18px 20px;
    border:1px solid var(--archive-line);
    border-radius:var(--v2-radius-card, 3px);
    background:color-mix(in srgb, var(--bg-card, #161619) 62%, transparent);
    transition:border-color 160ms ease, background 160ms ease;
  }
  .cover-stats article:first-child {
    grid-column:1 / -1;
    border-color:color-mix(in srgb, var(--archive-accent) 36%, var(--archive-line));
    background:linear-gradient(135deg, color-mix(in srgb, var(--archive-accent) 10%, var(--bg-card, #161619)), color-mix(in srgb, var(--bg-card, #161619) 70%, transparent));
  }
  .cover-stats article:hover { border-color:var(--border-hover, var(--archive-line)); }
  .cover-stats span { color:var(--archive-muted); font:400 12px/1.2 var(--v2-font-body,var(--font-ui)); }
  .cover-stats strong { display:block; margin-top:12px; font-family:var(--v2-font-heading,"Shippori Mincho","Noto Serif SC","Songti SC",Georgia,serif); font-size:clamp(1.8rem,3vw,2.8rem); font-weight:500; font-variant-numeric:tabular-nums; line-height:1.05; letter-spacing:-.02em; color:var(--archive-paper); }
  .cover-stats p { margin:8px 0 0; color:var(--archive-muted); font-size:12px; line-height:1.4; }
  .archive-warning { margin:0; padding:14px clamp(28px,4vw,56px); border-bottom:1px solid var(--archive-line); color:#c9a15a; font-size:13px; }
  .archive-body { min-height:72dvh; display:grid; grid-template-columns:minmax(0,1.08fr) minmax(22rem,.92fr); border-bottom:1px solid var(--archive-line); }
  .archive-index { border-right:1px solid var(--archive-line); }
  .archive-index > div { border-bottom:1px solid var(--archive-line); }
  .archive-index button { width:100%; min-height:84px; display:grid; grid-template-columns:56px minmax(0,1fr) minmax(8rem,.4fr) 108px 18px; align-items:center; gap:16px; padding:16px clamp(24px,3.5vw,48px); border:0; background:transparent; color:var(--text-secondary); text-align:left; cursor:pointer; transition:color 140ms ease,background 140ms ease; }
  .archive-index button:hover,.archive-index button.active { color:var(--archive-paper); background:color-mix(in srgb,var(--archive-paper) 3%,transparent); }
  .archive-index button.active { box-shadow:inset 2px 0 var(--archive-paper); }
  .entry-kind,time { font-size:12px; line-height:1.3; font-variant-numeric:tabular-nums; }
  .entry-kind { color:var(--archive-muted); }
  .entry-title { font-family:var(--v2-font-heading,"Shippori Mincho","Noto Serif SC","Songti SC",Georgia,serif); font-size:clamp(1.05rem,1.4vw,1.35rem); font-weight:500; letter-spacing:-.01em; color:var(--archive-paper); }
  .entry-meta,time { color:var(--archive-muted); font-size:12px; }
  .entry-arrow { color:var(--archive-muted); font-size:12px; }
  .media-stage { position:sticky; top:54px; height:calc(100dvh - 118px); display:grid; grid-template-rows:auto minmax(0,1fr) auto; padding:clamp(24px,3.5vw,48px); overflow:hidden; }
  .stage-register { display:flex; justify-content:space-between; color:var(--archive-muted); font-size:12px; font-variant-numeric:tabular-nums; }
  .stage-image { min-height:0; margin:clamp(18px,3vh,36px) 0; overflow:hidden; border:1px solid var(--archive-line); border-radius:2px; background:var(--bg-surface,var(--bg-elev)); }
  .stage-image img { width:100%; height:100%; object-fit:cover; filter:saturate(.88) contrast(1.02); }
  .stage-image.no-image { display:grid; place-items:center; color:color-mix(in srgb,var(--archive-paper) 16%,transparent); font-family:var(--v2-font-heading,"Shippori Mincho","Noto Serif SC","Songti SC",Georgia,serif); font-size:10rem; font-weight:400; }
  .stage-copy { display:grid; grid-template-columns:1fr auto; align-items:end; gap:6px 16px; }
  .stage-copy span { grid-column:1/-1; color:var(--archive-muted); font-size:12px; }
  .stage-copy h2 { margin:0; font-family:var(--v2-font-heading,"Shippori Mincho","Noto Serif SC","Songti SC",Georgia,serif); font-size:clamp(1.6rem,2.6vw,2.6rem); font-weight:500; line-height:1.12; letter-spacing:-.015em; }
  .stage-copy p { margin:4px 0 0; color:var(--archive-muted); font-size:13px; }
  .stage-copy button,.archive-state button { grid-column:2; grid-row:2/4; align-self:end; min-height:36px; padding:0 18px; border:0; border-radius:2px; background:var(--archive-paper); color:var(--bg-deep); font:500 12.5px/1 var(--v2-font-body,var(--font-ui)); letter-spacing:.02em; cursor:pointer; box-shadow:none; transition:opacity 140ms ease; }
  .stage-copy button:hover,.archive-state button:hover { opacity:.86; }
  .data-interlude,.month-interlude { display:grid; grid-template-columns:minmax(14rem,.32fr) 1fr; gap:clamp(2rem,5vw,6rem); padding:clamp(36px,5vw,72px) clamp(28px,4vw,56px); border-bottom:1px solid var(--archive-line); }
  .data-interlude header h2,.month-interlude header h2 { margin:0; font-family:var(--v2-font-heading,"Shippori Mincho","Noto Serif SC","Songti SC",Georgia,serif); font-size:clamp(1.5rem,2.4vw,2.2rem); font-weight:500; line-height:1.2; letter-spacing:-.015em; }
  .frequency-list { display:grid; }
  .frequency-list div { min-height:38px; display:grid; grid-template-columns:68px 1fr 84px; align-items:center; gap:16px; border-bottom:1px solid var(--archive-line); }
  .frequency-list span,.frequency-list strong { font-size:12px; font-variant-numeric:tabular-nums; }
  .frequency-list strong { text-align:right; color:var(--archive-muted); font-weight:400; }
  .frequency-list i { height:2px; width:var(--bar); background:color-mix(in srgb,var(--archive-paper) 78%,#c9b99b); }
  .month-list { display:grid; grid-template-columns:repeat(4,minmax(0,1fr)); gap:0 24px; border-top:1px solid var(--archive-line); }
  .month-list article { position:relative; min-height:112px; padding:18px 0; border-bottom:1px solid var(--archive-line); background:transparent; }
  .month-list article::before { content:""; position:absolute; top:-1px; left:0; width:calc(var(--weight) * 100%); height:1.5px; background:color-mix(in srgb,var(--archive-paper) 72%,#c9b99b); }
  .month-list h3 { margin:0 0 10px; font-family:var(--v2-font-heading,"Shippori Mincho","Noto Serif SC","Songti SC",Georgia,serif); font-size:1.35rem; font-weight:500; letter-spacing:-.01em; color:var(--archive-paper); }
  .month-list strong { color:var(--archive-muted); font-size:13px; font-weight:400; font-variant-numeric:tabular-nums; }
  .archive-state { min-height:52vh; display:grid; place-items:center; align-content:center; gap:12px; padding:48px; text-align:center; color:var(--archive-muted); }
  .archive-state h2 { margin:0; font-family:var(--v2-font-heading,"Shippori Mincho","Noto Serif SC","Songti SC",Georgia,serif); font-size:clamp(1.6rem,3vw,2.6rem); font-weight:500; color:var(--archive-paper); }
  .archive-state p { margin:0; color:var(--archive-muted); font-size:13.5px; }
  button:focus-visible { outline:1px solid var(--archive-paper); outline-offset:-3px; }
  @media(max-width:1100px){.archive-index button{grid-template-columns:52px minmax(0,1fr) 96px 18px}.entry-meta{display:none}.archive-body{grid-template-columns:minmax(0,1fr) minmax(19rem,.8fr)}.month-list{grid-template-columns:repeat(2,minmax(0,1fr))}}
  @media(max-width:760px){.archive-cover{min-height:auto;grid-template-columns:1fr;padding:24px}.cover-stats{grid-column:1}.cover-title h1{font-size:clamp(2.8rem,15vw,4.5rem)}.archive-body{display:block}.media-stage{position:relative;top:0;height:auto;min-height:60dvh;border-bottom:1px solid var(--archive-line)}.archive-index button{grid-template-columns:46px 1fr 18px;min-height:76px;padding:14px 20px}.entry-meta,time{display:none}.data-interlude,.month-interlude{grid-template-columns:1fr;padding:32px 24px}.month-list{grid-template-columns:1fr 1fr}}
  @media(prefers-reduced-motion:reduce){.archive-index button,.stage-copy button,.archive-state button{transition:none}}
  :global([data-motion="reduce"]) .archive-index button,:global([data-motion="reduce"]) .stage-copy button,:global([data-motion="reduce"]) .archive-state button{transition:none}
</style>
