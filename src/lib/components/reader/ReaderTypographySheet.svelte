<script lang="ts">
  import {
    READER_PAPER_PRESETS,
    getReaderPaperTokens,
    type ReaderFontFamily,
    type ReaderLayoutMode,
    type ReaderPreferences,
  } from '../../stores/readerSettings';
  import Icon from '../Icon.svelte';

  let {
    open = false,
    preferences,
    onChange,
    onReset,
    onClose,
  }: {
    open?: boolean;
    preferences: ReaderPreferences;
    onChange: (patch: Partial<ReaderPreferences>) => void;
    onReset?: () => void;
    onClose: () => void;
  } = $props();

  const fontOptions: { id: ReaderFontFamily; label: string; sample: string }[] = [
    { id: 'serif-mincho', label: '明朝宋体', sample: '文' },
    { id: 'sans-clean', label: '简洁黑体', sample: 'Aa' },
    { id: 'rounded-jp', label: '柔圆体', sample: 'あ' },
  ];

  const layoutOptions: { id: ReaderLayoutMode; label: string }[] = [
    { id: 'scroll-continuous', label: '连续滚动' },
    { id: 'paged-two-column', label: '双栏翻页' },
  ];

  function parseInputNumber(event: Event): number {
    return Number((event.currentTarget as HTMLInputElement).value);
  }
</script>

{#if open}
  <button
    type="button"
    class="bunko-sheet-backdrop"
    aria-label="关闭排版设置"
    onclick={onClose}
  ></button>

  <div
    class="bunko-typography-sheet"
    role="dialog"
    aria-label="排版设置"
    data-testid="typography-sheet"
  >
    <div class="bunko-sheet-header">
      <h3 class="bunko-sheet-title">排版与纸张</h3>
      <button
        type="button"
        class="bunko-icon-btn"
        onclick={onClose}
        aria-label="关闭排版面板"
        data-testid="typography-close"
      >
        <Icon name="x" size={14} />
      </button>
    </div>

    <div class="sheet-group">
      <span class="group-label">纸张预设</span>
      <div class="swatch-grid">
        {#each READER_PAPER_PRESETS as preset (preset)}
          {@const tokens = getReaderPaperTokens(preset)}
          <button
            type="button"
            class="paper-swatch"
            class:is-active={preferences.paper === preset}
            style="--swatch-bg: {tokens.bg}; --swatch-text: {tokens.text}; --swatch-accent: {tokens.accent};"
            aria-pressed={preferences.paper === preset}
            data-testid="paper-preset-{preset}"
            onclick={() => onChange({ paper: preset })}
          >
            <span class="swatch-sample">文</span>
            <span class="swatch-name">{tokens.label}</span>
          </button>
        {/each}
      </div>
    </div>

    <div class="sheet-group">
      <span class="group-label">字体</span>
      <div class="pill-row">
        {#each fontOptions as option (option.id)}
          <button
            type="button"
            class="pill-btn"
            class:is-active={preferences.fontFamily === option.id}
            aria-pressed={preferences.fontFamily === option.id}
            data-testid="font-family-{option.id}"
            onclick={() => onChange({ fontFamily: option.id })}
          >
            <span class="pill-sample">{option.sample}</span>
            <span>{option.label}</span>
          </button>
        {/each}
      </div>
    </div>

    <div class="sheet-group">
      <span class="group-label">版式</span>
      <div class="pill-row pill-row--two">
        {#each layoutOptions as option (option.id)}
          <button
            type="button"
            class="pill-btn"
            class:is-active={preferences.layoutMode === option.id}
            aria-pressed={preferences.layoutMode === option.id}
            data-testid="layout-{option.id}"
            onclick={() => onChange({ layoutMode: option.id })}
          >
            {option.label}
          </button>
        {/each}
      </div>
    </div>

    <div class="slider-list">
      <label class="slider-row">
        <span class="slider-meta">
          <span>字号</span>
          <span class="slider-val">{preferences.fontSizePx}px</span>
        </span>
        <input
          type="range"
          min="15"
          max="28"
          step="1"
          value={preferences.fontSizePx}
          data-testid="pref-font-size"
          oninput={(event) => onChange({ fontSizePx: parseInputNumber(event) })}
        />
      </label>

      <label class="slider-row">
        <span class="slider-meta">
          <span>行高</span>
          <span class="slider-val">{preferences.lineHeight.toFixed(2)}</span>
        </span>
        <input
          type="range"
          min="1.6"
          max="2.2"
          step="0.05"
          value={preferences.lineHeight}
          data-testid="pref-line-height"
          oninput={(event) => onChange({ lineHeight: parseInputNumber(event) })}
        />
      </label>

      <label class="slider-row">
        <span class="slider-meta">
          <span>行宽</span>
          <span class="slider-val">{preferences.maxMeasureCh}ch</span>
        </span>
        <input
          type="range"
          min="52"
          max="80"
          step="1"
          value={preferences.maxMeasureCh}
          data-testid="pref-max-measure"
          oninput={(event) => onChange({ maxMeasureCh: parseInputNumber(event) })}
        />
      </label>

      <label class="slider-row">
        <span class="slider-meta">
          <span>段间距</span>
          <span class="slider-val">{preferences.paragraphSpacingEm.toFixed(2)}em</span>
        </span>
        <input
          type="range"
          min="0.6"
          max="1.4"
          step="0.05"
          value={preferences.paragraphSpacingEm}
          data-testid="pref-para-spacing"
          oninput={(event) => onChange({ paragraphSpacingEm: parseInputNumber(event) })}
        />
      </label>
    </div>

    <div class="toggle-list">
      <label class="toggle-row">
        <span>首行缩进（2em）</span>
        <input
          type="checkbox"
          checked={preferences.firstLineIndent}
          data-testid="pref-first-line-indent"
          onchange={(event) => onChange({ firstLineIndent: (event.currentTarget as HTMLInputElement).checked })}
        />
      </label>

      <label class="toggle-row">
        <span>滚动自动隐藏顶栏</span>
        <input
          type="checkbox"
          checked={preferences.autoHideChrome}
          data-testid="pref-auto-hide-chrome"
          onchange={(event) => onChange({ autoHideChrome: (event.currentTarget as HTMLInputElement).checked })}
        />
      </label>
    </div>

    {#if onReset}
      <button
        type="button"
        class="bunko-tool-btn reset-btn"
        onclick={onReset}
        data-testid="pref-reset"
      >
        恢复默认排版
      </button>
    {/if}
  </div>
{/if}

<style>
  .bunko-sheet-backdrop {
    background: rgba(8, 8, 9, 0.36);
    border: 0;
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
  }

  .bunko-typography-sheet {
    top: 0;
    bottom: 0;
    right: 0;
    height: 100%;
    max-height: 100%;
    width: min(21.5rem, 100%);
    padding: 1.5rem 1.4rem 2rem;
    gap: 1.35rem;
    border: 0;
    border-left: 1px solid var(--bunko-border, var(--border));
    border-radius: 0;
    background: var(--bunko-bg, var(--bg-deep));
    color: var(--bunko-text, var(--text-primary));
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
    box-shadow: none;
  }

  .bunko-sheet-header {
    padding-bottom: 0.9rem;
    border-bottom: 1px solid var(--bunko-border, var(--border));
  }

  .bunko-sheet-title {
    font-family: "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif;
    font-size: 1.05rem;
    font-weight: 500;
    letter-spacing: 0.04em;
    color: var(--bunko-text, var(--text-primary));
  }

  .bunko-icon-btn {
    border: 1px solid transparent;
    border-radius: 2px;
    background: transparent;
    color: var(--bunko-muted, var(--text-muted));
    box-shadow: none;
  }

  .bunko-icon-btn:hover,
  .bunko-icon-btn:focus-visible {
    border-color: var(--bunko-border, var(--border));
    background: transparent;
    color: var(--bunko-text, var(--text-primary));
    outline: none;
  }

  .sheet-group {
    display: flex;
    flex-direction: column;
    gap: 0.65rem;
  }

  .group-label {
    color: var(--bunko-muted, var(--text-muted));
    font-size: 0.74rem;
    font-weight: 500;
    letter-spacing: 0.04em;
  }

  .swatch-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 0.5rem;
  }

  .paper-swatch {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.35rem;
    padding: 0.65rem 0.25rem;
    border: 1px solid var(--bunko-border, var(--border));
    border-radius: 2px;
    background: var(--swatch-bg);
    color: var(--swatch-text);
    box-shadow: none;
    cursor: pointer;
    font: inherit;
    transition: border-color 140ms ease, outline-color 140ms ease;
  }

  .paper-swatch:hover {
    border-color: var(--bunko-text, var(--text-primary));
  }

  .paper-swatch.is-active {
    border-color: var(--bunko-text, var(--text-primary));
    outline: 1px solid var(--bunko-text, var(--text-primary));
    outline-offset: 2px;
    box-shadow: none;
  }

  .swatch-sample {
    font-family: "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif;
    font-size: 1rem;
    font-weight: 500;
    line-height: 1.1;
  }

  .swatch-name {
    font-size: 0.66rem;
    opacity: 0.85;
    white-space: nowrap;
  }

  .pill-row {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.65rem;
  }

  .pill-row--two {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .pill-btn {
    display: inline-flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.2rem;
    min-height: 2.5rem;
    padding: 0.45rem 0.2rem 0.55rem;
    border: 0;
    border-bottom: 1px solid var(--bunko-border, var(--border));
    border-radius: 0;
    background: transparent;
    color: var(--bunko-muted, var(--text-muted));
    box-shadow: none;
    font: inherit;
    font-size: 0.74rem;
    cursor: pointer;
    transition: color 140ms ease, border-color 140ms ease;
  }

  .pill-btn:hover {
    color: var(--bunko-text, var(--text-primary));
  }

  .pill-btn.is-active {
    color: var(--bunko-text, var(--text-primary));
    border-bottom: 1.5px solid var(--bunko-text, var(--text-primary));
    background: transparent;
    font-weight: 500;
  }

  .pill-sample {
    font-size: 0.9rem;
    font-weight: 500;
    line-height: 1.1;
  }

  .slider-list {
    display: flex;
    flex-direction: column;
    gap: 0.95rem;
    padding-top: 1.1rem;
    border-top: 1px solid var(--bunko-border, var(--border));
  }

  .slider-row {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    font-size: 0.78rem;
  }

  .slider-meta {
    display: flex;
    justify-content: space-between;
    color: var(--bunko-text, var(--text-primary));
  }

  .slider-val {
    color: var(--bunko-muted, var(--text-muted));
    font-variant-numeric: tabular-nums;
  }

  .slider-row input[type="range"] {
    -webkit-appearance: none;
    appearance: none;
    width: 100%;
    height: 1px;
    background: var(--bunko-hairline, var(--bunko-border, var(--border)));
    border-radius: 0;
    margin: 0.35rem 0;
    cursor: pointer;
    outline: none;
  }

  .slider-row input[type="range"]::-webkit-slider-thumb {
    -webkit-appearance: none;
    appearance: none;
    width: 10px;
    height: 10px;
    border-radius: 1px;
    border: 1px solid var(--bunko-text, var(--text-primary));
    background: var(--bunko-text, var(--text-primary));
    box-shadow: none;
    cursor: pointer;
  }

  .slider-row input[type="range"]:focus-visible::-webkit-slider-thumb {
    outline: 1px solid var(--bunko-text, var(--text-primary));
    outline-offset: 2px;
  }

  .toggle-list {
    display: flex;
    flex-direction: column;
    gap: 0;
    border-top: 1px solid var(--bunko-border, var(--border));
  }

  .toggle-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    padding: 0.8rem 0;
    border-bottom: 1px solid var(--bunko-border, var(--border));
    font-size: 0.8rem;
    color: var(--bunko-text, var(--text-primary));
    cursor: pointer;
  }

  .toggle-row input[type="checkbox"] {
    -webkit-appearance: none;
    appearance: none;
    position: relative;
    width: 15px;
    height: 15px;
    margin: 0;
    border: 1px solid var(--bunko-hairline, var(--bunko-border, var(--border)));
    border-radius: 2px;
    background: transparent;
    cursor: pointer;
    flex-shrink: 0;
  }

  .toggle-row input[type="checkbox"]:checked {
    border-color: var(--bunko-text, var(--text-primary));
    background: var(--bunko-text, var(--text-primary));
  }

  .toggle-row input[type="checkbox"]:checked::after {
    content: "";
    position: absolute;
    left: 4px;
    top: 1px;
    width: 4px;
    height: 8px;
    border: solid var(--bunko-bg, var(--bg-deep));
    border-width: 0 1.5px 1.5px 0;
    transform: rotate(42deg);
  }

  .toggle-row input[type="checkbox"]:focus-visible {
    outline: 1px solid var(--bunko-text, var(--text-primary));
    outline-offset: 2px;
  }

  .reset-btn {
    width: 100%;
    margin-top: auto;
    padding: 0.65rem 1rem;
    border: 1px solid var(--bunko-border, var(--border));
    border-radius: 2px;
    background: transparent;
    color: var(--bunko-text, var(--text-primary));
    box-shadow: none;
    font-size: 0.78rem;
    letter-spacing: 0.03em;
    cursor: pointer;
    transition: border-color 140ms ease;
  }

  .reset-btn:hover,
  .reset-btn:focus-visible {
    border-color: var(--bunko-text, var(--text-primary));
    background: transparent;
    outline: none;
  }

  @media (prefers-reduced-motion: reduce) {
    .paper-swatch,
    .pill-btn,
    .reset-btn { transition: none; }
  }
  :global([data-motion="reduce"]) .paper-swatch,
  :global([data-motion="reduce"]) .pill-btn,
  :global([data-motion="reduce"]) .reset-btn { transition: none; }
</style>
