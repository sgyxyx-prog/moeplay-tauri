<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { breezeErrorMessage, breezeImage, type BreezeRecord } from "../../api/breeze";

  let {
    uuid,
    url,
    extern = {},
    index,
    comicId,
    chapterId,
    onloaded,
  }: {
    uuid: string;
    url: string;
    extern?: BreezeRecord;
    index: number;
    comicId: string;
    chapterId: string;
    onloaded?: (index: number) => void;
  } = $props();

  let container: HTMLElement | undefined = $state();
  let src = $state("");
  let error = $state("");
  let loading = $state(false);
  let observed = false;
  let requestId = 0;
  let observer: IntersectionObserver | undefined;

  async function loadPage() {
    if (loading || src) return;
    const current = ++requestId;
    loading = true;
    error = "";
    try {
      const result = await breezeImage(uuid, url, extern);
      if (current !== requestId) return;
      src = result;
      onloaded?.(index);
    } catch (cause) {
      if (current === requestId) error = breezeErrorMessage(cause);
    } finally {
      if (current === requestId) loading = false;
    }
  }

  function observe() {
    if (observed) return;
    observed = true;
    if (typeof IntersectionObserver === "undefined") {
      void loadPage();
      return;
    }
    observer = new IntersectionObserver((entries) => {
      if (entries.some((entry) => entry.isIntersecting)) {
        observer?.disconnect();
        void loadPage();
      }
    }, { rootMargin: "1000px 0px" });
    if (container) observer.observe(container);
  }

  onMount(observe);
  onDestroy(() => {
    requestId += 1;
    observer?.disconnect();
  });
</script>

<figure class="bz-image-page" bind:this={container} data-comic-id={comicId} data-chapter-id={chapterId}>
  {#if src}
    <img {src} alt={`第 ${index + 1} 页`} decoding="async" draggable="false" />
  {:else if loading}
    <div class="page-placeholder" aria-busy="true" aria-label={`正在加载第 ${index + 1} 页`}>
      <span class="spinner" aria-hidden="true"></span>
      <span>正在加载第 {index + 1} 页…</span>
    </div>
  {:else if error}
    <div class="page-placeholder is-error" role="alert">
      <span>第 {index + 1} 页加载失败</span>
      <small>{error}</small>
      <button type="button" class="page-retry" onclick={() => { error = ""; void loadPage(); }}>重试这一页</button>
    </div>
  {:else}
    <div class="page-placeholder">
      <span>第 {index + 1} 页</span>
    </div>
  {/if}
</figure>

<style>
  .bz-image-page {
    display: block;
    width: 100%;
    max-width: 980px;
    margin: 0 auto;
    border-radius: 2px;
    background: var(--v2-color-surface, #121214);
    overflow: hidden;
  }
  .bz-image-page img {
    display: block;
    width: 100%;
    height: auto;
    min-height: 120px;
    background: var(--v2-color-surface-subtle, rgba(240, 237, 230, 0.06));
    user-select: none;
  }
  .page-placeholder {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    min-height: 320px;
    padding: 32px 16px;
    color: var(--v2-color-text-muted);
    font-size: 13px;
    text-align: center;
  }
  .page-placeholder.is-error { color: var(--v2-color-text-secondary); }
  .page-placeholder small { max-width: 52ch; color: var(--v2-color-text-muted); font-size: 11px; line-height: 1.5; overflow-wrap: anywhere; }
  .spinner {
    width: 22px;
    height: 22px;
    border-radius: 999px;
    border: 2px solid color-mix(in srgb, var(--v2-color-text) 16%, transparent);
    border-top-color: var(--v2-color-accent);
    animation: bz-page-spin 700ms linear infinite;
  }
  .page-retry {
    padding: 6px 14px;
    border: 1px solid var(--v2-color-border);
    border-radius: 999px;
    background: var(--v2-color-surface-raised);
    color: var(--v2-color-text);
    font: inherit;
    cursor: pointer;
  }
  .page-retry:hover { border-color: var(--v2-color-accent); }
  @keyframes bz-page-spin { to { transform: rotate(360deg); } }
  @media (prefers-reduced-motion: reduce) { .spinner { animation: none; } }
</style>
