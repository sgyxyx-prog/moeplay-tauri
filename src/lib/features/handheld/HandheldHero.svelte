<script lang="ts">
  import type { HandheldMediaKind } from "./mediaTypes";

  interface Props {
    title: string;
    eyebrow?: string;
    subtitle?: string;
    cover?: string | null;
    fallback?: string;
    progress?: number;
    progressLabel?: string;
    kind?: HandheldMediaKind | "game";
    actionLabel: string;
    secondaryLabel?: string;
    onAction: () => void | Promise<void>;
    onSecondary?: () => void | Promise<void>;
  }

  let {
    title,
    eyebrow = "最近活动",
    subtitle = "",
    cover = null,
    fallback = "",
    progress = 0,
    progressLabel = "",
    kind = "game",
    actionLabel,
    secondaryLabel,
    onAction,
    onSecondary,
  }: Props = $props();

  let imageFailed = $state(false);
  const safeProgress = $derived(Math.min(1, Math.max(0, Number.isFinite(progress) ? progress : 0)));
  const imageSource = $derived(!imageFailed && cover ? cover : fallback);

  function handleImageError() {
    if (fallback && imageSource !== fallback) imageFailed = true;
  }

  $effect(() => {
    cover;
    imageFailed = false;
  });
</script>

<section class="hh-hero hh-hero--{kind}" aria-label="最近活动">
  <div class="hh-hero__copy">
    <span class="hh-hero__eyebrow">{eyebrow}</span>
    <h1>{title}</h1>
    {#if subtitle}<p>{subtitle}</p>{/if}
    {#if progressLabel || safeProgress > 0}
      <div class="hh-hero__progress-copy"><span>{progressLabel || "进度"}</span><b>{Math.round(safeProgress * 100)}%</b></div>
      <div class="hh-hero__progress" aria-label={progressLabel || "进度"}><i style={`width:${safeProgress * 100}%`}></i></div>
    {/if}
    <div class="hh-hero__actions">
      <button type="button" class="hh-hero__action primary" onclick={() => void onAction()}>{actionLabel}</button>
      {#if secondaryLabel && onSecondary}<button type="button" class="hh-hero__action" onclick={() => void onSecondary?.()}>{secondaryLabel}</button>{/if}
    </div>
  </div>
  <div class="hh-hero__art" aria-hidden="true">
    {#if imageSource}<img src={imageSource} alt="" onerror={handleImageError} />{:else}<span>{title.slice(0, 2)}</span>{/if}
    <div class="hh-hero__art-wash"></div>
  </div>
</section>

<style>
  .hh-hero { --hero-accent: var(--v2-color-accent, #c9b896); --hero-ink: var(--v2-color-text, #f0ede6); position: relative; display: grid; grid-template-columns: minmax(0, 1fr) minmax(170px, 34%); min-height: 154px; overflow: hidden; border: 1px solid var(--v2-color-border, rgba(240, 237, 230, .12)); border-radius: 3px; background: var(--v2-color-surface, #121214); box-shadow: none; }
  .hh-hero--anime,
  .hh-hero--comic,
  .hh-hero--novel { --hero-accent: var(--v2-color-accent, #c9b896); }
  .hh-hero__copy { position: relative; z-index: 1; display: flex; min-width: 0; flex-direction: column; align-items: flex-start; justify-content: center; gap: 7px; padding: 18px 22px; }
  .hh-hero__eyebrow { color: var(--hero-accent); font: 600 10px/1 var(--v2-font-body, var(--font-ui, system-ui)); letter-spacing: .04em; }
  .hh-hero h1 { max-width: 100%; margin: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--hero-ink); font: 700 clamp(1.35rem, 3.2vw, 2rem)/1.08 var(--v2-font-heading, var(--font-display, serif)); letter-spacing: -.02em; }
  .hh-hero p { max-width: 560px; margin: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--v2-color-text-secondary, #aba59b); font-size: .78rem; }
  .hh-hero__progress-copy { display: flex; align-items: center; gap: 10px; color: var(--v2-color-text-muted, #78736a); font: 500 10px/1 var(--v2-font-body, var(--font-ui, system-ui)); font-variant-numeric: tabular-nums; }
  .hh-hero__progress-copy b { color: var(--hero-ink); }
  .hh-hero__progress { width: min(260px, 100%); height: 2px; overflow: hidden; background: var(--v2-color-border, rgba(240, 237, 230, .14)); }
  .hh-hero__progress i { display: block; height: 100%; background: var(--hero-accent); box-shadow: none; }
  .hh-hero__actions { display: flex; gap: 8px; margin-top: 3px; }
  .hh-hero__action { min-width: 44px; min-height: 38px; padding: 0 14px; border: 1px solid var(--v2-color-border, rgba(240, 237, 230, .16)); border-radius: 2px; background: var(--v2-color-surface-raised, #161619); color: var(--hero-ink); font: 600 .72rem/1 var(--v2-font-body, var(--font-ui, system-ui)); cursor: pointer; }
  .hh-hero__action.primary { border-color: var(--hero-ink); background: var(--hero-ink); color: #0b0b0c; font-weight: 700; }
  .hh-hero__action.primary:hover { border-color: var(--hero-accent); background: var(--hero-accent); }
  .hh-hero__action:hover { border-color: var(--v2-color-border-strong, rgba(240, 237, 230, .28)); }
  .hh-hero__action:focus-visible { outline: 2px solid var(--hero-ink); outline-offset: 2px; }
  .hh-hero__art { position: relative; min-width: 0; overflow: hidden; background: var(--v2-color-surface-raised, #161619); }
  .hh-hero__art img, .hh-hero__art-wash { position: absolute; inset: 0; width: 100%; height: 100%; }
  .hh-hero__art img { object-fit: cover; opacity: .68; filter: saturate(.95); }
  .hh-hero__art-wash { background: linear-gradient(90deg, rgba(18, 18, 20, .9), transparent 58%), linear-gradient(180deg, transparent 50%, rgba(11, 11, 12, .45)); }
  .hh-hero__art > span { position: absolute; inset: 0; display: grid; place-items: center; color: var(--v2-color-text-muted, #78736a); font: 700 2.2rem/1 var(--v2-font-heading, var(--font-display, serif)); }
  @media (max-width: 620px) { .hh-hero { grid-template-columns: minmax(0, 1fr) 28%; } .hh-hero__copy { padding-inline: 14px; } .hh-hero__action { padding-inline: 10px; } }
  @media (prefers-reduced-motion: reduce) { .hh-hero__action { transition: none; } }
</style>
