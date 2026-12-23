<script lang="ts">
  import Icon from "./Icon.svelte";

  let {
    active = false,
    view = "home",
    controllerActive = false,
    onToggle,
  }: {
    active?: boolean;
    view?: string;
    controllerActive?: boolean;
    onToggle?: () => void;
  } = $props();
</script>

<button
  type="button"
  class="workspace-focus-toggle"
  class:active
  class:controller-active={controllerActive}
  aria-pressed={active}
  aria-label={active ? "退出专注模式并恢复全部界面控件" : "进入专注模式并临时隐藏辅助控件"}
  title={active ? "退出专注模式（View）" : "进入专注模式（View）"}
  data-state={active ? "focus" : "standard"}
  data-gamepad-label={active ? "退出专注模式" : "进入专注模式"}
  data-gamepad-activate={active ? "退出专注" : "进入专注"}
  data-gamepad-skip="true"
  data-workspace-focus-toggle
  data-view={view}
  onclick={onToggle}
>
  <Icon name={active ? "maximize" : "shrink"} size={13} />
  <span class="workspace-focus-toggle__label">{active ? "退出专注" : "专注模式"}</span>
  <span class="workspace-focus-toggle__short" aria-hidden="true">{active ? "退出" : "专注"}</span>
  {#if controllerActive}<kbd>VIEW</kbd>{/if}
</button>

<style>
  .workspace-focus-toggle {
    position: fixed;
    right: max(28px, env(safe-area-inset-right));
    bottom: calc(16px + env(safe-area-inset-bottom));
    z-index: 144;
    min-width: auto;
    height: auto;
    min-height: 24px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.35rem;
    padding: 4px 2px;
    border: 0;
    border-radius: 0;
    background: transparent;
    color: var(--text-primary);
    opacity: 0.52;
    font: 400 11px/1 var(--v2-font-body, var(--font-ui, system-ui));
    letter-spacing: 0.06em;
    cursor: pointer;
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
    box-shadow: none;
    transition: opacity 160ms ease;
  }
  .workspace-focus-toggle__label {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border: 0;
  }
  .workspace-focus-toggle__short {
    font-size: 11px;
    font-weight: 400;
    letter-spacing: 0.06em;
  }
  .workspace-focus-toggle:hover,
  .workspace-focus-toggle:focus-visible,
  .workspace-focus-toggle.active {
    color: var(--text-primary);
    opacity: 1;
    border: 0;
    background: transparent;
    outline: none;
  }
  .workspace-focus-toggle:focus-visible,
  .workspace-focus-toggle.active {
    text-decoration: underline;
    text-underline-offset: 4px;
    text-decoration-thickness: 1px;
  }
  .workspace-focus-toggle kbd { display: none; }
  .workspace-focus-toggle.controller-active { bottom: calc(3.25rem + env(safe-area-inset-bottom)); }
  @media (max-width:640px) {
    .workspace-focus-toggle {
      right: max(16px, env(safe-area-inset-right));
      bottom: calc(3.75rem + env(safe-area-inset-bottom));
    }
    .workspace-focus-toggle.controller-active { bottom: calc(5.5rem + env(safe-area-inset-bottom)); }
  }
  @media (max-height:560px) and (min-width:641px) {
    .workspace-focus-toggle { right: 20px; bottom: 14px; }
    .workspace-focus-toggle.controller-active { bottom: 3rem; }
  }
  @media (prefers-reduced-motion: reduce) {
    .workspace-focus-toggle { transition: none; }
  }
  :global([data-motion="reduce"]) .workspace-focus-toggle { transition: none; }
</style>
