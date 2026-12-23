<script lang="ts">
  import {
    flushAccountSyncQueue,
    pullAccountSyncStatuses,
    verifyAccountSyncCredentials,
    type AccountSyncProvider,
    type ProviderQueueStatus,
  } from "../../api/accountSync";
  import { uiStore } from "../../stores/ui.svelte";
  import Button from "../ui/Button.svelte";
  import Icon from "../Icon.svelte";

  const PROVIDER_META: { id: AccountSyncProvider; label: string; scope: string }[] = [
    { id: "bangumi", label: "Bangumi 游戏", scope: "subject_type = 4" },
    { id: "vndb", label: "VNDB 列表", scope: "Kana API v2 ulist" },
  ];

  let providerStates = $state<Record<AccountSyncProvider, ProviderQueueStatus>>({
    bangumi: {
      provider: "bangumi",
      pending_count: 0,
      auth_invalid: false,
      last_error: null,
      last_verified_at: null,
      username: null,
    },
    vndb: {
      provider: "vndb",
      pending_count: 0,
      auth_invalid: false,
      last_error: null,
      last_verified_at: null,
      username: null,
    },
  });

  let verifying = $state<AccountSyncProvider | null>(null);
  let pulling = $state(false);
  let flushing = $state(false);
  let statusMessage = $state("");
  let statusTone = $state<"neutral" | "success" | "warning" | "danger">("neutral");

  const totalPending = $derived(
    providerStates.bangumi.pending_count + providerStates.vndb.pending_count,
  );
  const anyAuthInvalid = $derived(
    providerStates.bangumi.auth_invalid || providerStates.vndb.auth_invalid,
  );

  function applyProviderStatuses(list: ProviderQueueStatus[]) {
    for (const item of list) {
      if (item.provider === "bangumi" || item.provider === "vndb") {
        providerStates[item.provider] = item;
      }
    }
  }

  async function handleVerify(provider: AccountSyncProvider) {
    verifying = provider;
    statusMessage = "";
    try {
      const profile = await verifyAccountSyncCredentials(provider);
      providerStates[provider] = {
        ...providerStates[provider],
        username: profile.username,
        pending_count: profile.pending_count,
        auth_invalid: false,
        last_error: null,
        last_verified_at: Math.floor(Date.now() / 1000),
      };
      const label = provider === "bangumi" ? "Bangumi" : "VNDB";
      statusTone = "success";
      statusMessage = `${label} 凭据验证成功：${profile.username}`;
      uiStore.notify(statusMessage, "success");
    } catch (err) {
      const msg = String(err);
      const isUnauthorized = msg.includes("401") || msg.includes("未授权");
      providerStates[provider] = {
        ...providerStates[provider],
        auth_invalid: isUnauthorized ? true : providerStates[provider].auth_invalid,
        last_error: msg,
      };
      statusTone = isUnauthorized ? "danger" : "warning";
      statusMessage = msg;
      uiStore.notify(`凭据验证失败: ${msg}`, "error");
    } finally {
      verifying = null;
    }
  }

  async function handlePull() {
    pulling = true;
    statusMessage = "";
    try {
      const report = await pullAccountSyncStatuses();
      for (const summary of report.providers) {
        if (summary.provider === "bangumi" || summary.provider === "vndb") {
          providerStates[summary.provider] = {
            ...providerStates[summary.provider],
            auth_invalid: summary.auth_invalid,
            last_error: summary.error,
          };
        }
      }
      const details = report.providers
        .map((p) => `${p.provider === "bangumi" ? "Bangumi" : "VNDB"} ${p.updated}/${p.matched}`)
        .join(" · ");
      statusTone = report.providers.some((p) => p.auth_invalid) ? "danger" : "success";
      statusMessage = `拉取完成，更新 ${report.total_updated} 条（${details}）`;
      uiStore.notify(statusMessage, statusTone === "danger" ? "error" : "success");
    } catch (err) {
      statusTone = "danger";
      statusMessage = `拉取失败: ${err}`;
      uiStore.notify(statusMessage, "error");
    } finally {
      pulling = false;
    }
  }

  async function handleFlush() {
    flushing = true;
    statusMessage = "";
    try {
      const report = await flushAccountSyncQueue();
      applyProviderStatuses(report.provider_statuses);
      if (report.errors.length > 0) {
        statusTone = report.skipped_auth_invalid > 0 ? "danger" : "warning";
        statusMessage = `队列执行：成功 ${report.succeeded}，重试 ${report.retried}，失败 ${report.failed}，跳过 ${report.skipped_auth_invalid + report.skipped_no_token}`;
      } else {
        statusTone = "success";
        statusMessage = `队列已刷新：成功推送 ${report.succeeded} 条`;
      }
      uiStore.notify(statusMessage, statusTone === "danger" ? "error" : "success");
    } catch (err) {
      statusTone = "danger";
      statusMessage = `队列刷新失败: ${err}`;
      uiStore.notify(statusMessage, "error");
    } finally {
      flushing = false;
    }
  }
</script>

<div class="sync-panel" aria-label="account-sync-panel">
  <div class="sync-panel-head">
    <div class="sync-head-title">
      <Icon name="refresh" size={15} />
      <span>游戏状态与评分双向同步</span>
    </div>
    <div class="sync-head-statuses">
      {#if totalPending > 0}
        <span class="sync-status-item sync-status-item--warning"><i aria-hidden="true"></i>待推送 {totalPending}</span>
      {/if}
      {#if anyAuthInvalid}
        <span class="sync-status-item sync-status-item--danger"><i aria-hidden="true"></i>需重新授权</span>
      {/if}
    </div>
  </div>

  <p class="sync-panel-desc">
    状态与评分变更自动写入本地重试队列（凭据仅存系统钥匙串，不在界面回显）。
  </p>

  <div class="sync-provider-grid">
    {#each PROVIDER_META as meta (meta.id)}
      {@const state = providerStates[meta.id]}
      <div class="sync-provider-row-wrap">
        <div class="sync-provider-row">
          <div class="sync-provider-info">
            <span class="sync-provider-name">{meta.label}</span>
            <span class="sync-provider-scope">{meta.scope}</span>
          </div>
          <Button
            variant="secondary"
            size="sm"
            press={() => handleVerify(meta.id)}
            disabled={verifying === meta.id}
          >
            {verifying === meta.id ? "验证中..." : "验证凭证"}
          </Button>
        </div>

        <div class="sync-provider-meta">
          {#if state.auth_invalid}
            <span class="sync-status-item sync-status-item--danger"><i aria-hidden="true"></i>401 需重新授权</span>
          {:else if state.username}
            <span class="sync-status-item sync-status-item--success"><i aria-hidden="true"></i>已校验 · {state.username}</span>
          {:else}
            <span class="sync-status-item"><i aria-hidden="true"></i>待验证</span>
          {/if}
          {#if state.pending_count > 0}
            <span class="sync-status-item sync-status-item--warning"><i aria-hidden="true"></i>队列 {state.pending_count}</span>
          {/if}
        </div>

        {#if state.last_error}
          <div class="sync-provider-error">{state.last_error}</div>
        {/if}
      </div>
    {/each}
  </div>

  <div class="sync-actions">
    <Button variant="primary" size="sm" press={handlePull} disabled={pulling || flushing}>
      {pulling ? "拉取中..." : "拉取远程状态"}
    </Button>
    <Button variant="secondary" size="sm" press={handleFlush} disabled={flushing || pulling}>
      {flushing ? "推送中..." : "刷新同步队列"}
    </Button>
  </div>

  {#if statusMessage}
    <div class={`sync-status sync-status-${statusTone}`} role="status">
      {statusMessage}
    </div>
  {/if}
</div>

<style>
  .sync-panel {
    margin-top: 20px;
    padding: 20px 0 4px;
    border: 0;
    border-top: 1px solid var(--border, var(--v2-color-border));
    border-radius: 0;
    background: transparent;
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
    box-shadow: none;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .sync-panel-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .sync-head-title {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: 15px;
    font-weight: 500;
    letter-spacing: 0.015em;
    color: var(--text-primary, var(--v2-color-text));
  }

  .sync-head-statuses {
    display: inline-flex;
    align-items: center;
    gap: 14px;
  }

  .sync-panel-desc {
    margin: 0;
    font-size: 12px;
    line-height: 1.55;
    color: var(--text-muted, var(--v2-color-text-muted));
  }

  .sync-provider-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: 0 32px;
    border-top: 1px solid var(--border, var(--v2-color-border));
  }

  .sync-provider-row-wrap {
    padding: 14px 0;
    border: 0;
    border-bottom: 1px solid var(--border, var(--v2-color-border));
    border-radius: 0;
    background: transparent;
    box-shadow: none;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .sync-provider-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .sync-provider-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .sync-provider-name {
    font-size: 13.5px;
    font-weight: 500;
    color: var(--text-primary, var(--v2-color-text));
  }

  .sync-provider-scope {
    font-size: 11px;
    font-family: var(--v2-font-body, var(--font-ui));
    color: var(--text-dim, var(--v2-color-text-muted));
  }

  .sync-provider-meta {
    display: flex;
    flex-wrap: wrap;
    gap: 14px;
  }

  .sync-status-item {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0;
    border: 0;
    border-radius: 0;
    background: transparent;
    font-size: 11.5px;
    color: var(--text-muted, var(--v2-color-text-secondary));
  }

  .sync-status-item i {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    border: 1px solid var(--text-dim, var(--v2-color-text-muted));
    background: transparent;
    flex-shrink: 0;
  }

  .sync-status-item--success {
    color: var(--text-secondary, var(--v2-color-text-secondary));
  }

  .sync-status-item--success i {
    border-color: var(--v2-color-success, var(--color-success));
    background: var(--v2-color-success, var(--color-success));
    opacity: 0.8;
  }

  .sync-status-item--warning {
    color: var(--v2-color-warning, var(--color-warning));
  }

  .sync-status-item--warning i {
    border-color: var(--v2-color-warning, var(--color-warning));
    background: var(--v2-color-warning, var(--color-warning));
    opacity: 0.82;
  }

  .sync-status-item--danger {
    color: var(--v2-color-danger, var(--color-error));
  }

  .sync-status-item--danger i {
    border-color: var(--v2-color-danger, var(--color-error));
    background: var(--v2-color-danger, var(--color-error));
    opacity: 0.85;
  }

  .sync-provider-error {
    font-size: 11.5px;
    color: var(--v2-color-danger, var(--color-error));
    line-height: 1.5;
    word-break: break-word;
  }

  .sync-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    padding-top: 4px;
  }

  .sync-panel :global(.ui-button) {
    border-radius: 2px;
    box-shadow: none;
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
    font-weight: 500;
  }

  .sync-panel :global(.ui-button--primary) {
    background: var(--text-primary, var(--v2-color-text));
    border: 1px solid var(--text-primary, var(--v2-color-text));
    color: var(--bg-deep, #0b0b0c);
  }

  .sync-panel :global(.ui-button--primary:hover:not(:disabled)) {
    background: var(--text-primary, var(--v2-color-text));
    border-color: var(--text-primary, var(--v2-color-text));
    opacity: 0.86;
    transform: none;
    filter: none;
  }

  .sync-panel :global(.ui-button--secondary) {
    background: transparent;
    border: 1px solid var(--border-hover, var(--v2-color-border-strong));
    color: var(--text-primary, var(--v2-color-text));
  }

  .sync-panel :global(.ui-button--secondary:hover:not(:disabled)) {
    background: transparent;
    border-color: var(--text-primary, var(--v2-color-text));
    transform: none;
    filter: none;
  }

  .sync-status {
    padding-left: 10px;
    border-left: 1px solid var(--border, var(--v2-color-border));
    font-size: 12px;
    line-height: 1.5;
    color: var(--text-secondary, var(--v2-color-text-secondary));
  }

  .sync-status-success {
    border-left-color: var(--v2-color-success, var(--color-success));
    color: var(--text-secondary, var(--v2-color-text-secondary));
  }

  .sync-status-warning {
    border-left-color: var(--v2-color-warning, var(--color-warning));
    color: var(--v2-color-warning, var(--color-warning));
  }

  .sync-status-danger {
    border-left-color: var(--v2-color-danger, var(--color-error));
    color: var(--v2-color-danger, var(--color-error));
  }
</style>
