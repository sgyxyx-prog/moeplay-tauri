<script lang="ts">
  import Icon from "../Icon.svelte";
  import { breezeImage, type BreezeRecord } from "../../api/breeze";

  let {
    uuid,
    src = "",
    extern = {},
    alt = "漫画封面",
    className = "",
  }: {
    uuid: string;
    src?: string;
    extern?: BreezeRecord;
    alt?: string;
    className?: string;
  } = $props();

  type CoverState = "none" | "primary" | "loading" | "fallback" | "error";
  let coverState = $state<CoverState>("none");
  let dataUrl = $state("");
  let requestId = 0;
  let fallbackRequested = false;

  // 换源或换漫画时重置；如果远端封面防盗链失败，再用插件自己的 fetchImageBytes 重试一次。
  $effect(() => {
    const currentUuid = uuid;
    const currentSrc = src;
    const currentExtern = extern;
    requestId += 1;
    fallbackRequested = false;
    dataUrl = "";
    coverState = currentSrc ? "primary" : "none";
    void currentUuid;
    void currentExtern;
  });

  async function fallback() {
    if (coverState !== "primary" || fallbackRequested || !src) {
      if (coverState === "primary" || coverState === "fallback") coverState = "error";
      return;
    }
    fallbackRequested = true;
    const current = requestId;
    coverState = "loading";
    try {
      const result = await breezeImage(uuid, src, extern);
      if (current !== requestId) return;
      dataUrl = result;
      coverState = "fallback";
    } catch {
      if (current === requestId) coverState = "error";
    }
  }
</script>

<div class="bz-cover {className}" class:is-empty={coverState === "none" || coverState === "error"}>
  {#if coverState === "fallback" && dataUrl}
    <img src={dataUrl} {alt} onerror={() => (coverState = "error")} />
  {:else if coverState === "primary"}
    <img src={src} {alt} loading="lazy" referrerpolicy="no-referrer" onerror={() => void fallback()} />
  {:else if coverState === "loading"}
    <span class="cover-loading" aria-label="正在通过漫画源代码加载封面"><span class="spinner"></span></span>
  {:else if coverState === "error"}
    <span class="cover-placeholder" title="封面加载失败"><Icon name="image" size={24} /><span>封面不可用</span></span>
  {:else}
    <span class="cover-placeholder" aria-hidden="true"><Icon name="book" size={24} /></span>
  {/if}
</div>

<style>
  .bz-cover {
    position: relative;
    display: grid;
    place-items: center;
    overflow: hidden;
    width: 100%;
    height: 100%;
    background: linear-gradient(145deg, color-mix(in srgb, var(--v2-color-accent) 12%, var(--v2-color-surface-raised)), var(--v2-color-surface));
    color: var(--v2-color-text-muted);
  }
  .bz-cover img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition: transform 300ms ease;
  }
  .cover-placeholder {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 8px;
    color: var(--v2-color-text-muted);
    font-size: 11px;
    text-align: center;
  }
  .cover-loading { display: flex; align-items: center; justify-content: center; }
  .spinner {
    width: 18px;
    height: 18px;
    border-radius: 999px;
    border: 2px solid color-mix(in srgb, var(--v2-color-text) 18%, transparent);
    border-top-color: var(--v2-color-accent);
    animation: bz-cover-spin 700ms linear infinite;
  }
  @keyframes bz-cover-spin { to { transform: rotate(360deg); } }
  @media (prefers-reduced-motion: reduce) {
    .spinner { animation: none; }
    .bz-cover img { transition: none; }
  }
</style>
