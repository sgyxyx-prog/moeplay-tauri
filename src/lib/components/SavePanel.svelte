<script lang="ts">
  import {
    createSaveSnapshot,
    detectSaveCandidates,
    listSaveSnapshots,
    restoreSaveSnapshot,
    deleteSaveSnapshot,
    syncSaveSnapshotsToCloud,
    secretStatus,
    secretSet,
    secretDelete,
    type SaveCandidateDir,
    type SaveSnapshot,
  } from "../api";
  import type { CloudSyncConfig } from "../api/types";
  import { testWebdavConnection } from "../api/sync";
  import { testS3SaveConnection } from "../api/saves";
  import { uiStore } from "../stores/ui.svelte";
  import Icon from "./Icon.svelte";

  const CLOUD_CONFIG_STORAGE_KEY = "moeplay:save-cloud-config:v1";

  interface StoredCloudConfig {
    provider: "WebDAV" | "S3Compatible";
    server_url: string;
    username: string;
    sync_directory: string;
    s3_endpoint: string;
    s3_region: string;
    s3_bucket: string;
    s3_prefix: string;
    s3_access_key_id: string;
  }

  let {
    gameId,
    saveDir = "",
    compact = false,
  }: {
    gameId: string;
    saveDir?: string;
    compact?: boolean;
  } = $props();

  let candidates = $state<SaveCandidateDir[]>([]);
  let snapshots = $state<SaveSnapshot[]>([]);
  let loading = $state(false);
  let error = $state("");
  let expanded = $state(false);
  let lastGameId = "";

  // 云同步配置（非敏感字段存 localStorage；密钥一律走 SecretStore）
  let showCloudConfig = $state(false);
  let cloudProvider = $state<"WebDAV" | "S3Compatible">("WebDAV");
  let webdavUrl = $state("");
  let webdavUser = $state("");
  let webdavDir = $state("moeplay-saves");
  let webdavPasswordInput = $state("");
  let webdavSecretConfigured = $state(false);

  let s3Endpoint = $state("");
  let s3Region = $state("auto");
  let s3Bucket = $state("");
  let s3Prefix = $state("moeplay/saves");
  let s3AccessKeyId = $state("");
  let s3SecretKeyInput = $state("");
  let s3SecretConfigured = $state(false);

  let cloudBusy = $state(false);
  let cloudMessage = $state("");
  let cloudMessageKind = $state<"ok" | "err" | "info">("info");
  let cloudConfigLoaded = false;

  const displaySnapshots = $derived(expanded ? snapshots : snapshots.slice(0, 5));
  const ludusaviCount = $derived(
    candidates.filter((c) => isLudusaviCandidate(c)).length
  );

  $effect(() => {
    if (!cloudConfigLoaded) {
      cloudConfigLoaded = true;
      loadStoredCloudConfig();
    }
  });

  $effect(() => {
    if (!gameId || gameId === lastGameId) return;
    lastGameId = gameId;
    void refresh();
  });

  $effect(() => {
    if (!showCloudConfig) return;
    void refreshSecretStatuses();
  });

  function isLudusaviCandidate(cand: SaveCandidateDir): boolean {
    return (
      cand.category === "Manifest" ||
      (cand.matched_rule ?? "").startsWith("ludusavi:")
    );
  }

  function isValidHttpUrl(raw: string): boolean {
    const trimmed = raw.trim();
    if (!trimmed) return false;
    try {
      const parsed = new URL(trimmed);
      return parsed.protocol === "http:" || parsed.protocol === "https:";
    } catch {
      return false;
    }
  }

  function loadStoredCloudConfig() {
    try {
      const raw = localStorage.getItem(CLOUD_CONFIG_STORAGE_KEY);
      if (!raw) return;
      const parsed = JSON.parse(raw) as Partial<StoredCloudConfig>;
      if (parsed.provider === "S3Compatible" || parsed.provider === "WebDAV") {
        cloudProvider = parsed.provider;
      }
      webdavUrl = parsed.server_url ?? "";
      webdavUser = parsed.username ?? "";
      webdavDir = parsed.sync_directory || "moeplay-saves";
      s3Endpoint = parsed.s3_endpoint ?? "";
      s3Region = parsed.s3_region || "auto";
      s3Bucket = parsed.s3_bucket ?? "";
      s3Prefix = parsed.s3_prefix ?? "moeplay/saves";
      s3AccessKeyId = parsed.s3_access_key_id ?? "";
    } catch {
      // 忽略损坏的本地缓存
    }
  }

  function persistNonSecretCloudConfig() {
    const payload: StoredCloudConfig = {
      provider: cloudProvider,
      server_url: webdavUrl.trim(),
      username: webdavUser.trim(),
      sync_directory: webdavDir.trim() || "moeplay-saves",
      s3_endpoint: s3Endpoint.trim(),
      s3_region: s3Region.trim() || "auto",
      s3_bucket: s3Bucket.trim(),
      s3_prefix: s3Prefix.trim(),
      s3_access_key_id: s3AccessKeyId.trim(),
    };
    localStorage.setItem(CLOUD_CONFIG_STORAGE_KEY, JSON.stringify(payload));
  }

  async function refreshSecretStatuses() {
    if (isValidHttpUrl(webdavUrl)) {
      try {
        webdavSecretConfigured = (
          await secretStatus("webdav_password", webdavUrl.trim())
        ).configured;
      } catch {
        webdavSecretConfigured = false;
      }
    } else {
      webdavSecretConfigured = false;
    }

    if (isValidHttpUrl(s3Endpoint)) {
      try {
        s3SecretConfigured = (
          await secretStatus("s3_secret_key", s3Endpoint.trim())
        ).configured;
      } catch {
        s3SecretConfigured = false;
      }
    } else {
      s3SecretConfigured = false;
    }
  }

  function setCloudFeedback(msg: string, kind: "ok" | "err" | "info") {
    cloudMessage = msg;
    cloudMessageKind = kind;
  }

  async function saveCloudConfig() {
    cloudBusy = true;
    cloudMessage = "";
    try {
      if (cloudProvider === "WebDAV") {
        const url = webdavUrl.trim();
        if (!isValidHttpUrl(url)) {
          setCloudFeedback("请输入有效的 http/https WebDAV 地址", "err");
          return;
        }
        if (webdavPasswordInput.trim()) {
          const st = await secretSet(
            "webdav_password",
            webdavPasswordInput.trim(),
            url
          );
          webdavSecretConfigured = st.configured;
          webdavPasswordInput = "";
        }
      } else {
        const endpoint = s3Endpoint.trim();
        if (!isValidHttpUrl(endpoint)) {
          setCloudFeedback("请输入有效的 http/https S3 Endpoint", "err");
          return;
        }
        if (!s3Bucket.trim() || !s3Region.trim()) {
          setCloudFeedback("请填写 S3 Region 与 Bucket", "err");
          return;
        }
        if (s3SecretKeyInput.trim()) {
          const st = await secretSet(
            "s3_secret_key",
            s3SecretKeyInput.trim(),
            endpoint
          );
          s3SecretConfigured = st.configured;
          s3SecretKeyInput = "";
        }
      }
      persistNonSecretCloudConfig();
      setCloudFeedback("配置已保存（密钥已写入系统凭据库）", "ok");
      uiStore.notify("云存档配置已保存", "success");
    } catch (e) {
      setCloudFeedback(`保存失败：${e}`, "err");
    } finally {
      cloudBusy = false;
    }
  }

  async function clearCloudSecret() {
    cloudBusy = true;
    try {
      if (cloudProvider === "WebDAV") {
        const url = webdavUrl.trim();
        if (isValidHttpUrl(url)) {
          await secretDelete("webdav_password", url);
        }
        webdavSecretConfigured = false;
        webdavPasswordInput = "";
      } else {
        const endpoint = s3Endpoint.trim();
        if (isValidHttpUrl(endpoint)) {
          await secretDelete("s3_secret_key", endpoint);
        }
        s3SecretConfigured = false;
        s3SecretKeyInput = "";
      }
      setCloudFeedback("已从系统凭据库清除密钥", "info");
    } catch (e) {
      setCloudFeedback(`清除失败：${e}`, "err");
    } finally {
      cloudBusy = false;
    }
  }

  async function testCloudConnection() {
    cloudBusy = true;
    cloudMessage = "";
    try {
      if (cloudProvider === "WebDAV") {
        const url = webdavUrl.trim();
        if (!isValidHttpUrl(url) || !webdavUser.trim()) {
          setCloudFeedback("请先填写 WebDAV 地址与用户名", "err");
          return;
        }
        if (!webdavPasswordInput.trim()) {
          setCloudFeedback("测试 WebDAV 连通性时请输入当前密码", "info");
          return;
        }
        await testWebdavConnection(
          {
            base_url: url,
            username: webdavUser.trim(),
            mode: "manual",
            remote_dir: webdavDir.trim() || "moeplay-saves",
          },
          webdavPasswordInput
        );
        setCloudFeedback("WebDAV 连接成功", "ok");
      } else {
        const endpoint = s3Endpoint.trim();
        if (!isValidHttpUrl(endpoint)) {
          setCloudFeedback("请输入有效的 http/https S3 Endpoint", "err");
          return;
        }
        if (!s3Region.trim() || !s3Bucket.trim() || !s3AccessKeyId.trim()) {
          setCloudFeedback("请填写 Region、Bucket 与 Access Key ID", "err");
          return;
        }
        const configured =
          s3SecretKeyInput.trim().length > 0 ||
          (await secretStatus("s3_secret_key", endpoint)).configured;
        s3SecretConfigured = configured || s3SecretConfigured;
        if (!configured) {
          setCloudFeedback("尚未保存 Secret Key，请填写后保存", "err");
          return;
        }
        await testS3SaveConnection(
          {
            endpoint,
            bucket: s3Bucket.trim(),
            region: s3Region.trim(),
            prefix: s3Prefix.trim(),
          },
          s3AccessKeyId.trim(),
          s3SecretKeyInput.trim() || null
        );
        setCloudFeedback("S3 连接成功", "ok");
      }
    } catch (e) {
      setCloudFeedback(`连接失败：${e}`, "err");
    } finally {
      cloudBusy = false;
    }
  }

  async function syncCloudSnapshots() {
    cloudBusy = true;
    cloudMessage = "";
    try {
      if (cloudProvider === "S3Compatible") {
        const endpoint = s3Endpoint.trim();
        if (!isValidHttpUrl(endpoint) || !s3Bucket.trim() || !s3Region.trim()) {
          setCloudFeedback("请先完善 S3 Endpoint / Region / Bucket", "err");
          return;
        }
        if (!s3AccessKeyId.trim()) {
          setCloudFeedback("请填写 Access Key ID", "err");
          return;
        }
        if (s3SecretKeyInput.trim()) {
          const st = await secretSet(
            "s3_secret_key",
            s3SecretKeyInput.trim(),
            endpoint
          );
          s3SecretConfigured = st.configured;
          s3SecretKeyInput = "";
        }
        persistNonSecretCloudConfig();
        const cfg: CloudSyncConfig = {
          enabled: true,
          provider: "S3Compatible",
          username: s3AccessKeyId.trim(),
          sync_directory: "",
          auto_sync: false,
          sync_interval_seconds: 3600,
          s3: {
            endpoint,
            bucket: s3Bucket.trim(),
            region: s3Region.trim(),
            prefix: s3Prefix.trim(),
          },
        };
        const synced = await syncSaveSnapshotsToCloud(gameId, cfg);
        setCloudFeedback(`已同步 ${synced} 份快照到 S3`, "ok");
      } else {
        const url = webdavUrl.trim();
        if (!isValidHttpUrl(url)) {
          setCloudFeedback("请先填写有效的 WebDAV 地址", "err");
          return;
        }
        persistNonSecretCloudConfig();
        const cfg: CloudSyncConfig = {
          enabled: true,
          provider: "WebDAV",
          server_url: url,
          username: webdavUser.trim() || undefined,
          sync_directory: webdavDir.trim() || "moeplay-saves",
          auto_sync: false,
          sync_interval_seconds: 3600,
        };
        const synced = await syncSaveSnapshotsToCloud(gameId, cfg);
        setCloudFeedback(`已提交 ${synced} 份快照到 WebDAV`, "ok");
      }
    } catch (e) {
      setCloudFeedback(`同步失败：${e}`, "err");
    } finally {
      cloudBusy = false;
    }
  }

  async function refresh() {
    if (!gameId) return;
    loading = true;
    error = "";
    try {
      const [c, s] = await Promise.all([
        detectSaveCandidates(gameId),
        listSaveSnapshots(gameId),
      ]);
      candidates = c ?? [];
      snapshots = s ?? [];
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  async function createSnap(path?: string) {
    try {
      await createSaveSnapshot(gameId, path || saveDir || null, "详情页快照");
      await refresh();
      uiStore.notify("存档快照已创建", "success");
    } catch (e) {
      error = String(e);
      uiStore.notify(`快照失败：${e}`, "error");
    }
  }

  async function restoreSnap(snapshot: SaveSnapshot) {
    try {
      await restoreSaveSnapshot(gameId, snapshot.file_path, saveDir || null);
      uiStore.notify("存档已恢复", "success");
    } catch (e) {
      error = String(e);
      uiStore.notify(`恢复失败：${e}`, "error");
    }
  }

  async function deleteSnap(snapshot: SaveSnapshot) {
    try {
      await deleteSaveSnapshot(snapshot.file_path);
      await refresh();
      uiStore.notify("快照已删除", "success");
    } catch (e) {
      uiStore.notify(`删除失败：${e}`, "error");
    }
  }

  function formatSnapshotDate(dateStr: string): string {
    try {
      const d = new Date(dateStr);
      const now = new Date();
      const diffMs = now.getTime() - d.getTime();
      const diffMin = Math.floor(diffMs / 60000);
      const diffHr = Math.floor(diffMs / 3600000);
      const diffDay = Math.floor(diffMs / 86400000);
      if (diffMin < 1) return "刚刚";
      if (diffMin < 60) return `${diffMin} 分钟前`;
      if (diffHr < 24) return `${diffHr} 小时前`;
      if (diffDay < 7) return `${diffDay} 天前`;
      return d.toLocaleDateString("zh-CN", { month: "2-digit", day: "2-digit" });
    } catch { return dateStr; }
  }
</script>

<div class="save-panel" class:compact>
  <div class="sp-header">
    <div class="sp-title">
      <Icon name="save" size={16} />
      <h4>存档管理</h4>
    </div>
    <div class="sp-actions">
      <button
        class="sp-btn"
        class:active={showCloudConfig}
        onclick={() => { showCloudConfig = !showCloudConfig; }}
        title="云同步配置"
      >
        云同步
      </button>
      <button class="sp-btn primary" onclick={() => createSnap(candidates[0]?.path)} title="创建快照">
        <Icon name="plus" size={14} /> 创建快照
      </button>
      <button class="sp-btn" onclick={refresh} title="刷新">
        <Icon name="refresh" size={14} />
      </button>
    </div>
  </div>

  {#if showCloudConfig}
    <div class="sp-cloud">
      <div class="sp-segmented" role="tablist" aria-label="云同步后端">
        <button
          role="tab"
          aria-selected={cloudProvider === "WebDAV"}
          class="sp-seg"
          class:selected={cloudProvider === "WebDAV"}
          onclick={() => { cloudProvider = "WebDAV"; cloudMessage = ""; }}
        >
          WebDAV
        </button>
        <button
          role="tab"
          aria-selected={cloudProvider === "S3Compatible"}
          class="sp-seg"
          class:selected={cloudProvider === "S3Compatible"}
          onclick={() => { cloudProvider = "S3Compatible"; cloudMessage = ""; }}
        >
          S3 对象存储（R2 / MinIO / OSS）
        </button>
      </div>

      {#if cloudProvider === "WebDAV"}
        <div class="sp-cloud-grid">
          <label class="sp-field sp-field-wide">
            <span>服务器地址</span>
            <input type="url" bind:value={webdavUrl} placeholder="https://dav.example.com/saves" />
          </label>
          <label class="sp-field">
            <span>用户名</span>
            <input type="text" bind:value={webdavUser} placeholder="账户名" />
          </label>
          <label class="sp-field">
            <span>远端目录</span>
            <input type="text" bind:value={webdavDir} placeholder="moeplay-saves" />
          </label>
          <label class="sp-field sp-field-wide">
            <span>
              密码 / 授权码
              <em class="sp-secret-state">{webdavSecretConfigured ? "已存凭据库" : "未配置"}</em>
            </span>
            <input
              type="password"
              bind:value={webdavPasswordInput}
              placeholder={webdavSecretConfigured ? "留空保留已存密码，输入则更新" : "输入后保存到系统凭据库"}
              autocomplete="new-password"
            />
          </label>
        </div>
      {:else}
        <div class="sp-cloud-grid">
          <label class="sp-field sp-field-wide">
            <span>Endpoint</span>
            <input type="url" bind:value={s3Endpoint} placeholder="https://<account>.r2.cloudflarestorage.com" />
          </label>
          <label class="sp-field">
            <span>Region</span>
            <input type="text" bind:value={s3Region} placeholder="auto" />
          </label>
          <label class="sp-field">
            <span>Bucket</span>
            <input type="text" bind:value={s3Bucket} placeholder="moeplay-saves" />
          </label>
          <label class="sp-field">
            <span>Prefix</span>
            <input type="text" bind:value={s3Prefix} placeholder="moeplay/saves" />
          </label>
          <label class="sp-field">
            <span>Access Key ID</span>
            <input type="text" bind:value={s3AccessKeyId} placeholder="AKIA..." />
          </label>
          <label class="sp-field sp-field-wide">
            <span>
              Secret Key
              <em class="sp-secret-state">{s3SecretConfigured ? "已存凭据库" : "未配置"}</em>
            </span>
            <input
              type="password"
              bind:value={s3SecretKeyInput}
              placeholder={s3SecretConfigured ? "留空使用系统凭据库密钥，输入则更新" : "输入后按 Endpoint 域存入系统凭据库"}
              autocomplete="new-password"
            />
          </label>
        </div>
      {/if}

      <div class="sp-cloud-actions">
        <button class="sp-btn primary sm" disabled={cloudBusy} onclick={saveCloudConfig}>保存配置</button>
        <button class="sp-btn sm" disabled={cloudBusy} onclick={testCloudConnection}>测试连接</button>
        <button class="sp-btn sm" disabled={cloudBusy} onclick={syncCloudSnapshots}>上传快照</button>
        {#if (cloudProvider === "WebDAV" && webdavSecretConfigured) || (cloudProvider === "S3Compatible" && s3SecretConfigured)}
          <button class="sp-link danger" disabled={cloudBusy} onclick={clearCloudSecret}>清除密钥</button>
        {/if}
      </div>

      {#if cloudMessage}
        <p class="sp-cloud-msg" class:err={cloudMessageKind === "err"} class:ok={cloudMessageKind === "ok"}>
          {cloudMessage}
        </p>
      {/if}
    </div>
  {/if}

  {#if loading}
    <div class="sp-loading">扫描存档目录中...</div>
  {:else}
    <div class="sp-info">
      <div class="sp-stat">
        <span class="sp-stat-label">存档目录</span>
        <span class="sp-stat-value" title={saveDir || candidates[0]?.path || ""}>
          {saveDir || candidates[0]?.path || "未配置"}
        </span>
      </div>
      <div class="sp-stat">
        <span class="sp-stat-label">候选目录</span>
        <span class="sp-stat-value sp-num">
          {candidates.length} 个{#if ludusaviCount > 0}（含 Ludusavi {ludusaviCount}）{/if}
        </span>
      </div>
      <div class="sp-stat">
        <span class="sp-stat-label">快照数</span>
        <span class="sp-stat-value sp-num">{snapshots.length} 份</span>
      </div>
    </div>

    {#if error}
      <p class="sp-error">{error}</p>
    {/if}

    {#if snapshots.length > 0}
      <div class="sp-timeline">
        <div class="sp-timeline-header">
          <span>快照时间线</span>
          {#if snapshots.length > 5}
            <button class="sp-link" onclick={() => expanded = !expanded}>
              {expanded ? "收起" : `展开全部 (${snapshots.length})`}
            </button>
          {/if}
        </div>
        <div class="sp-timeline-list">
          {#each displaySnapshots as snap, i}
            <div class="sp-snap" class:latest={i === 0}>
              <div class="sp-snap-dot"></div>
              <div class="sp-snap-content">
                <div class="sp-snap-meta">
                  <span class="sp-snap-name">{snap.file_name}</span>
                  <span class="sp-snap-time sp-num">{formatSnapshotDate(snap.created_at)}</span>
                </div>
                <div class="sp-snap-detail sp-num">
                  <span>{snap.file_count} 个文件</span>
                  {#if snap.note}<span class="sp-snap-note">{snap.note}</span>{/if}
                </div>
                <div class="sp-snap-actions">
                  <button class="sp-link" onclick={() => restoreSnap(snap)}>恢复</button>
                  <button class="sp-link danger" onclick={() => deleteSnap(snap)}>删除</button>
                </div>
              </div>
            </div>
          {/each}
        </div>
      </div>
    {:else}
      <p class="sp-empty">暂无快照，点击上方按钮创建第一份安全快照。</p>
    {/if}

    {#if candidates.length > 0}
      <div class="sp-candidates">
        <span class="sp-section-title">探测到的存档目录</span>
        {#each candidates as cand}
          <div class="sp-candidate">
            <div class="sp-cand-info">
              <div class="sp-cand-head">
                {#if isLudusaviCandidate(cand)}
                  <span class="sp-tag">Ludusavi</span>
                {/if}
                <span class="sp-cand-path" title={cand.path}>{cand.path}</span>
              </div>
              <span class="sp-cand-meta sp-num">
                {cand.category} · 置信度 {cand.score}% · {cand.file_count} 文件{#if cand.matched_rule} · {cand.matched_rule}{/if}
              </span>
            </div>
            <button class="sp-btn sm" onclick={() => createSnap(cand.path)}>备份</button>
          </div>
        {/each}
      </div>
    {/if}
  {/if}
</div>

<style>
  .save-panel {
    background: transparent;
    border: 0;
    border-top: 1px solid var(--border);
    border-radius: 0;
    padding: 12px 0 0;
  }
  .save-panel.compact { padding: 10px 0 0; }

  .sp-num { font-variant-numeric: tabular-nums; }

  .sp-header {
    display: flex; align-items: center; justify-content: space-between;
    gap: 8px; flex-wrap: wrap;
    margin-bottom: 12px;
  }
  .sp-title { display: flex; align-items: center; gap: 8px; }
  .sp-title h4 { margin: 0; font-size: 14px; font-weight: 700; color: var(--text-primary); }
  .sp-actions { display: flex; gap: 6px; flex-wrap: wrap; }

  .sp-btn {
    display: inline-flex; align-items: center; gap: 4px;
    padding: 6px 10px; border: 1px solid var(--border); border-radius: 2px;
    background: transparent; color: var(--text-secondary);
    font-size: 12px; cursor: pointer;
    transition: border-color 0.15s, color 0.15s, opacity 0.15s;
  }
  .sp-btn:hover:not(:disabled) { border-color: var(--text-primary); color: var(--text-primary); }
  .sp-btn:disabled { opacity: 0.55; cursor: not-allowed; }
  .sp-btn.active { border-color: var(--text-primary); color: var(--text-primary); }
  .sp-btn.primary {
    background: var(--text-primary); border-color: var(--text-primary);
    color: var(--bg-deep); font-weight: 500;
  }
  .sp-btn.primary:hover:not(:disabled) { opacity: 0.88; }
  .sp-btn.sm { padding: 4px 8px; font-size: 11px; }

  .sp-cloud {
    margin: 0 0 12px;
    padding: 10px;
    border: 1px solid var(--border);
    border-radius: 2px;
    background: transparent;
  }
  .sp-segmented {
    display: grid;
    grid-template-columns: auto 1fr;
    border: 1px solid var(--border);
    border-radius: 2px;
    margin-bottom: 10px;
    overflow: hidden;
  }
  .sp-seg {
    padding: 5px 10px;
    border: 0;
    border-right: 1px solid var(--border);
    background: transparent;
    color: var(--text-muted);
    font-size: 12px;
    cursor: pointer;
    transition: color 0.15s, background-color 0.15s;
  }
  .sp-seg:last-child { border-right: 0; }
  .sp-seg:hover { color: var(--text-primary); }
  .sp-seg.selected {
    background: var(--text-primary);
    color: var(--bg-deep);
    font-weight: 500;
  }
  .sp-cloud-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }
  .sp-field {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .sp-field-wide { grid-column: 1 / -1; }
  .sp-field span {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 11px;
    color: var(--text-muted);
  }
  .sp-secret-state {
    font-style: normal;
    font-size: 10px;
    color: var(--text-secondary);
    border: 1px solid var(--border);
    border-radius: 2px;
    padding: 0 4px;
  }
  .sp-field input {
    width: 100%;
    box-sizing: border-box;
    padding: 5px 8px;
    border: 1px solid var(--border);
    border-radius: 2px;
    background: transparent;
    color: var(--text-primary);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
  .sp-field input:focus {
    outline: none;
    border-color: var(--text-primary);
  }
  .sp-cloud-actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 10px;
  }
  .sp-cloud-msg {
    margin: 8px 0 0;
    font-size: 11px;
    color: var(--text-secondary);
    line-height: 1.4;
  }
  .sp-cloud-msg.ok { color: var(--accent); }
  .sp-cloud-msg.err { color: #f87171; }

  .sp-loading { padding: 12px 0; font-size: 13px; color: var(--text-muted); }

  .sp-info {
    display: grid; grid-template-columns: 1.2fr 1fr 0.7fr; gap: 8px;
    margin-bottom: 12px;
  }
  .sp-stat { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .sp-stat-label { font-size: 11px; color: var(--text-muted); }
  .sp-stat-value {
    font-size: 12px; color: var(--text-secondary);
    overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
  }

  .sp-error { font-size: 12px; color: #f87171; margin: 8px 0; }

  .sp-timeline { margin-top: 8px; }
  .sp-timeline-header {
    display: flex; align-items: center; justify-content: space-between;
    font-size: 12px; color: var(--text-muted); margin-bottom: 8px;
  }
  .sp-timeline-list { display: flex; flex-direction: column; gap: 0; }
  .sp-snap {
    display: flex; gap: 10px; align-items: flex-start;
    padding: 8px 0; border-left: 1px solid var(--border);
    margin-left: 5px; padding-left: 14px; position: relative;
  }
  .sp-snap-dot {
    position: absolute; left: -5px; top: 13px;
    width: 9px; height: 9px; border-radius: 2px;
    background: var(--border); border: 1px solid var(--bg-elev, #1a1d28);
  }
  .sp-snap.latest .sp-snap-dot { background: var(--accent); }
  .sp-snap-content { flex: 1; min-width: 0; }
  .sp-snap-meta { display: flex; align-items: center; gap: 8px; margin-bottom: 2px; }
  .sp-snap-name {
    font-size: 12px; font-weight: 600; color: var(--text-primary);
    overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
  }
  .sp-snap-time { font-size: 11px; color: var(--text-muted); white-space: nowrap; }
  .sp-snap-detail { font-size: 11px; color: var(--text-muted); margin-bottom: 4px; }
  .sp-snap-note { margin-left: 8px; font-style: italic; }
  .sp-snap-actions { display: flex; gap: 12px; }

  .sp-link {
    background: none; border: none; padding: 0; cursor: pointer;
    font-size: 11px; color: var(--accent); text-decoration: underline;
    text-underline-offset: 2px;
  }
  .sp-link:hover { color: var(--text-primary); }
  .sp-link.danger { color: #f87171; }
  .sp-link.danger:hover { color: #fca5a5; }

  .sp-empty { font-size: 12px; color: var(--text-muted); padding: 8px 0; }

  .sp-candidates { margin-top: 12px; }
  .sp-section-title {
    display: block; font-size: 11px; color: var(--text-muted);
    margin-bottom: 6px;
  }
  .sp-candidate {
    display: flex; align-items: center; justify-content: space-between; gap: 8px;
    padding: 6px 0; border-top: 1px solid var(--border);
  }
  .sp-cand-info { flex: 1; min-width: 0; }
  .sp-cand-head { display: flex; align-items: center; gap: 6px; min-width: 0; }
  .sp-tag {
    flex-shrink: 0;
    padding: 1px 5px;
    border: 1px solid var(--border);
    border-radius: 2px;
    font-size: 10px;
    color: var(--text-primary);
  }
  .sp-cand-path {
    display: block; font-size: 12px; color: var(--text-primary);
    overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
  }
  .sp-cand-meta {
    display: block;
    font-size: 10px;
    color: var(--text-muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  @media (prefers-reduced-motion: reduce) {
    .sp-btn, .sp-seg { transition: none; }
  }
  :global([data-motion="reduce"]) .sp-btn,
  :global([data-motion="reduce"]) .sp-seg { transition: none; }
</style>
