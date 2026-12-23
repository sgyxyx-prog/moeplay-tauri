<script lang="ts">
  let { current, previous, fading, isCover }: { current: string; previous: string | null; fading: boolean; isCover: boolean } = $props();
</script>

<div class="bp-bg" aria-hidden="true">
  {#if previous}
    <div class="bp-art bp-art-prev bp-bg-layer-prev" class:fade-out={fading} class:is-cover={isCover} style={`--art:url("${previous}")`}></div>
  {/if}
  <div class="bp-art bp-art-current bp-bg-layer-current" class:fade-in={fading} class:is-cover={isCover} style={`--art:url("${current}")`}></div>
</div>
<div class="bp-scrim" aria-hidden="true"></div>

<style>
  .bp-bg {
    position: absolute;
    inset: 0;
    z-index: 0;
    overflow: hidden;
    background: #0B0B0C;
  }

  .bp-art {
    position: absolute;
    inset: -2%;
    background-image: var(--art);
    background-size: cover;
    background-position: center;
    background-repeat: no-repeat;
    filter: saturate(0.88) contrast(1.03) brightness(0.82);
    transform: scale(1.02);
    will-change: opacity, transform;
  }

  .bp-art.is-cover {
    inset: -6%;
    background-position: center 30%;
    filter: blur(18px) saturate(0.76) contrast(1.02) brightness(0.56);
    transform: scale(1.12);
  }

  .bp-art-current.fade-in {
    animation: sceneIn 680ms cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  .bp-art-prev.fade-out {
    animation: sceneOut 680ms cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  @keyframes sceneIn {
    from { opacity: 0; transform: scale(1.04); }
    to { opacity: 1; transform: scale(1.02); }
  }

  @keyframes sceneOut {
    from { opacity: 1; transform: scale(1.02); }
    to { opacity: 0; transform: scale(1.01); }
  }

  .bp-art.is-cover.fade-in { animation-name: sceneCoverIn; }
  .bp-art.is-cover.fade-out { animation-name: sceneCoverOut; }

  @keyframes sceneCoverIn {
    from { opacity: 0; transform: scale(1.15); }
    to { opacity: 1; transform: scale(1.12); }
  }

  @keyframes sceneCoverOut {
    from { opacity: 1; transform: scale(1.12); }
    to { opacity: 0; transform: scale(1.1); }
  }

  .bp-scrim {
    position: absolute;
    inset: 0;
    z-index: 1;
    pointer-events: none;
    background:
      radial-gradient(ellipse 74% 70% at 62% 40%, transparent 0%, rgba(10, 10, 12, 0.24) 56%, rgba(10, 10, 12, 0.75) 100%),
      linear-gradient(90deg, rgba(10, 10, 12, 0.84) 0%, rgba(10, 10, 12, 0.56) 28%, rgba(10, 10, 12, 0.14) 54%, transparent 78%),
      linear-gradient(180deg, rgba(10, 10, 12, 0.44) 0%, transparent 20%, transparent 62%, rgba(10, 10, 12, 0.84) 100%);
  }

  @media (max-width: 1180px) {
    .bp-art { background-position: 58% center; }
    .bp-scrim {
      background:
        radial-gradient(ellipse 78% 72% at 60% 42%, transparent 0%, rgba(10, 10, 12, 0.28) 58%, rgba(10, 10, 12, 0.75) 100%),
        linear-gradient(90deg, rgba(10, 10, 12, 0.88) 0%, rgba(10, 10, 12, 0.52) 38%, rgba(10, 10, 12, 0.14) 72%),
        linear-gradient(180deg, rgba(10, 10, 12, 0.46) 0%, transparent 22%, transparent 56%, rgba(10, 10, 12, 0.86) 100%);
    }
  }

  :global([data-gfx-tier="low"]) .bp-art.is-cover {
    filter: saturate(0.76) contrast(1.02) brightness(0.5);
  }

  @media (prefers-reduced-motion: reduce) {
    .bp-art-current.fade-in,
    .bp-art-prev.fade-out { animation: none; }
  }

  :global([data-motion="reduce"]) .bp-art-current.fade-in,
  :global([data-motion="reduce"]) .bp-art-prev.fade-out { animation: none; }
</style>
