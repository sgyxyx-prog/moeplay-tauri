<script lang="ts">
  import Icon from "../../components/Icon.svelte";
  type Kind = "game" | "anime" | "comic" | "novel" | "book" | "album";
  let { title, kind }: { title: string; kind: Kind } = $props();
  const labels: Record<Kind, string> = { game: "游戏", anime: "番剧", comic: "漫画", novel: "小说", book: "书籍", album: "专题" };
  const icons: Record<Kind, string> = { game: "gamepad", anime: "film", comic: "image", novel: "book", book: "book", album: "collection" };

  function hashTitle(value: string): number {
    let hash = 0;
    for (let i = 0; i < value.length; i += 1) {
      hash = ((hash << 5) - hash + value.charCodeAt(i)) | 0;
    }
    return Math.abs(hash);
  }

  const tone = $derived(hashTitle(`${kind}:${title}`) % 6);
  const monogram = $derived(Array.from(title.trim())[0]?.toUpperCase() || labels[kind][0]);
</script>

<span class="work-fallback" data-kind={kind} data-tone={tone} title={title} aria-hidden="true">
  <span class="fallback-frame"></span>
  <span class="fallback-glow"></span>
  <span class="fallback-top">
    <span class="fallback-label">{labels[kind]}</span>
    <span class="fallback-badge-icon"><Icon name={icons[kind]} size={15} stroke={1.4} /></span>
  </span>
  <span class="fallback-monogram">{monogram}</span>
  <span class="fallback-foot">
    <span class="fallback-line"></span>
    <span class="fallback-code">ARCHIVE</span>
  </span>
</span>

<style>
  .work-fallback {
    position: relative;
    isolation: isolate;
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    justify-content: space-between;
    box-sizing: border-box;
    overflow: hidden;
    padding: 12%;
    color: #f4efe6;
    text-align: left;
    background: linear-gradient(152deg, #17151c 0%, #26202e 54%, #121016 100%);
  }
  .work-fallback[data-tone="0"] { background: linear-gradient(152deg, #161822 0%, #242b3d 54%, #111218 100%); --wf-accent: #d8bf8c; }
  .work-fallback[data-tone="1"] { background: linear-gradient(152deg, #1e1418 0%, #38212b 54%, #130e11 100%); --wf-accent: #e5b8a4; }
  .work-fallback[data-tone="2"] { background: linear-gradient(152deg, #111c1e 0%, #1d3438 54%, #0d1315 100%); --wf-accent: #9fd4cc; }
  .work-fallback[data-tone="3"] { background: linear-gradient(152deg, #1d1913 0%, #352b1e 54%, #13110d 100%); --wf-accent: #e6cb93; }
  .work-fallback[data-tone="4"] { background: linear-gradient(152deg, #1a1624 0%, #2d2440 54%, #110f17 100%); --wf-accent: #cbb7f0; }
  .work-fallback[data-tone="5"] { background: linear-gradient(152deg, #141c17 0%, #223228 54%, #0e1310 100%); --wf-accent: #b7d7b8; }

  .fallback-frame {
    position: absolute;
    inset: 9px;
    border: 1px solid rgba(244, 239, 230, 0.11);
    border-radius: 6px;
    pointer-events: none;
  }
  .fallback-glow {
    position: absolute;
    inset: -20% -20% auto auto;
    width: 78%;
    aspect-ratio: 1;
    border-radius: 50%;
    background: radial-gradient(circle, color-mix(in srgb, var(--wf-accent, #d8bf8c) 26%, transparent), transparent 68%);
    pointer-events: none;
    z-index: -1;
  }
  .fallback-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    z-index: 1;
  }
  .fallback-label {
    font-size: clamp(10px, 0.8vw, 12px);
    font-weight: 700;
    letter-spacing: 0.18em;
    color: var(--wf-accent, #d8bf8c);
  }
  .fallback-badge-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: rgba(244, 239, 230, 0.56);
  }
  .fallback-monogram {
    align-self: center;
    z-index: 1;
    font-family: "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif;
    font-size: clamp(46px, 5vw, 76px);
    font-weight: 500;
    line-height: 1;
    color: rgba(244, 239, 230, 0.84);
    text-shadow: 0 12px 28px rgba(0, 0, 0, 0.52);
    letter-spacing: -0.04em;
  }
  .fallback-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    z-index: 1;
  }
  .fallback-line {
    flex: 1;
    max-width: 34%;
    height: 2px;
    background: linear-gradient(90deg, var(--wf-accent, #d8bf8c), transparent);
    border-radius: 2px;
  }
  .fallback-code {
    font-family: var(--font-mono, monospace);
    font-size: 9px;
    letter-spacing: 0.2em;
    color: rgba(244, 239, 230, 0.36);
  }
</style>
