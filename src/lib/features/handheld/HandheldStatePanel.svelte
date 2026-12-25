<script lang="ts">
  import mascot from "../../assets/handheld/mascot-anime.webp";
  import type { HandheldStateModel } from "./mediaTypes";

  interface Props extends HandheldStateModel {
    compact?: boolean;
  }

  let { state, title = "暂无内容", description = "选择一个内容开始探索。", primaryAction, secondaryAction, compact = false }: Props = $props();

  async function run(action: typeof primaryAction | typeof secondaryAction) {
    if (!action) return;
    await action.run();
  }
</script>

<section class:compact class="hh-state-panel hh-state-panel--{state}" data-state={state} aria-live={state === "error" ? "assertive" : "polite"}>
  <div class="hh-state-panel__art"><img src={mascot} alt="" /></div>
  <div class="hh-state-panel__copy">
    <span class="hh-state-panel__kicker">MOEPLAY / {state.toUpperCase()}</span>
    <h2>{title}</h2>
    <p>{description}</p>
  </div>
  {#if primaryAction || secondaryAction}
    <div class="hh-state-panel__actions">
      {#if primaryAction}<button class="hh-state-panel__action primary" type="button" onclick={() => void run(primaryAction)}>{primaryAction.label}</button>{/if}
      {#if secondaryAction}<button class="hh-state-panel__action" type="button" onclick={() => void run(secondaryAction)}>{secondaryAction.label}</button>{/if}
    </div>
  {/if}
</section>

<style>
  .hh-state-panel {
    display: grid;
    grid-template-columns: 112px minmax(0, 1fr) auto;
    align-items: center;
    gap: 22px;
    min-height: 190px;
    padding: 24px 28px;
    border-radius: 14px;
    border: 1px solid color-mix(in srgb, var(--border, #fff) 16%, transparent);
    background: linear-gradient(125deg, rgba(16, 18, 24, 0.94), rgba(24, 21, 18, 0.86));
    color: var(--text-primary, #f4efe6);
  }
  .hh-state-panel.compact { grid-template-columns: 76px minmax(0, 1fr); min-height: 120px; padding: 20px 22px; gap: 12px 18px; }
  .compact .hh-state-panel__art { grid-row: 1 / span 2; }
  .compact .hh-state-panel__actions { grid-column: 2; justify-content: flex-start; margin-top: 4px; }
  .hh-state-panel__art { display: grid; place-items: center; align-self: stretch; min-width: 0; }
  .hh-state-panel__art img { display: block; max-width: 112px; max-height: 142px; object-fit: contain; filter: drop-shadow(0 12px 20px rgb(0 0 0 / .26)); }
  .compact .hh-state-panel__art img { max-width: 72px; max-height: 92px; }
  .hh-state-panel__copy { min-width: 0; }
  .hh-state-panel__kicker { color: #d8bf8c; font: 700 10px/1 var(--font-mono, monospace); letter-spacing: .16em; }
  .hh-state-panel h2 { margin: 8px 0 6px; font: 700 clamp(1.2rem, 2.6vw, 1.85rem)/1.1 var(--font-display, system-ui); letter-spacing: -.025em; }
  .hh-state-panel p { max-width: 560px; margin: 0; color: var(--text-secondary, rgb(244 239 230 / .68)); font-size: .84rem; line-height: 1.65; }
  .hh-state-panel__actions { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 9px; }
  .hh-state-panel__action { min-height: 44px; padding: 0 18px; border-radius: 10px; white-space: nowrap; border: 1px solid var(--border, rgb(244 239 230 / .16)); background: rgba(255, 255, 255, 0.06); color: var(--text-primary, #f4efe6); font: 650 .82rem/1 var(--font-ui, system-ui); cursor: pointer; }
  .hh-state-panel__action.primary { border-color: #f5ebd5; background: linear-gradient(135deg, #efe2c6 0%, #d5b880 100%); color: #14110b; }
  .hh-state-panel__action:hover { border-color: #e6cfa1; }
  .hh-state-panel__action:focus-visible { outline: 2px solid #e6cfa1; outline-offset: 3px; }
  @media (max-width: 700px) {
    .hh-state-panel { grid-template-columns: 76px minmax(0, 1fr); padding: 18px; gap: 14px; }
    .hh-state-panel__art img { max-width: 76px; max-height: 100px; }
    .hh-state-panel__actions { grid-column: 2; justify-content: flex-start; }
  }
</style>
