<script lang="ts">
  type Kind = "game" | "anime" | "comic" | "novel" | "book" | "album";
  let { title, kind }: { title: string; kind: Kind } = $props();
  const labels: Record<Kind, string> = { game: "游戏", anime: "番剧", comic: "漫画", novel: "小说", book: "书籍", album: "专题" };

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
</script>

<span class="work-fallback" data-kind={kind} data-tone={tone} title={title} aria-hidden="true">
  <span class="spine-rule"></span>
  <span class="fallback-label">{labels[kind]}</span>
  <span class="fallback-monogram">{monogram}</span>
  <span class="fallback-title-mark">{title}</span>
</span>

<style>
  /* Japanese Bunkobon / Criterion physical-edition matte ink cover — zero neon gradients or AI gloss. */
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
    padding: 14px 16px 16px 20px;
    color: #f0eee9;
    text-align: left;
    background: #1b1c20;
    --wf-spine: rgba(255, 255, 255, 0.22);
    --wf-ink: rgba(240, 238, 233, 0.88);
  }
  .work-fallback[data-tone="0"] { background: #191d24; --wf-spine: #5b78a8; }
  .work-fallback[data-tone="1"] { background: #23181b; --wf-spine: #a85568; }
  .work-fallback[data-tone="2"] { background: #16201e; --wf-spine: #4e8c7f; }
  .work-fallback[data-tone="3"] { background: #211d18; --wf-spine: #a88959; }
  .work-fallback[data-tone="4"] { background: #1d1a24; --wf-spine: #7f6aa8; }
  .work-fallback[data-tone="5"] { background: #221b18; --wf-spine: #a86c54; }

  .spine-rule {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    width: 4px;
    background: var(--wf-spine);
    opacity: 0.85;
  }
  .fallback-label {
    font-size: 11px;
    font-weight: 500;
    letter-spacing: 0.12em;
    color: rgba(240, 238, 233, 0.46);
  }
  .fallback-monogram {
    align-self: center;
    font-family: "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif;
    font-size: clamp(28px, 34cqh, 76px);
    font-weight: 500;
    line-height: 1;
    color: var(--wf-ink);
    letter-spacing: -0.02em;
  }
  .fallback-title-mark {
    font-size: 11px;
    color: rgba(240, 238, 233, 0.34);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    padding-top: 8px;
    border-top: 1px solid rgba(255, 255, 255, 0.08);
  }

  @container (max-height: 185px) {
    .work-fallback { padding: 11px 14px 12px 18px; }
    .fallback-title-mark { display: none; }
    .fallback-monogram {
      flex: 1;
      display: grid;
      place-items: center;
      font-size: clamp(28px, 38cqh, 52px);
    }
  }
  @container (max-width: 90px) {
    .work-fallback { padding: 4px; justify-content: center; }
    .spine-rule, .fallback-label, .fallback-title-mark { display: none; }
    .fallback-monogram { font-size: clamp(20px, 46cqh, 30px); }
  }
</style>
