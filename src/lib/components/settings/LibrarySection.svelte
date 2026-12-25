<script lang="ts">
  import { onMount } from "svelte";
  import {
    getImportWatcherStatus,
    importSelectedCandidates,
    previewDirectoryForGames,
    scanDirectoryForGames,
    startImportWatcher,
    stopImportWatcher,
    type ImportPreviewCandidate,
  } from "../../api";
  import { gameStore } from "../../stores/games.svelte";
  import { settingsStore } from "../../stores/settings.svelte";
  import { uiStore } from "../../stores/ui.svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import { platformStore } from "../../platform";
  import Button from "../ui/Button.svelte";
  import Card from "../ui/Card.svelte";
  import Tag from "../ui/Tag.svelte";
  import Icon from "../Icon.svelte";
  import "./settings-shared.css";

  let watcherRunning = $state(false);
  let watcherBusy = $state(false);
  let scanningDir = $state<string | null>(null);
  let scanningAll = $state(false);
  let previewDir = $state<string | null>(null);
  let previewLoading = $state(false);
  let previewCandidates = $state<ImportPreviewCandidate[]>([]);
  let previewSelected = $state<Set<string>>(new Set());
  let importingPreview = $state(false);
  let scanNotice = $state("");
  let scanError = $state("");

  onMount(() => {
    if (!platformStore.capabilities.localGameScan) return;
    void refreshWatcherStatus();
  });

  async function refreshWatcherStatus() {
    try {
      watcherRunning = await getImportWatcherStatus();
    } catch {
      watcherRunning = false;
    }
  }

  async function toggleWatcher() {
    watcherBusy = true;
    scanError = "";
    try {
      if (watcherRunning) {
        await stopImportWatcher();
        watcherRunning = false;
        uiStore.notify("目录自动监视已停止", "info");
      } else {
        await startImportWatcher();
        watcherRunning = true;
        uiStore.notify("目录自动监视已开启，发现新游戏将自动入库", "success");
      }
    } catch (e) {
      scanError = String(e);
      uiStore.notify("切换目录监视失败：" + String(e), "error");
    } finally {
      watcherBusy = false;
    }
  }

  async function handleAddWatchDir() {
    const beforeCount = settingsStore.settings.watch_dirs.length;
    await settingsStore.addWatchDir();
    const dirs = settingsStore.settings.watch_dirs;
    if (dirs.length > beforeCount) {
      const added = dirs[dirs.length - 1];
      if (watcherRunning) {
        void startImportWatcher().catch(() => {});
      }
      await handlePreviewDir(added);
    }
  }

  async function handleRemoveWatchDir(dir: string) {
    await settingsStore.removeWatchDir(dir);
    if (previewDir === dir) {
      previewDir = null;
      previewCandidates = [];
      previewSelected = new Set();
    }
    if (watcherRunning) {
      if (settingsStore.settings.watch_dirs.length === 0) {
        await stopImportWatcher().catch(() => {});
        watcherRunning = false;
      } else {
        await startImportWatcher().catch(() => {});
      }
    }
  }

  async function handleScanDir(dir: string) {
    scanningDir = dir;
    scanNotice = "";
    scanError = "";
    try {
      const res = await scanDirectoryForGames(dir);
      await gameStore.load();
      scanNotice = `已扫描 ${dir}：新增 ${res.imported} 款，跳过 ${res.skipped} 项`;
      uiStore.notify(
        res.imported > 0
          ? `扫描完成：新增 ${res.imported} 款游戏（跳过 ${res.skipped}）`
          : `扫描完成：未发现新游戏（跳过 ${res.skipped}）`,
        res.imported > 0 ? "success" : "info",
      );
    } catch (e) {
      scanError = String(e);
      uiStore.notify("目录扫描失败：" + String(e), "error");
    } finally {
      scanningDir = null;
    }
  }

  async function handleScanAllDirs() {
    const dirs = settingsStore.settings.watch_dirs;
    if (!dirs.length) return;
    scanningAll = true;
    scanNotice = "";
    scanError = "";
    let totalImported = 0;
    let totalSkipped = 0;
    try {
      for (const dir of dirs) {
        const res = await scanDirectoryForGames(dir);
        totalImported += res.imported;
        totalSkipped += res.skipped;
      }
      await gameStore.load();
      scanNotice = `已扫描全部 ${dirs.length} 个目录：新增 ${totalImported} 款，跳过 ${totalSkipped} 项`;
      uiStore.notify(
        totalImported > 0
          ? `全部目录扫描完成：新增 ${totalImported} 款游戏`
          : `全部目录扫描完成：未发现新游戏`,
        totalImported > 0 ? "success" : "info",
      );
    } catch (e) {
      scanError = String(e);
    } finally {
      scanningAll = false;
    }
  }

  async function handlePreviewDir(dir: string) {
    previewDir = dir;
    previewLoading = true;
    scanError = "";
    scanNotice = "";
    try {
      const list = await previewDirectoryForGames(dir);
      previewCandidates = list;
      previewSelected = new Set(list.filter((c) => !c.is_duplicate).map((c) => c.exe_path));
    } catch (e) {
      previewCandidates = [];
      previewSelected = new Set();
      scanError = String(e);
    } finally {
      previewLoading = false;
    }
  }

  function togglePreviewItem(exePath: string) {
    const next = new Set(previewSelected);
    if (next.has(exePath)) next.delete(exePath);
    else next.add(exePath);
    previewSelected = next;
  }

  function togglePreviewAll() {
    const selectable = previewCandidates.filter((c) => !c.is_duplicate);
    if (previewSelected.size === selectable.length) {
      previewSelected = new Set();
    } else {
      previewSelected = new Set(selectable.map((c) => c.exe_path));
    }
  }

  async function handleImportPreviewSelected() {
    const paths = [...previewSelected];
    if (!paths.length) return;
    importingPreview = true;
    scanError = "";
    try {
      const res = await importSelectedCandidates(paths);
      await gameStore.load();
      scanNotice = `导入完成：新增 ${res.imported} 款，跳过 ${res.skipped} 项`;
      uiStore.notify(`导入完成：新增 ${res.imported} 款游戏`, res.imported > 0 ? "success" : "info");
      if (previewDir) {
        await handlePreviewDir(previewDir);
      }
    } catch (e) {
      scanError = String(e);
      uiStore.notify("批量导入失败：" + String(e), "error");
    } finally {
      importingPreview = false;
    }
  }
</script>

<span class="section-anchor" id="settings-library" aria-hidden="true"></span>
<Card class="s-section" padding="lg" ariaLabel="settings-library">
  <div class="s-head">
    <h2 class="s-title"><Icon name="folder" size={17} className="s-title-ic" /> {platformStore.capabilities.localGameScan ? i18n.t("settings.section_library") : i18n.t("settings.section_library_mobile")}<span class="s-title-sub">ライブラリ / LIBRARY</span></h2>
  </div>

  {#if platformStore.capabilities.localGameScan}
  <div class="lib-head-row">
    <div class="s-info">
      <span class="s-label">本地游戏扫描目录</span>
      <span class="s-desc">智能识别每个游戏目录的主程序、引擎与标题，入库后按设置自动补全封面和资料</span>
    </div>
    {#if settingsStore.settings.watch_dirs.length > 0}
      <div class="watcher-ctrl">
        <span class="watcher-badge" class:running={watcherRunning}>
          {watcherRunning ? "自动监视运行中" : "自动监视已暂停"}
        </span>
        <Button variant="secondary" size="sm" press={toggleWatcher} disabled={watcherBusy}>
          {watcherRunning ? "停止监视" : "开启监视"}
        </Button>
      </div>
    {/if}
  </div>

  {#if settingsStore.settings.watch_dirs.length > 0}
    <div class="dir-list">
      {#each settingsStore.settings.watch_dirs as dir}
        <Card class="dir-item" padding="sm" hoverable>
          <span class="dir-path" title={dir}>{dir}</span>
          <div class="dir-actions">
            <Button
              variant="quiet"
              size="sm"
              press={() => void handlePreviewDir(dir)}
              disabled={previewLoading || scanningAll || scanningDir === dir}
            >
              预览
            </Button>
            <Button
              variant="secondary"
              size="sm"
              press={() => void handleScanDir(dir)}
              disabled={scanningAll || scanningDir === dir}
            >
              {scanningDir === dir ? "扫描中…" : "扫描"}
            </Button>
            <button class="dir-remove" onclick={() => void handleRemoveWatchDir(dir)} title="移除" type="button">
              <Icon name="x" size={14} />
            </button>
          </div>
        </Card>
      {/each}
    </div>
  {:else}
    <div class="s-empty">
      <Icon name="folder" size={28} />
      <span>尚未添加扫描目录</span>
    </div>
  {/if}

  <div class="lib-actions">
    <Button variant="secondary" press={() => void handleAddWatchDir()}>添加目录</Button>
    {#if settingsStore.settings.watch_dirs.length > 0}
      <Button variant="primary" press={() => void handleScanAllDirs()} disabled={scanningAll || Boolean(scanningDir)}>
        <Icon name="search" size={15} />{scanningAll ? "正在扫描…" : "扫描全部目录"}
      </Button>
    {/if}
    <Button variant="quiet" press={() => void gameStore.importGame()}>添加单个游戏…</Button>
  </div>

  {#if scanError}
    <div class="lib-banner error">{scanError}</div>
  {:else if scanNotice}
    <div class="lib-banner ok">{scanNotice}</div>
  {/if}

  {#if previewDir}
    <div class="preview-panel">
      <div class="preview-head">
        <div class="preview-title">
          <strong>目录扫描预览</strong>
          <small title={previewDir}>{previewDir}</small>
        </div>
        <div class="preview-actions">
          {#if previewCandidates.length > 0}
            <Button variant="quiet" size="sm" press={togglePreviewAll}>
              {previewSelected.size === previewCandidates.filter((c) => !c.is_duplicate).length ? "取消全选" : "全选新游戏"}
            </Button>
            <Button
              variant="primary"
              size="sm"
              press={() => void handleImportPreviewSelected()}
              disabled={importingPreview || previewSelected.size === 0}
            >
              {importingPreview ? "导入中…" : `导入选中 ${previewSelected.size}`}
            </Button>
          {/if}
          <Button variant="ghost" size="sm" press={() => { previewDir = null; previewCandidates = []; }}>关闭</Button>
        </div>
      </div>

      {#if previewLoading}
        <div class="preview-empty">正在扫描目录并识别主程序…</div>
      {:else if previewCandidates.length === 0}
        <div class="preview-empty">未在该目录中发现可导入的游戏可执行文件。</div>
      {:else}
        <div class="preview-list">
          {#each previewCandidates as item (item.exe_path)}
            <label class="preview-row" class:dup={item.is_duplicate}>
              <input
                type="checkbox"
                checked={previewSelected.has(item.exe_path)}
                disabled={item.is_duplicate}
                onchange={() => togglePreviewItem(item.exe_path)}
              />
              <span class="preview-main">
                <strong>{item.name}</strong>
                <small title={item.exe_path}>{item.exe_path}</small>
              </span>
              {#if item.engine}
                <Tag>{item.engine}</Tag>
              {/if}
              {#if item.is_duplicate}
                <Tag variant="neutral">已在库中</Tag>
              {/if}
            </label>
          {/each}
        </div>
      {/if}
    </div>
  {/if}

  <div class="s-divider"></div>
  <div class="ops-list">
    {#if platformStore.capabilities.steamIntegration}
    <div class="ops-item">
      <div class="ops-info">
        <Icon name="steam" size={18} className="ops-icon" />
        <div>
          <span class="s-label">第三方平台导入</span>
          <span class="s-desc">自动检测 Steam、WeGame、Epic、HoYoPlay、GOG、Xbox、育碧、EA、战网、拳头等本机游戏库</span>
        </div>
      </div>
      <Button variant="primary" size="sm" press={() => uiStore.currentView = "steam-import"}>打开</Button>
    </div>
    {/if}
  </div>
  {:else}
    <div class="s-empty" role="status">
      <Icon name="smartphone" size={28} />
      <span>手机版只管理游戏资料与同步数据，不扫描本机目录，也不提供 PC 平台导入。</span>
    </div>
  {/if}
</Card>

<style>
  .lib-head-row {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    padding-bottom: 10px;
    flex-wrap: wrap;
  }
  .watcher-ctrl {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .watcher-badge {
    font-size: 11px;
    color: var(--text-muted);
    letter-spacing: 0.02em;
  }
  .watcher-badge.running {
    color: var(--color-success, #81c784);
  }
  .dir-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }
  .lib-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    padding: 12px 0 4px;
  }
  .lib-banner {
    margin-top: 10px;
    padding: 9px 12px;
    font-size: 12px;
    border: 1px solid rgba(240, 237, 230, 0.09);
    border-radius: 2px;
    background: var(--bg-deep);
  }
  .lib-banner.ok {
    color: var(--text-primary);
    border-color: rgba(129, 199, 132, 0.35);
  }
  .lib-banner.error {
    color: #d48a8a;
    border-color: rgba(212, 138, 138, 0.35);
  }
  .preview-panel {
    margin-top: 14px;
    border: 1px solid rgba(240, 237, 230, 0.1);
    border-radius: 3px;
    background: var(--bg-deep);
    padding: 12px;
  }
  .preview-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    padding-bottom: 10px;
    border-bottom: 1px solid rgba(240, 237, 230, 0.08);
  }
  .preview-title {
    min-width: 0;
  }
  .preview-title strong {
    display: block;
    font-size: 13px;
    color: var(--text-primary);
    font-weight: 500;
  }
  .preview-title small {
    display: block;
    font-size: 11px;
    color: var(--text-muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 420px;
  }
  .preview-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .preview-empty {
    padding: 16px 4px 6px;
    font-size: 12px;
    color: var(--text-muted);
  }
  .preview-list {
    max-height: 260px;
    overflow: auto;
    display: flex;
    flex-direction: column;
  }
  .preview-row {
    display: grid;
    grid-template-columns: 18px minmax(0, 1fr) auto auto;
    gap: 10px;
    align-items: center;
    padding: 9px 4px;
    border-bottom: 1px solid rgba(240, 237, 230, 0.06);
    cursor: pointer;
  }
  .preview-row:last-child {
    border-bottom: 0;
  }
  .preview-row.dup {
    opacity: 0.55;
    cursor: default;
  }
  .preview-row input[type="checkbox"] {
    width: 15px;
    height: 15px;
    accent-color: var(--accent);
  }
  .preview-main {
    min-width: 0;
  }
  .preview-main strong,
  .preview-main small {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .preview-main strong {
    font-size: 13px;
    font-weight: 500;
    color: var(--text-primary);
  }
  .preview-main small {
    font-size: 11px;
    color: var(--text-muted);
    margin-top: 2px;
  }
</style>
