<script lang="ts">
  import type { HandheldMediaKind } from "./mediaTypes";

  export interface HandheldRailItem {
    id: string;
    title: string;
    cover?: string | null;
    subtitle?: string;
    progress?: number;
    kind?: HandheldMediaKind | "game";
  }

  interface Props {
    title: string;
    kicker?: string;
    items: HandheldRailItem[];
    activeIndex?: number;
    onSelect?: (item: HandheldRailItem, index: number) => void;
    onOpen?: (item: HandheldRailItem, index: number) => void;
  }

  let { title, kicker = "继续", items, activeIndex = 0, onSelect, onOpen }: Props = $props();
</script>

{#if items.length > 0}
  <section class="hh-rail" aria-label={title} data-testid="handheld-rail">
    <header class="hh-rail__header"><span>{kicker}</span><h2>{title}</h2><small>{items.length} 项 · ← → 浏览</small></header>
    <div class="hh-rail__track" role="listbox" aria-label={title} tabindex="0">
      {#each items as item, index (item.id)}
        <button
          type="button"
          class:active={index === activeIndex}
          class="hh-rail__card"
          data-rail-index={index}
          role="option"
          aria-selected={index === activeIndex}
          onclick={() => onSelect?.(item, index)}
          ondblclick={() => onOpen?.(item, index)}
        >
          <span class="hh-rail__cover">
            {#if item.cover}<img src={item.cover} alt="" loading="lazy" />{:else}<span>{item.title.slice(0, 1)}</span>{/if}
            {#if item.progress != null}<span class="hh-rail__progress"><i style={`width:${Math.max(0, Math.min(1, item.progress)) * 100}%`}></i></span>{/if}
          </span>
          <strong>{item.title}</strong>
          {#if item.subtitle}<small>{item.subtitle}</small>{/if}
        </button>
      {/each}
    </div>
  </section>
{/if}

<style>
  .hh-rail { min-width: 0; }
  .hh-rail__header { display: flex; align-items: baseline; gap: 10px; padding: 0 2px 8px; border-bottom: 1px solid var(--v2-color-border, rgba(240, 237, 230, .12)); }
  .hh-rail__header span { color: var(--v2-color-accent, #c9b896); font: 600 10px/1 var(--v2-font-body, var(--font-ui, system-ui)); letter-spacing: .04em; }
  .hh-rail__header h2 { margin: 0; color: var(--v2-color-text, #f0ede6); font: 700 1rem/1 var(--v2-font-heading, var(--font-display, serif)); }
  .hh-rail__header small { margin-left: auto; color: var(--v2-color-text-muted, #78736a); font: 500 10px/1 var(--v2-font-body, var(--font-ui, system-ui)); letter-spacing: .03em; font-variant-numeric: tabular-nums; }
  .hh-rail__track { display: flex; gap: 12px; overflow-x: auto; padding: 12px 6px 10px; scrollbar-width: none; scroll-snap-type: x proximity; }
  .hh-rail__track::-webkit-scrollbar { display: none; }
  .hh-rail__card { flex: 0 0 clamp(104px, 13vw, 152px); display: grid; gap: 6px; min-width: 44px; padding: 0; border: 0; background: transparent; color: var(--v2-color-text-secondary, #aba59b); text-align: left; cursor: pointer; scroll-snap-align: start; }
  .hh-rail__card.active { color: var(--v2-color-text, #f0ede6); }
  .hh-rail__cover { position: relative; display: grid; place-items: center; aspect-ratio: 3 / 4; overflow: hidden; border: 0; border-radius: 3px; background: var(--v2-color-surface-raised, #161619); font: 700 2rem/1 var(--v2-font-heading, var(--font-display, serif)); color: var(--v2-color-text-muted, #78736a); }
  .hh-rail__card.active .hh-rail__cover,
  .hh-rail__card:focus-visible .hh-rail__cover { border: 0; outline: 2px solid var(--v2-color-text, #f0ede6); outline-offset: 3px; box-shadow: none; }
  .hh-rail__cover img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .hh-rail__progress { position: absolute; right: 0; bottom: 0; left: 0; height: 2px; background: rgba(11, 11, 12, .65); }
  .hh-rail__progress i { display: block; height: 100%; background: var(--v2-color-accent, #c9b896); }
  .hh-rail__card strong, .hh-rail__card small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .hh-rail__card strong { font-size: .74rem; font-weight: 600; }
  .hh-rail__card small { color: var(--v2-color-text-muted, #78736a); font-size: .64rem; font-variant-numeric: tabular-nums; }
  .hh-rail__card:focus-visible { outline: none; }
</style>
