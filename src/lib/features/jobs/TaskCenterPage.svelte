<script lang="ts">
  import Card from "../../components/ui/Card.svelte";
  import Icon from "../../components/Icon.svelte";
  import JobsPanel from "./JobsPanel.svelte";
</script>

<section class="task-center-page" data-testid="task-center-page">
  <Card class="task-center-head" padding="md">
    <div class="head-copy">
      <span class="eyebrow">任务队列</span>
      <h1>任务中心</h1>
      <p>查看下载、导入、刮削、验证、备份与更新。</p>
    </div>
    <div class="privacy-note" aria-label="隐私说明">
      <Icon name="check" size={16} />
      <span>仅展示脱敏摘要，不显示凭据。</span>
    </div>
  </Card>

  <div class="task-center-grid">
    <Card class="task-center-body" padding="md"><JobsPanel /></Card>
    <aside class="task-brief" aria-label="任务运行说明">
      <span class="brief-register">来源说明</span>
      <h2>任务来源</h2>
      <div class="brief-list">
        <div><strong>下载与更新</strong><small>资源与应用更新</small></div>
        <div><strong>导入与刮削</strong><small>库扫描与元数据</small></div>
        <div><strong>来源验证</strong><small>媒体来源连通性</small></div>
        <div><strong>备份与恢复</strong><small>存档与配置迁移</small></div>
      </div>
      <p>可恢复任务会在下次启动重新入队；错误信息保持脱敏。</p>
    </aside>
  </div>
</section>

<style>
  .task-center-page { min-width: 0; min-height: 100%; padding: clamp(20px, 2.4vw, 32px); overflow: auto; display: grid; align-content: start; gap: 18px; background: var(--bg-void, var(--bg-base)); }
  :global(.task-center-head) { min-width: 0; display: flex; align-items: center; justify-content: space-between; gap: 20px; border-radius: 3px; border-color: rgba(240, 237, 230, 0.09); background: var(--bg-surface); box-shadow: none; }
  .head-copy { min-width: 0; }
  .eyebrow { display: block; margin-bottom: 6px; color: var(--text-muted); font-size: 11px; line-height: 1; letter-spacing: 0.1em; }
  h1 { margin: 0; color: var(--text-primary); font: 600 clamp(24px, 3vw, 32px)/1.15 var(--font-display, "Shippori Mincho", "Noto Serif SC", Georgia, serif); letter-spacing: -0.02em; }
  p { margin: 8px 0 0; color: var(--text-muted); font-size: 13px; line-height: 1.6; }
  .privacy-note { max-width: 330px; padding: 10px 12px; border: 1px solid rgba(240, 237, 230, 0.09); border-radius: 2px; display: flex; align-items: center; gap: 8px; color: var(--text-secondary); background: var(--bg-deep, var(--bg-elev)); font-size: 12px; line-height: 1.5; }
  .privacy-note :global(.icon) { color: var(--accent); flex: 0 0 auto; }
  :global(.task-center-body) { min-width: 0; border-radius: 3px; border-color: rgba(240, 237, 230, 0.09); background: var(--bg-surface); box-shadow: none; font-variant-numeric: tabular-nums; }
  @media (max-width: 760px) { .task-center-page { padding: 14px; } :global(.task-center-head) { align-items: flex-start; flex-direction: column; } .privacy-note { max-width: none; } }

  .task-center-grid { min-width: 0; display: grid; grid-template-columns: minmax(0, 1fr) minmax(240px, 310px); gap: 18px; align-items: start; }
  .task-brief { position: sticky; top: 16px; padding: 20px; border: 1px solid rgba(240, 237, 230, 0.09); border-radius: 3px; background: var(--bg-surface); }
  .brief-register { color: var(--text-muted); font-size: 11px; line-height: 1; letter-spacing: 0.1em; }
  .task-brief h2 { margin: 10px 0 14px; color: var(--text-primary); font: 600 clamp(1.2rem, 1.8vw, 1.5rem)/1.2 var(--font-display, "Shippori Mincho", "Noto Serif SC", Georgia, serif); letter-spacing: -0.02em; }
  .brief-list { display: grid; border-top: 1px solid rgba(240, 237, 230, 0.09); }
  .brief-list div { display: grid; gap: 3px; padding: 12px 6px; border-bottom: 1px solid rgba(240, 237, 230, 0.09); transition: background 140ms ease, padding-left 140ms ease; }
  .brief-list div:hover { background: color-mix(in srgb, var(--accent, #c9b896) 7%, transparent); padding-left: 10px; }
  .brief-list strong { color: var(--text-primary); font-size: 13px; font-weight: 500; }
  .brief-list small { color: var(--text-muted); font-size: 11px; line-height: 1.5; }
  .task-brief > p { margin: 14px 0 0; color: var(--text-muted); font-size: 11px; line-height: 1.65; }
  @media (max-width: 900px) { .task-center-grid { grid-template-columns: 1fr; } .task-brief { position: static; } .brief-list { grid-template-columns: repeat(2, minmax(0, 1fr)); } .brief-list div:nth-child(odd) { border-right: 1px solid rgba(240, 237, 230, 0.09); padding-right: 14px; } .brief-list div:nth-child(even) { padding-left: 14px; } }
  @media (max-width: 560px) { .brief-list { grid-template-columns: 1fr; } .brief-list div:nth-child(odd) { border-right: 0; padding-right: 0; } .brief-list div:nth-child(even) { padding-left: 0; } }
</style>




