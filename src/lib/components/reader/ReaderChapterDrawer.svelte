<script lang="ts">
  import Icon from '../Icon.svelte';

  export interface ReaderChapterItem {
    id: string;
    title: string;
  }

  let {
    open = false,
    chapters = [],
    activeChapterId = '',
    onSelectChapter,
    onClose,
  }: {
    open?: boolean;
    chapters?: ReaderChapterItem[];
    activeChapterId?: string;
    onSelectChapter?: (chapterId: string) => void;
    onClose: () => void;
  } = $props();

  function selectChapter(id: string) {
    onSelectChapter?.(id);
    onClose();
  }
</script>

{#if open}
  <button
    type="button"
    class="bunko-sheet-backdrop"
    aria-label="关闭目录"
    onclick={onClose}
  ></button>

  <div
    class="bunko-chapter-drawer"
    role="dialog"
    aria-label="章节目录"
    data-testid="chapter-drawer"
  >
    <div class="bunko-sheet-header">
      <h3 class="bunko-sheet-title">目次</h3>
      <button
        type="button"
        class="bunko-icon-btn"
        onclick={onClose}
        aria-label="关闭目录"
        data-testid="chapter-drawer-close"
      >
        <Icon name="x" size={14} />
      </button>
    </div>

    {#if chapters.length === 0}
      <div class="chapter-empty" data-testid="chapter-drawer-empty">
        <Icon name="book" size={22} />
        <span>暂无章节目录</span>
      </div>
    {:else}
      <ul class="chapter-list">
        {#each chapters as chapter (chapter.id)}
          {@const active = chapter.id === activeChapterId}
          <li>
            <button
              type="button"
              class="chapter-item"
              class:is-active={active}
              aria-current={active ? 'true' : undefined}
              data-testid="chapter-item-{chapter.id}"
              onclick={() => selectChapter(chapter.id)}
            >
              <span class="chapter-name">{chapter.title}</span>
              {#if active}
                <Icon name="check" size={14} />
              {/if}
            </button>
          </li>
        {/each}
      </ul>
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

  .bunko-chapter-drawer {
    top: 0;
    bottom: 0;
    left: 0;
    height: 100%;
    max-height: 100%;
    width: min(21rem, 100%);
    padding: 1.5rem 1.25rem 2rem;
    gap: 0.9rem;
    border: 0;
    border-right: 1px solid var(--bunko-border, var(--border));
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
    letter-spacing: 0.06em;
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

  .chapter-empty {
    display: grid;
    place-items: center;
    gap: 0.55rem;
    padding: 3rem 1rem;
    color: var(--bunko-muted, var(--text-muted));
    font-size: 0.82rem;
  }

  .chapter-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0;
  }

  .chapter-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    width: 100%;
    padding: 0.8rem 0.6rem 0.8rem 0.85rem;
    border: 0;
    border-left: 2px solid transparent;
    border-bottom: 1px solid var(--bunko-border, var(--border));
    border-radius: 0;
    background: transparent;
    color: var(--bunko-muted, var(--text-secondary));
    box-shadow: none;
    font: inherit;
    font-size: 0.84rem;
    text-align: left;
    cursor: pointer;
    transition: border-color 140ms ease, color 140ms ease;
  }

  .chapter-item:hover,
  .chapter-item:focus-visible {
    background: transparent;
    border-bottom-color: var(--bunko-hairline, var(--bunko-border, var(--border)));
    color: var(--bunko-text, var(--text-primary));
    outline: none;
  }

  .chapter-item.is-active {
    background: transparent;
    border-left-color: var(--bunko-text, var(--text-primary));
    border-bottom-color: var(--bunko-hairline, var(--bunko-border, var(--border)));
    color: var(--bunko-text, var(--text-primary));
    font-weight: 500;
  }

  .chapter-name {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  @media (prefers-reduced-motion: reduce) {
    .chapter-item { transition: none; }
  }
  :global([data-motion="reduce"]) .chapter-item { transition: none; }
</style>
