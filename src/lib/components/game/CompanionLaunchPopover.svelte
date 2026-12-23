<script lang="ts">
  import { uiStore } from "../../stores/ui.svelte";
  import {
    DEFAULT_COMPANION_PROFILE,
    detectCompanionTools,
    getGameCompanionProfile,
    setGameCompanionProfile,
    type DetectedCompanionTools,
    type GameCompanionProfile,
    type LocaleLaunchMode,
  } from "../../api/companion";
  import Icon from "../Icon.svelte";
  import { Button, Input, Switch } from "../ui";

  let { gameId }: { gameId: string } = $props();

  let open = $state(false);
  let loading = $state(false);
  let saving = $state(false);
  let loadError = $state("");
  let containerEl = $state<HTMLElement>();

  let detected = $state<DetectedCompanionTools>({
    locale_emulator: null,
    ntleas: null,
    magpie: null,
    luna_translator: null,
  });
  let profile = $state<GameCompanionProfile>({ ...DEFAULT_COMPANION_PROFILE });
  let magpieProfileInput = $state("");
  let extraArgsInput = $state("");

  const localeOptions: { value: LocaleLaunchMode; label: string }[] = [
    { value: "auto_detect", label: "自动检测" },
    { value: "force_jp_le", label: "强制 LE" },
    { value: "force_ntleas", label: "强制 NTLEAS" },
    { value: "direct", label: "直接启动" },
  ];

  const toolBadges = $derived([
    { key: "le", label: "LE", path: detected.locale_emulator },
    { key: "ntleas", label: "NTLEAS", path: detected.ntleas },
    { key: "magpie", label: "Magpie", path: detected.magpie },
    { key: "luna", label: "Luna", path: detected.luna_translator },
  ]);

  function parseExtraArgs(raw: string): string[] {
    return raw
      .split(/\r?\n|\s+/)
      .map((item) => item.trim())
      .filter((item) => item.length > 0);
  }

  async function loadData() {
    loading = true;
    loadError = "";
    try {
      const [tools, saved] = await Promise.all([
        detectCompanionTools(),
        getGameCompanionProfile(gameId),
      ]);
      detected = tools;
      profile = { ...DEFAULT_COMPANION_PROFILE, ...saved };
      magpieProfileInput = saved.magpie_profile ?? "";
      extraArgsInput = (saved.pre_launch_args ?? []).join(" ");
    } catch (e) {
      loadError = String(e);
    } finally {
      loading = false;
    }
  }

  function toggleOpen() {
    open = !open;
    if (open) {
      void loadData();
    }
  }

  function closePopover() {
    open = false;
  }

  async function handleSave() {
    saving = true;
    loadError = "";
    try {
      const payload: GameCompanionProfile = {
        locale_mode: profile.locale_mode,
        magpie_enabled: profile.magpie_enabled,
        magpie_profile: magpieProfileInput.trim() || null,
        luna_translator_enabled: profile.luna_translator_enabled,
        pre_launch_args: parseExtraArgs(extraArgsInput),
        close_companions_on_exit: profile.close_companions_on_exit,
      };
      const saved = await setGameCompanionProfile(gameId, payload);
      profile = { ...DEFAULT_COMPANION_PROFILE, ...saved };
      magpieProfileInput = saved.magpie_profile ?? "";
      extraArgsInput = (saved.pre_launch_args ?? []).join(" ");
      uiStore.notify("已保存伴生工具启动配置", "success");
      open = false;
    } catch (e) {
      loadError = String(e);
      uiStore.notify(`保存伴生工具配置失败：${String(e)}`, "error");
    } finally {
      saving = false;
    }
  }

  function handleWindowClick(event: MouseEvent) {
    if (!open || !containerEl) return;
    if (!containerEl.contains(event.target as Node)) {
      open = false;
    }
  }

  function handleWindowKeydown(event: KeyboardEvent) {
    if (open && event.key === "Escape") {
      event.stopPropagation();
      open = false;
    }
  }
</script>

<svelte:window onclick={handleWindowClick} onkeydown={handleWindowKeydown} />

<div class="companion-anchor" bind:this={containerEl}>
  <button
    type="button"
    class="companion-trigger"
    class:is-open={open}
    aria-haspopup="dialog"
    aria-expanded={open}
    aria-label="伴生工具与启动参数"
    title="伴生工具与启动参数"
    onclick={toggleOpen}
  >
    <Icon name="settings" size={16} />
  </button>

  {#if open}
    <div class="companion-popover" role="dialog" aria-label="伴生工具启动配置">
      <div class="cp-head">
        <div>
          <h3>伴生工具启动配置</h3>
        </div>
        <button type="button" class="cp-close" aria-label="关闭" onclick={closePopover}>
          <Icon name="x" size={14} />
        </button>
      </div>

      <div class="cp-badges" aria-label="已检测伴生工具">
        {#each toolBadges as badge (badge.key)}
          <span
            class="cp-badge"
            class:is-ready={Boolean(badge.path)}
            title={badge.path ?? "未检测到"}
          >
            <i aria-hidden="true"></i>
            {badge.label}
          </span>
        {/each}
      </div>

      {#if loading}
        <p class="cp-status">正在检测伴生工具与读取配置...</p>
      {:else}
        {#if loadError}
          <p class="cp-error" role="alert">{loadError}</p>
        {/if}

        <div class="cp-field">
          <span class="cp-label">转区方式</span>
          <div class="cp-locale-grid" role="radiogroup" aria-label="转区方式">
            {#each localeOptions as option (option.value)}
              <button
                type="button"
                class="cp-pill"
                class:is-active={profile.locale_mode === option.value}
                role="radio"
                aria-checked={profile.locale_mode === option.value}
                onclick={() => (profile.locale_mode = option.value)}
              >
                {option.label}
              </button>
            {/each}
          </div>
        </div>

        <div class="cp-row">
          <div class="cp-row-copy">
            <span class="cp-label">Magpie 超分</span>
            <small>{detected.magpie ? "已检测，启动时自动拉起" : "未检测到 Magpie，启动时将自动跳过"}</small>
          </div>
          <Switch bind:checked={profile.magpie_enabled} />
        </div>

        {#if profile.magpie_enabled}
          <label class="cp-field">
            <span class="cp-label">Magpie Profile（可选）</span>
            <Input
              bind:value={magpieProfileInput}
              placeholder="例如 Anime4K / FSR"
            />
          </label>
        {/if}

        <div class="cp-row">
          <div class="cp-row-copy">
            <span class="cp-label">LunaTranslator 翻译</span>
            <small>{detected.luna_translator ? "已检测，启动时自动拉起" : "未检测到 LunaTranslator，启动时将自动跳过"}</small>
          </div>
          <Switch bind:checked={profile.luna_translator_enabled} />
        </div>

        <div class="cp-row">
          <div class="cp-row-copy">
            <span class="cp-label">退出游戏时自动关闭伴生工具</span>
            <small>监测主进程退出后尝试关闭本次拉起的工具</small>
          </div>
          <Switch bind:checked={profile.close_companions_on_exit} />
        </div>

        <label class="cp-field">
          <span class="cp-label">额外启动参数</span>
          <Input
            bind:value={extraArgsInput}
            placeholder="-windowed -skipintro"
          />
        </label>

        <div class="cp-actions">
          <Button variant="ghost" size="sm" press={closePopover}>取消</Button>
          <Button variant="primary" size="sm" press={handleSave} loading={saving}>保存配置</Button>
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .companion-anchor {
    position: relative;
    display: inline-flex;
    align-items: center;
  }

  .companion-trigger {
    width: 36px;
    height: 36px;
    display: inline-grid;
    place-items: center;
    border-radius: 2px;
    border: 1px solid var(--border);
    background: transparent;
    color: var(--text-secondary);
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
    box-shadow: none;
    cursor: pointer;
    transition:
      color 140ms ease,
      border-color 140ms ease,
      background 140ms ease;
  }

  .companion-trigger:hover,
  .companion-trigger.is-open {
    color: var(--text-primary);
    border-color: var(--border-hover, var(--text-primary));
    background: transparent;
  }

  .companion-trigger:focus-visible {
    outline: 1px solid var(--text-primary);
    outline-offset: 2px;
    box-shadow: none;
  }

  .companion-popover {
    position: absolute;
    left: 0;
    bottom: calc(100% + 10px);
    z-index: 40;
    width: min(352px, calc(100vw - 48px));
    padding: 18px 20px;
    border-radius: 2px;
    border: 1px solid var(--border);
    background: var(--bg-surface, var(--bg-elev, var(--bg-deep)));
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
    box-shadow: none;
    display: flex;
    flex-direction: column;
    gap: 14px;
    color: var(--text-primary);
    font-family: var(--v2-font-body, var(--font-ui));
  }

  .cp-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--border);
  }

  .cp-head h3 {
    margin: 0;
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: 15px;
    font-weight: 500;
    letter-spacing: 0.01em;
    color: var(--text-primary);
  }

  .cp-close {
    width: 28px;
    height: 28px;
    display: grid;
    place-items: center;
    border-radius: 2px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
    transition: color 140ms ease, border-color 140ms ease;
  }

  .cp-close:hover {
    color: var(--text-primary);
    border-color: var(--border);
  }

  .cp-badges {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 16px;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--border);
  }

  .cp-badge {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0;
    border-radius: 0;
    border: 0;
    background: transparent;
    color: var(--text-muted);
    font: 400 11.5px/1.2 var(--v2-font-body, var(--font-ui));
  }

  .cp-badge i {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--text-muted);
    opacity: 0.5;
  }

  .cp-badge.is-ready {
    color: var(--text-primary);
    border: 0;
    background: transparent;
  }

  .cp-badge.is-ready i {
    background: var(--v2-color-success, #86b38f);
    opacity: 1;
  }

  .cp-field {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .cp-label {
    font-size: 12px;
    font-weight: 500;
    color: var(--text-primary);
  }

  .cp-locale-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
  }

  .cp-pill {
    padding: 7px 10px;
    border-radius: 2px;
    border: 1px solid var(--border);
    background: transparent;
    color: var(--text-secondary);
    font-size: 12px;
    font-weight: 450;
    cursor: pointer;
    box-shadow: none;
    transition:
      border-color 140ms ease,
      background 140ms ease,
      color 140ms ease;
  }

  .cp-pill:hover {
    color: var(--text-primary);
    border-color: var(--border-hover, var(--text-primary));
  }

  .cp-pill.is-active {
    border-color: var(--text-primary);
    background: var(--text-primary);
    color: var(--bg-deep);
    font-weight: 500;
  }

  .cp-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 12px;
    padding: 8px 0;
    border-bottom: 1px solid var(--border);
  }

  .cp-row-copy {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .cp-row-copy small {
    font-size: 11px;
    color: var(--text-muted);
    line-height: 1.4;
  }

  .cp-status {
    margin: 4px 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .cp-error {
    margin: 0;
    font-size: 12px;
    color: var(--v2-color-warning, #c9a15a);
  }

  .cp-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--border);
  }

  .cp-actions :global(.ui-button) {
    border-radius: 2px;
    box-shadow: none;
  }

  .cp-actions :global(.ui-button--primary) {
    background: var(--text-primary);
    border-color: var(--text-primary);
    color: var(--bg-deep);
  }

  .cp-actions :global(.ui-button--primary:hover:not(:disabled)) {
    opacity: 0.86;
    background: var(--text-primary);
    border-color: var(--text-primary);
  }

  @media (prefers-reduced-motion: reduce) {
    .companion-trigger,
    .cp-close,
    .cp-pill {
      transition: none;
    }
  }

  :global([data-motion="reduce"]) .companion-trigger,
  :global([data-motion="reduce"]) .cp-close,
  :global([data-motion="reduce"]) .cp-pill {
    transition: none;
  }
</style>
