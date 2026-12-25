<script lang="ts">
  import { check } from "@tauri-apps/plugin-updater";
  import { relaunch } from "@tauri-apps/plugin-process";
  import { getVersion } from "@tauri-apps/api/app";
  import { settingsStore } from "../stores/settings.svelte";
  import Icon from "./Icon.svelte";

  const DOWNLOAD_SITE_URL = "https://moeplay.sgy0719.top:8443/";

  let {
    open = $bindable(false),
    onSnooze,
  }: {
    open: boolean;
    onSnooze?: (version: string) => void;
  } = $props();

  type UpdateState = "idle" | "checking" | "available" | "not-available" | "downloading" | "ready" | "error";

  let dialogState = $state<UpdateState>("idle");
  let currentVersion = $state("");
  let updateVersion = $state("");
  let updateNotes = $state("");
  let downloadProgress = $state(0);
  let downloadTotal = $state(0);
  let errorMsg = $state("");
  let updateInfo = $state<Awaited<ReturnType<typeof check>> | null>(null);

  $effect(() => {
    if (open && dialogState === "idle") {
      void loadCurrentVersion();
      void doCheck();
    }
  });

  async function loadCurrentVersion() {
    if (currentVersion) return;
    try {
      currentVersion = await getVersion();
    } catch {
      currentVersion = "";
    }
  }

  function resolveProxyOption(): string | undefined {
    const raw = settingsStore.settings.scraper_proxy?.trim();
    if (!raw) return undefined;
    try {
      const parsed = new URL(raw);
      if (parsed.protocol === "http:" || parsed.protocol === "https:" || parsed.protocol === "socks5:") {
        return raw;
      }
    } catch {
      // Ignore malformed proxy string so updater can still connect directly.
    }
    return undefined;
  }

  async function doCheck() {
    dialogState = "checking";
    errorMsg = "";
    try {
      const proxy = resolveProxyOption();
      const update = await check({
        timeout: 25_000,
        ...(proxy ? { proxy } : {}),
      });
      if (update) {
        updateInfo = update;
        updateVersion = update.version;
        updateNotes = update.body || "包含最新功能优化与问题修复。";
        dialogState = "available";
      } else {
        updateInfo = null;
        dialogState = "not-available";
      }
    } catch (e) {
      errorMsg = String(e);
      dialogState = "error";
    }
  }

  async function doDownload() {
    if (!updateInfo) return;
    dialogState = "downloading";
    downloadProgress = 0;
    downloadTotal = 0;

    try {
      await updateInfo.downloadAndInstall((event) => {
        switch (event.event) {
          case "Started":
            if (event.data.contentLength) {
              downloadTotal = event.data.contentLength;
            }
            break;
          case "Progress":
            downloadProgress += event.data.chunkLength;
            break;
          case "Finished":
            dialogState = "ready";
            break;
        }
      });
      if (dialogState === "downloading") {
        dialogState = "ready";
      }
    } catch (e) {
      errorMsg = String(e);
      dialogState = "error";
    }
  }

  async function doRelaunch() {
    try {
      await relaunch();
    } catch (e) {
      errorMsg = String(e);
      dialogState = "error";
    }
  }

  function snoozeAndClose() {
    if (updateVersion) onSnooze?.(updateVersion);
    close();
  }

  function openDownloadSite() {
    window.open(DOWNLOAD_SITE_URL, "_blank", "noopener,noreferrer");
  }

  function close() {
    open = false;
    dialogState = "idle";
    errorMsg = "";
  }

  const progressPercent = $derived(
    downloadTotal > 0 ? Math.min(100, Math.round((downloadProgress / downloadTotal) * 100)) : 0,
  );
  const progressLabel = $derived(
    downloadTotal > 0
      ? `${(downloadProgress / 1024 / 1024).toFixed(1)} / ${(downloadTotal / 1024 / 1024).toFixed(1)} MB`
      : `${(downloadProgress / 1024 / 1024).toFixed(1)} MB`,
  );
</script>

{#if open}
  <!-- svelte-ignore a11y_no_static_element_interactions a11y_click_events_have_key_events -->
  <div class="update-backdrop" role="none" onclick={close}></div>
  <div class="update-dialog" role="dialog" aria-modal="true" aria-label="应用更新">
    <div class="update-header">
      <span class="update-header-icon"><Icon name="download" size={18} /></span>
      <div class="update-header-copy">
        <span class="update-title">应用更新</span>
        {#if currentVersion}
          <span class="update-current">当前 v{currentVersion}</span>
        {/if}
      </div>
      <button class="update-close" type="button" aria-label="关闭更新窗口" onclick={close}>
        <Icon name="x" size={16} />
      </button>
    </div>

    <div class="update-body">
      {#if dialogState === "checking"}
        <div class="update-state">
          <div class="update-spinner"></div>
          <span class="state-title">正在检查最新版本…</span>
          <small>优先连接国内高速更新源，自动回退 GitHub Release</small>
        </div>

      {:else if dialogState === "not-available"}
        <div class="update-state">
          <span class="state-badge ok"><Icon name="check" size={26} /></span>
          <span class="state-title">已是最新版本</span>
          <small>{currentVersion ? `当前 v${currentVersion} 无需更新` : "当前版本无需更新"}</small>
        </div>

      {:else if dialogState === "available"}
        <div class="update-state">
          <span class="state-badge gold"><Icon name="download" size={26} /></span>
          <span class="state-title">发现新版本 v{updateVersion}</span>
          {#if currentVersion}
            <span class="version-diff">v{currentVersion} → v{updateVersion}</span>
          {/if}
          <div class="update-notes">{updateNotes}</div>
          <div class="update-actions">
            <button class="update-btn primary" type="button" onclick={doDownload}>
              <Icon name="download" size={16} /> 下载并安装
            </button>
            <button class="update-btn" type="button" onclick={snoozeAndClose}>
              稍后提醒
            </button>
          </div>
        </div>

      {:else if dialogState === "downloading"}
        <div class="update-state">
          <div class="update-spinner"></div>
          <span class="state-title">正在下载并校验签名…</span>
          <div class="download-progress">
            <div class="progress-bar">
              <div class="progress-fill" style="width: {progressPercent}%"></div>
            </div>
            <span class="progress-text">{progressLabel} ({progressPercent}%)</span>
          </div>
        </div>

      {:else if dialogState === "ready"}
        <div class="update-state">
          <span class="state-badge ok"><Icon name="check" size={26} /></span>
          <span class="state-title">更新包已准备就绪</span>
          <small>点击立即重启以应用 v{updateVersion || "最新"} 更新</small>
          <button class="update-btn primary" type="button" onclick={doRelaunch}>
            <Icon name="refresh" size={16} /> 立即重启
          </button>
        </div>

      {:else if dialogState === "error"}
        <div class="update-state">
          <span class="state-badge err"><Icon name="x" size={26} /></span>
          <span class="state-title">更新检查失败</span>
          <small class="error-detail">{errorMsg}</small>
          <div class="update-actions">
            <button class="update-btn primary" type="button" onclick={doCheck}>重试</button>
            <button class="update-btn" type="button" onclick={openDownloadSite}>
              <Icon name="externalLink" size={14} /> 前往下载页手动更新
            </button>
          </div>
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  .update-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(5, 6, 9, 0.72);
    backdrop-filter: blur(10px);
    z-index: 500;
    animation: fade-in 0.18s ease;
  }
  .update-dialog {
    position: fixed;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    width: min(460px, 92vw);
    background: linear-gradient(160deg, #14161c 0%, #0d0e13 100%);
    border: 1px solid rgba(216, 191, 140, 0.24);
    border-radius: 16px;
    z-index: 501;
    overflow: hidden;
    animation: fade-in 0.18s ease;
    box-shadow: 0 28px 80px rgba(0, 0, 0, 0.72);
    color: #f4efe6;
  }
  .update-header {
    display: flex;
    align-items: center;
    gap: 11px;
    padding: 15px 18px;
    border-bottom: 1px solid rgba(244, 239, 230, 0.08);
    background: rgba(255, 255, 255, 0.02);
  }
  .update-header-icon {
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    border-radius: 9px;
    border: 1px solid rgba(216, 191, 140, 0.3);
    background: rgba(216, 191, 140, 0.1);
    color: #e6cfa1;
  }
  .update-header-copy {
    flex: 1;
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
  }
  .update-title {
    font-size: 15px;
    font-weight: 660;
    color: #f7f3eb;
  }
  .update-current {
    font-family: var(--font-mono, monospace);
    font-size: 11px;
    color: rgba(244, 239, 230, 0.48);
  }
  .update-close {
    width: 30px;
    height: 30px;
    border: 1px solid rgba(244, 239, 230, 0.12);
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.04);
    color: rgba(244, 239, 230, 0.72);
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .update-close:hover {
    background: rgba(255, 255, 255, 0.1);
    color: #fff;
  }
  .update-body {
    padding: 24px 20px;
  }
  .update-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    text-align: center;
    color: rgba(244, 239, 230, 0.62);
    font-size: 13px;
  }
  .state-badge {
    width: 54px;
    height: 54px;
    border-radius: 15px;
    display: grid;
    place-items: center;
  }
  .state-badge.gold {
    background: rgba(216, 191, 140, 0.14);
    border: 1px solid rgba(216, 191, 140, 0.36);
    color: #e6cfa1;
  }
  .state-badge.ok {
    background: rgba(74, 201, 148, 0.14);
    border: 1px solid rgba(74, 201, 148, 0.36);
    color: #7ee3b8;
  }
  .state-badge.err {
    background: rgba(235, 97, 118, 0.14);
    border: 1px solid rgba(235, 97, 118, 0.36);
    color: #f495a3;
  }
  .state-title {
    font-size: 17px;
    font-weight: 680;
    color: #f7f3eb;
  }
  .version-diff {
    padding: 3px 10px;
    border-radius: 999px;
    background: rgba(216, 191, 140, 0.12);
    border: 1px solid rgba(216, 191, 140, 0.28);
    color: #e6cfa1;
    font-family: var(--font-mono, monospace);
    font-size: 12px;
  }
  .update-notes {
    width: 100%;
    max-height: 140px;
    overflow-y: auto;
    padding: 12px;
    box-sizing: border-box;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.03);
    border: 1px solid rgba(244, 239, 230, 0.08);
    font-size: 12px;
    line-height: 1.65;
    color: rgba(244, 239, 230, 0.8);
    text-align: left;
    white-space: pre-wrap;
  }
  .error-detail {
    max-width: 100%;
    word-break: break-word;
    color: rgba(244, 179, 189, 0.88);
    line-height: 1.5;
  }
  .update-actions {
    display: flex;
    align-items: center;
    justify-content: center;
    flex-wrap: wrap;
    gap: 10px;
    margin-top: 4px;
  }
  .update-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 38px;
    padding: 8px 18px;
    border: 1px solid rgba(244, 239, 230, 0.16);
    border-radius: 9px;
    background: rgba(255, 255, 255, 0.04);
    color: #f4efe6;
    font-size: 13px;
    font-weight: 600;
    cursor: pointer;
    transition: border-color 150ms ease, background 150ms ease;
  }
  .update-btn:hover {
    border-color: rgba(216, 191, 140, 0.5);
    background: rgba(255, 255, 255, 0.08);
  }
  .update-btn.primary {
    border-color: #f5ebd5;
    background: linear-gradient(135deg, #efe2c6 0%, #d5b880 100%);
    color: #14110b;
    font-weight: 700;
  }
  .update-btn.primary:hover {
    background: linear-gradient(135deg, #f7edd7 0%, #e0c590 100%);
  }
  .update-spinner {
    width: 30px;
    height: 30px;
    border: 3px solid rgba(244, 239, 230, 0.1);
    border-top-color: #e6cfa1;
    border-radius: 50%;
    animation: spin 0.7s linear infinite;
  }
  .download-progress {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  .progress-bar {
    width: 100%;
    height: 6px;
    border-radius: 999px;
    background: rgba(244, 239, 230, 0.1);
    overflow: hidden;
  }
  .progress-fill {
    height: 100%;
    border-radius: 999px;
    background: linear-gradient(90deg, #d5b880, #f3e4c3);
    transition: width 0.2s ease;
  }
  .progress-text {
    font-size: 11px;
    color: rgba(244, 239, 230, 0.58);
    font-family: var(--font-mono, monospace);
  }
  @keyframes spin { to { transform: rotate(360deg); } }
  @keyframes fade-in { from { opacity: 0; } to { opacity: 1; } }

  @media (prefers-reduced-motion: reduce) {
    .update-backdrop, .update-dialog, .update-spinner { animation: none; }
    .progress-fill { transition: none; }
  }
  :global([data-motion="reduce"]) .update-backdrop,
  :global([data-motion="reduce"]) .update-dialog,
  :global([data-motion="reduce"]) .update-spinner { animation: none; }
  :global([data-motion="reduce"]) .progress-fill { transition: none; }
</style>
