<script lang="ts">
  import Icon from "../../components/Icon.svelte";
  type Kind = "game" | "anime" | "comic" | "novel" | "book" | "album";
  let { title, kind }: { title: string; kind: Kind } = $props();
  const labels: Record<Kind, string> = { game: "游戏", anime: "番剧", comic: "漫画", novel: "小说", book: "书籍", album: "专题" };
  const icons: Record<Kind, string> = { game: "gamepad", anime: "film", comic: "image", novel: "book", book: "book", album: "collection" };

  function fnvHash(value: string): number {
    let hash = 2166136261;
    for (let i = 0; i < value.length; i += 1) {
      hash ^= value.charCodeAt(i);
      hash = Math.imul(hash, 16777619);
    }
    return hash >>> 0;
  }

  const tone = $derived(fnvHash(title.trim() || kind) % 6);
  const monogram = $derived(Array.from(title.trim())[0]?.toUpperCase() || labels[kind][0]);
  const editionCode = $derived(`NO.${String((fnvHash(title) % 89) + 10)}`);
</script>

<span class="work-fallback" data-kind={kind} data-tone={tone} title={title} aria-hidden="true">
  <span class="fallback-sheen"></span>
  <span class="fallback-glow"></span>
  <span class="fallback-frame"></span>
  <span class="fallback-top">
    <span class="fallback-label">{labels[kind]}</span>
    <span class="fallback-badge-icon"><Icon name={icons[kind]} size={13} stroke={1.5} /></span>
  </span>
  <span class="fallback-monogram">{monogram}</span>
  <span class="fallback-foot">
    <span class="fallback-line"></span>
    <span class="fallback-code">{editionCode}</span>
  </span>
</span>

<style>
  .work-fallback {
    position: relative;
    isolation: isolate;
    container-type: size;
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    justify-content: space-between;
    box-sizing: border-box;
    overflow: hidden;
    padding: 14px 14px 28%;
    color: #f7f3eb;
    text-align: left;
    background: linear-gradient(155deg, #101b36 0%, #1e3566 52%, #0a0f1d 100%);
    --wf-accent: #8cb8ff;
  }
  .work-fallback[data-tone="0"] { background: linear-gradient(155deg, #101c38 0%, #1f396d 52%, #0a1020 100%); --wf-accent: #8cb8ff; }
  .work-fallback[data-tone="1"] { background: linear-gradient(155deg, #2d101c 0%, #581e36 52%, #13080d 100%); --wf-accent: #ff9eb5; }
  .work-fallback[data-tone="2"] { background: linear-gradient(155deg, #0c2622 0%, #174942 52%, #081311 100%); --wf-accent: #7ee3cc; }
  .work-fallback[data-tone="3"] { background: linear-gradient(155deg, #2c1d0d 0%, #573a18 52%, #130d07 100%); --wf-accent: #f2ca7e; }
  .work-fallback[data-tone="4"] { background: linear-gradient(155deg, #211538 0%, #40276e 52%, #0e0919 100%); --wf-accent: #cab0ff; }
  .work-fallback[data-tone="5"] { background: linear-gradient(155deg, #2e1812 0%, #592e22 52%, #140b09 100%); --wf-accent: #f5ab8a; }

  .fallback-sheen {
    position: absolute;
    inset: 0;
    background: linear-gradient(132deg, rgba(255, 255, 255, 0.14) 0%, transparent 44%, rgba(0, 0, 0, 0.36) 100%);
    pointer-events: none;
    z-index: -1;
  }
  .fallback-glow {
    position: absolute;
    inset: -18% -18% auto auto;
    width: 82%;
    aspect-ratio: 1;
    border-radius: 50%;
    background: radial-gradient(circle, color-mix(in srgb, var(--wf-accent) 38%, transparent), transparent 66%);
    pointer-events: none;
    z-index: -1;
  }
  .fallback-frame {
    position: absolute;
    inset: 8px;
    border: 1px solid color-mix(in srgb, var(--wf-accent) 26%, rgba(255, 255, 255, 0.14));
    border-radius: 7px;
    pointer-events: none;
  }
  .fallback-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    z-index: 1;
  }
  .fallback-label {
    font-size: clamp(10px, 0.78vw, 11px);
    font-weight: 700;
    letter-spacing: 0.2em;
    color: var(--wf-accent);
  }
  .fallback-badge-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 22px;
    border-radius: 6px;
    background: rgba(0, 0, 0, 0.28);
    border: 1px solid rgba(255, 255, 255, 0.12);
    color: rgba(247, 243, 235, 0.8);
  }
  .fallback-monogram {
    align-self: center;
    z-index: 1;
    font-family: "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif;
    font-size: clamp(28px, 34cqh, 76px);
    font-weight: 500;
    line-height: 1;
    color: rgba(255, 252, 245, 0.94);
    text-shadow: 0 14px 32px rgba(0, 0, 0, 0.58);
    letter-spacing: -0.04em;
  }
  .fallback-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    z-index: 1;
    opacity: 0.72;
  }
  .fallback-line {
    flex: 1;
    max-width: 34%;
    height: 1.5px;
    background: linear-gradient(90deg, var(--wf-accent), transparent);
    border-radius: 2px;
  }
  .fallback-code {
    font-family: var(--font-mono, monospace);
    font-size: 9px;
    font-weight: 600;
    letter-spacing: 0.18em;
    color: rgba(255, 250, 240, 0.48);
  }

  @container (max-height: 190px) {
    .work-fallback { padding: 12px 12px 34%; }
    .fallback-frame { inset: 6px; }
    .fallback-foot { display: none; }
    .fallback-monogram { font-size: clamp(28px, 34cqh, 52px); }
  }
  @container (max-width: 90px) {
    .work-fallback { padding: 6px; justify-content: center; }
    .fallback-top, .fallback-foot, .fallback-frame { display: none; }
    .fallback-monogram { font-size: clamp(22px, 44cqh, 34px); }
  }
</style>
