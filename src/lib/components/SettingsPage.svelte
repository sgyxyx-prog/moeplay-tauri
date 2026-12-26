<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { settingsStore } from "../stores/settings.svelte";
  import { uiStore } from "../stores/ui.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { THEME_PACKS, normalizeAppearance, type ThemePackId } from "../theme-packs";
  import { clearAppCache, getAppCacheStats, secretDelete, secretSet, secretStatus, setAutostart } from "../api";
  import { detectCompanionTools, setCustomLocaleEmulatorPath, type DetectedCompanionTools } from "../api/companion";
  import { wallpaperStore } from "../stores/wallpapers.svelte";
  import Button from "./ui/Button.svelte";
  import Card from "./ui/Card.svelte";
  import SegmentControl from "./ui/SegmentControl.svelte";
  import Switch from "./ui/Switch.svelte";
  import Input from "./ui/Input.svelte";
  import { readGamepadLayoutPreference, resolveConnectedPadLayouts, writeDeviceLayoutPreference, writeGamepadLayoutPreference, type GamepadLayoutPreference } from "../platform/gamepadLayout";
  import { GAMEPAD_ACTIONS, gamepadGlyphFor, readGamepadRemap, resetGamepadRemap, writeGamepadRemap, type GamepadAction } from "../platform/gamepadRemap";
  import {
    getCombinedGamepads,
    getNativeGamepadDiagnostics,
    readNativeGamepadBackgroundMode,
    setNativeGamepadBackgroundMode,
    subscribeNativeGamepads,
    type NativeGamepadDiagnostics,
    type NativeGamepadSnapshot,
  } from "../actions/a11y/nativeGamepad";
  import { gamepadTuning, type AxisSensitivity, type RepeatSpeed } from "../platform/gamepadTuning.svelte";
  import { readHandheldHintsPreference, readHandheldImmersivePreference, readHandheldKeyboardPreference, readHandheldPreference, writeHandheldHintsPreference, writeHandheldImmersivePreference, writeHandheldKeyboardPreference, writeHandheldPreference, type HandheldMode } from "../platform/handheld";
  import { setHandheldSystemBars } from "../features/handheld/api";
  import Icon from "./Icon.svelte";
  import UpdateDialog from "./UpdateDialog.svelte";
  import { PageHeader, PageShell, StateBoundary, type ViewState } from "./ui-v2";
  import ScrapeSection from "./settings/ScrapeSection.svelte";
  import LibrarySection from "./settings/LibrarySection.svelte";
  import BangumiSection from "./settings/BangumiSection.svelte";
  import PlayerSection from "./settings/PlayerSection.svelte";
  import RulesSection from "./settings/RulesSection.svelte";
  import SyncSettings from "./settings/SyncSettings.svelte";
  import "./settings/settings-shared.css";
  import { APP_VERSION } from "../app-version";
  import { orientationStore, platformStore, type OrientationMode } from "../platform";
  import { kineticStageStore } from "../features/kinetic";
  import { applyStartupWindowMode } from "../utils/startup-window-mode";
  import HandheldSettingsControlCenter from "./settings/HandheldSettingsControlCenter.svelte";
  import { displayProfile } from "../features/windows-handheld/profile.svelte";
  import { navigateTo } from "../stores/router.svelte";

  let showUpdateDialog = $state(false);
  const appVersion = APP_VERSION;
  let cacheBytes = $state(0);
  let cacheFiles = $state(0);
  let cacheBusy = $state(false);
  let resetBusy = $state(false);
  let resetArmed = $state(false);

  const orientationModes: { id: OrientationMode; label: string; icon: string }[] = [
    { id: "auto", label: "自动", icon: "smartphone" },
    { id: "portrait", label: "竖屏", icon: "smartphone" },
    { id: "landscape", label: "横屏", icon: "monitor" },
  ];

  const startupModes = [
    { id: "windowed", label: "窗口模式", icon: "square" },
    { id: "fullscreen", label: "全屏模式", icon: "maximize" },
    { id: "big-picture", label: "大屏模式", icon: "tv" },
  ];

  // 掌机/手柄偏好：localStorage 即存即用，不入后端 settings
  let gamepadLayout = $state<GamepadLayoutPreference>(readGamepadLayoutPreference());
  let handheldMode = $state<HandheldMode>(readHandheldPreference());
  let handheldHints = $state(readHandheldHintsPreference());
  let handheldKeyboard = $state(readHandheldKeyboardPreference());
  let handheldImmersive = $state(readHandheldImmersivePreference());
  const gamepadLayoutOptions = $derived([
    { value: "auto", label: i18n.t("settings.gamepad_layout.auto") },
    { value: "xbox", label: "Xbox" },
    { value: "nintendo", label: i18n.t("settings.gamepad_layout.nintendo") },
    { value: "playstation", label: "PlayStation" },
  ]);
  const handheldModeOptions = $derived([
    { value: "auto", label: i18n.t("settings.handheld.auto") },
    { value: "on", label: i18n.t("settings.handheld.on") },
    { value: "off", label: i18n.t("settings.handheld.off") },
  ]);

  function setGamepadLayout(value: string) {
    const v: GamepadLayoutPreference = value === "xbox" || value === "nintendo" || value === "playstation" ? value : "auto";
    gamepadLayout = v;
    writeGamepadLayoutPreference(v);
    uiStore.notify(i18n.t("settings.gamepad_layout_changed"), "success");
  }

  // 逐手柄布局覆盖：串流/虚拟手柄工具（UU远程 等）上报的 id 可能与真实手柄完全相同，
  // 自动识别无法区分远端实体类型，因此允许为每个已连接设备单独指定布局。
  type ConnectedPadEntry = {
    id: string;
    index: number;
    backend: string;
    layout: "xbox" | "nintendo" | "playstation";
    deviceOverride: "xbox" | "nintendo" | "playstation" | null;
  };
  type LivePadTelemetry = {
    id: string;
    backend: string;
    pressedButtons: string[];
    lx: number;
    ly: number;
    rx: number;
    ry: number;
  };
  const TESTER_BUTTON_LABELS: readonly string[] = [
    "A", "B", "X", "Y", "LB", "RB", "LT", "RT", "View", "Start", "L3", "R3", "↑", "↓", "←", "→", "Guide",
  ];
  let connectedPads = $state<ConnectedPadEntry[]>([]);
  let nativeGamepadDiag = $state<NativeGamepadDiagnostics>(getNativeGamepadDiagnostics());
  let nativeBgInput = $state<boolean>(readNativeGamepadBackgroundMode());
  let livePads = $state<LivePadTelemetry[]>([]);
  const padLayoutOptions = [
    { value: "auto", label: i18n.t("settings.gamepad_layout.auto") },
    { value: "xbox", label: "Xbox" },
    { value: "nintendo", label: i18n.t("settings.gamepad_layout.nintendo") },
    { value: "playstation", label: "PlayStation" },
  ];

  function backendLabel(raw: string | undefined): string {
    switch (raw) {
      case "xinput": return "XInput";
      case "wgi-gamepad": return "WGI";
      case "wgi-raw": return "HID/WGI";
      case "winmm": return "WinMM";
      default: return "Web";
    }
  }

  function refreshLiveGamepadTelemetry() {
    nativeGamepadDiag = getNativeGamepadDiagnostics();
    const combined = getCombinedGamepads();
    livePads = combined.map((pad) => {
      const snap = pad as Partial<NativeGamepadSnapshot>;
      const pressedButtons: string[] = [];
      const count = Math.min(pad.buttons?.length ?? 0, TESTER_BUTTON_LABELS.length);
      for (let i = 0; i < count; i += 1) {
        const b = pad.buttons[i];
        if (b && (b.pressed || (b.value ?? 0) >= 0.5)) {
          pressedButtons.push(TESTER_BUTTON_LABELS[i]);
        }
      }
      return {
        id: pad.id ?? "",
        backend: backendLabel(snap.backend),
        pressedButtons,
        lx: Number((pad.axes?.[0] ?? 0).toFixed(2)),
        ly: Number((pad.axes?.[1] ?? 0).toFixed(2)),
        rx: Number((pad.axes?.[2] ?? 0).toFixed(2)),
        ry: Number((pad.axes?.[3] ?? 0).toFixed(2)),
      };
    });
  }

  async function toggleNativeBackgroundInput(on: boolean) {
    nativeBgInput = on;
    await setNativeGamepadBackgroundMode(on);
    refreshConnectedPads();
    uiStore.notify(
      on ? "已开启串流/浮窗兼容模式（有游戏运行时会自动暂停防串台）" : "已关闭串流/浮窗兼容模式，仅前台窗口响应手柄",
      "success",
    );
  }

  function refreshConnectedPads() {
    const combined = getCombinedGamepads();
    const raw = combined.map((pad) => ({
      id: pad.id ?? "",
      index: typeof pad.index === "number" ? pad.index : 0,
      connected: pad.connected !== false,
    }));
    connectedPads = resolveConnectedPadLayouts(raw).map((pad, idx) => ({
      id: pad.id,
      index: pad.index,
      backend: backendLabel((combined[idx] as Partial<NativeGamepadSnapshot> | undefined)?.backend),
      layout: pad.layout,
      deviceOverride: pad.deviceOverride,
    }));
    refreshLiveGamepadTelemetry();
  }

  function setPadLayout(padIndex: number, value: string) {
    const pad = connectedPads[padIndex];
    if (!pad) return;
    const next: "xbox" | "nintendo" | "playstation" | null = value === "xbox" || value === "nintendo" || value === "playstation" ? value : null;
    writeDeviceLayoutPreference(pad.id, next, pad.index);
    refreshConnectedPads();
    uiStore.notify(
      next ? i18n.t("settings.gamepad_layout_device_changed") : i18n.t("settings.gamepad_layout_device_cleared"),
      "success",
    );
  }

  // ── 手柄按键绑定（重映射）──
  const ACTION_LABELS: Record<GamepadAction, string> = {
    launch: "启动 / 确认",
    back: "返回 / 取消",
    favorite: "收藏 / 搜索",
    activate: "档案 / 激活",
    pageLeft: "左翻页",
    pageRight: "右翻页",
    categoryLeft: "上一级频道",
    categoryRight: "下一级频道",
    filter: "筛选",
    start: "开始 / 大屏",
  };
  let remap = $state<Record<string, number>>({});
  let capturingAction = $state<GamepadAction | null>(null);
  let captureTimer: ReturnType<typeof setInterval> | null = null;
  let captureArmed = false;
  let lastPressed = new Set<string>();

  function remapLayout(): "xbox" | "nintendo" | "playstation" {
    return connectedPads[0]?.layout ?? (gamepadLayout === "nintendo" ? "nintendo" : "xbox");
  }

  function glyphFor(action: GamepadAction): string {
    return gamepadGlyphFor(action, remapLayout());
  }

  function syncRemap() {
    remap = { ...readGamepadRemap() } as Record<string, number>;
  }

  function stopCapture() {
    if (captureTimer) clearInterval(captureTimer);
    captureTimer = null;
    capturingAction = null;
    captureArmed = false;
    lastPressed = new Set();
  }

  function startCapture(action: GamepadAction) {
    stopCapture();
    capturingAction = action;
    captureArmed = false;
    lastPressed = new Set();
    captureTimer = setInterval(() => {
      const pads = getCombinedGamepads();
      const nowPressed = new Set<string>();
      for (const pad of pads) {
        const padIndex = typeof pad.index === "number" ? pad.index : 0;
        for (let i = 0; i < (pad.buttons?.length ?? 0); i += 1) {
          const button = pad.buttons[i];
          if (button && (button.pressed || (button.value ?? 0) >= 0.5)) {
            nowPressed.add(String(padIndex) + ":" + i);
          }
        }
      }
      if (!captureArmed) {
        // 先等所有按键松开，再捕获下一个新按下的按钮
        if (nowPressed.size === 0) captureArmed = true;
        lastPressed = nowPressed;
        return;
      }
      for (const key of nowPressed) {
        if (!lastPressed.has(key)) {
          const physical = Number(key.split(":")[1]);
          writeGamepadRemap({ ...readGamepadRemap(), [action]: physical });
          syncRemap();
          stopCapture();
          uiStore.notify(`${ACTION_LABELS[action]} → 按钮 ${physical + 1}`, "success");
          return;
        }
      }
      lastPressed = nowPressed;
    }, 50);
  }

  function resetBindings() {
    resetGamepadRemap();
    syncRemap();
    stopCapture();
    uiStore.notify(i18n.t("settings.gamepad_remap_reset_done"), "success");
  }

  // ── 手柄灵敏度（串流/远程适配）──
  let sensitivity = $state<AxisSensitivity>(gamepadTuning.sensitivity);
  let repeatSpeed = $state<RepeatSpeed>(gamepadTuning.repeatSpeed);
  const sensitivityOptions = $derived([
    { value: "loose", label: i18n.t("settings.gamepad_tuning.loose") },
    { value: "standard", label: i18n.t("settings.gamepad_tuning.standard") },
    { value: "tight", label: i18n.t("settings.gamepad_tuning.tight") },
  ]);
  const repeatSpeedOptions = $derived([
    { value: "slow", label: i18n.t("settings.gamepad_tuning.slow") },
    { value: "standard", label: i18n.t("settings.gamepad_tuning.standard") },
    { value: "fast", label: i18n.t("settings.gamepad_tuning.fast") },
  ]);

  function setSensitivity(value: string) {
    if (value === "loose" || value === "standard" || value === "tight") {
      gamepadTuning.sensitivity = value;
      sensitivity = value;
    }
  }

  function setRepeatSpeed(value: string) {
    if (value === "slow" || value === "standard" || value === "fast") {
      gamepadTuning.repeatSpeed = value;
      repeatSpeed = value;
    }
  }

  function setHandheldMode(value: string) {
    const v: HandheldMode = value === "on" || value === "off" ? value : "auto";
    handheldMode = v;
    writeHandheldPreference(v);
    uiStore.notify(i18n.t("settings.handheld_changed"), "success");
  }

  function setHandheldHints(on: boolean) {
    handheldHints = on;
    writeHandheldHintsPreference(on);
  }

  function setHandheldKeyboard(on: boolean) {
    handheldKeyboard = on;
    writeHandheldKeyboardPreference(on);
  }

  async function setHandheldImmersive(on: boolean) {
    handheldImmersive = on;
    writeHandheldImmersivePreference(on);
    if (platformStore.isAndroid) {
      try {
        await setHandheldSystemBars(on);
      } catch {
        uiStore.notify("系统栏设置将在下次进入掌机页时生效", "info");
      }
    }
  }

  const languageOptions = [
    { value: "zh", label: "中文" },
    { value: "en", label: "English" },
  ];

  let savingAutostart = $state(false);
  let aiKeyInput = $state("");
  let aiSecretConfigured = $state(false);
  let aiSecretBusy = $state(false);
  let aiSecretMessage = $state("");
  let companionTools = $state<DetectedCompanionTools>({
    locale_emulator: null,
    ntleas: null,
    magpie: null,
    luna_translator: null,
  });
  let companionScanning = $state(false);
  let customLePathInput = $state("");
  let savingLePath = $state(false);
  let activeSection = $state("settings-appearance");

  // 三态统一：设置尚未从后端加载完成时展示骨架/错误，而不是直接渲染默认值。
  const settingsViewState = $derived<ViewState>(
    settingsStore.loaded ? "ready" : settingsStore.loading ? "loading" : "error",
  );

  async function save() {
    await settingsStore.save(settingsStore.settings);
  }

  function scrollToSettings(id: string) {
    activeSection = id;
    document.getElementById(id)?.scrollIntoView({ behavior: window.matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth", block: "start" });
  }

  // 界面语言：i18n store 负责 localStorage 持久化，settings 后端同步 language 字段，
  // 与外观设置一样立即生效并在重启后保持。
  async function setInterfaceLanguage(lang: string) {
    await i18n.setLanguage(lang);
    settingsStore.setLanguage(lang);
    await save();
  }

  function formatBytes(bytes: number) {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    if (bytes < 1024 * 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
    return `${(bytes / 1024 / 1024 / 1024).toFixed(2)} GB`;
  }

  async function refreshCacheStats() {
    try {
      const stats = await getAppCacheStats();
      cacheBytes = stats.bytes;
      cacheFiles = stats.files;
    } catch {
      cacheBytes = 0;
      cacheFiles = 0;
    }
  }

  async function handleClearCache() {
    cacheBusy = true;
    try {
      const result = await clearAppCache();
      cacheBytes = 0;
      cacheFiles = 0;
      await wallpaperStore.load().catch(() => {});
      uiStore.notify(`已释放 ${formatBytes(result.bytes_freed)}，删除 ${result.files_removed} 个缓存文件`, "success");
    } catch (error) {
      uiStore.notify(`清理缓存失败：${String(error)}`, "error");
    } finally {
      cacheBusy = false;
    }
  }

  async function handleRestoreDefaults() {
    if (!resetArmed) {
      resetArmed = true;
      window.setTimeout(() => { resetArmed = false; }, 8000);
      return;
    }

    resetBusy = true;
    try {
      localStorage.clear();
      await settingsStore.restoreDefaults();
      resetArmed = false;
      uiStore.notify("已恢复默认设置；游戏库、下载、存档与账号密钥均已保留", "success");
      window.setTimeout(() => window.location.reload(), 700);
    } catch (error) {
      uiStore.notify(`恢复默认设置失败：${String(error)}`, "error");
    } finally {
      resetBusy = false;
    }
  }

  async function refreshCompanionTools() {
    companionScanning = true;
    try {
      const detected = await detectCompanionTools();
      companionTools = detected;
      if (!customLePathInput && detected.locale_emulator) {
        customLePathInput = detected.locale_emulator;
      }
    } catch {
      companionTools = {
        locale_emulator: null,
        ntleas: null,
        magpie: null,
        luna_translator: null,
      };
    } finally {
      companionScanning = false;
    }
  }

  async function saveCustomLePath() {
    savingLePath = true;
    try {
      const trimmed = customLePathInput.trim();
      await setCustomLocaleEmulatorPath(trimmed || null);
      uiStore.notify(trimmed ? "已更新 Locale Emulator 路径覆盖" : "已清除自定义 LE 路径", "success");
      await refreshCompanionTools();
    } catch (e) {
      uiStore.notify(`更新 LE 路径失败：${String(e)}`, "error");
    } finally {
      savingLePath = false;
    }
  }

  onMount(() => {
    void refreshCacheStats();
    void refreshAiSecretStatus();
    if (!platformStore.isAndroid) {
      void refreshCompanionTools();
    }
    refreshConnectedPads();
    syncRemap();
    const padTimer = setInterval(refreshConnectedPads, 1500);
    const liveTimer = setInterval(refreshLiveGamepadTelemetry, 100);
    window.addEventListener("gamepadconnected", refreshConnectedPads);
    window.addEventListener("gamepaddisconnected", refreshConnectedPads);
    const releaseNativePads = subscribeNativeGamepads(refreshConnectedPads);
    return () => {
      clearInterval(padTimer);
      clearInterval(liveTimer);
      stopCapture();
      window.removeEventListener("gamepadconnected", refreshConnectedPads);
      window.removeEventListener("gamepaddisconnected", refreshConnectedPads);
      releaseNativePads();
    };
  });

  async function setBooleanSetting(key: "ai_enabled", value: boolean) {
    await settingsStore.save({ ...settingsStore.settings, [key]: value });
  }

  async function refreshAiSecretStatus() {
    const origin = settingsStore.settings.ai_api_url.trim();
    if (!origin) {
      aiSecretConfigured = false;
      return;
    }
    try {
      aiSecretConfigured = (await secretStatus("ai_api_key", origin)).configured;
    } catch (e) {
      aiSecretConfigured = false;
      aiSecretMessage = "无法读取密钥状态: " + String(e);
    }
  }

  async function saveAiSettings() {
    await save();
    await refreshAiSecretStatus();
  }

  async function saveAiSecret() {
    const secret = aiKeyInput.trim();
    if (!secret) {
      aiSecretMessage = "请输入 API Key";
      return;
    }
    aiSecretBusy = true;
    aiSecretMessage = "";
    try {
      await save();
      const status = await secretSet("ai_api_key", secret, settingsStore.settings.ai_api_url);
      aiSecretConfigured = status.configured;
      aiKeyInput = "";
      aiSecretMessage = "API Key 已安全保存";
    } catch (e) {
      aiSecretMessage = "保存失败: " + String(e);
    } finally {
      aiSecretBusy = false;
    }
  }

  async function deleteAiSecret() {
    aiSecretBusy = true;
    aiSecretMessage = "";
    try {
      const status = await secretDelete("ai_api_key", settingsStore.settings.ai_api_url);
      aiSecretConfigured = status.configured;
      aiKeyInput = "";
      aiSecretMessage = "API Key 已删除";
    } catch (e) {
      aiSecretMessage = "删除失败: " + String(e);
    } finally {
      aiSecretBusy = false;
    }
  }

  async function toggleAutostart(enabled: boolean) {
    savingAutostart = true;
    try {
      const mode = settingsStore.settings.startup_mode ?? "fullscreen";
      const msg = await setAutostart(enabled, mode);
      await settingsStore.save({ ...settingsStore.settings, autostart_enabled: enabled, startup_mode: mode });
      uiStore.notify(msg, "success");
    } catch (e) {
      uiStore.notify("设置失败: " + String(e), "error");
    } finally {
      savingAutostart = false;
    }
  }

  async function setCloseBehavior(value: string) {
    const minimize_to_tray = value === "tray";
    await settingsStore.save({ ...settingsStore.settings, minimize_to_tray });
    uiStore.notify(minimize_to_tray ? "关闭窗口后将驻留系统托盘" : "关闭窗口后将彻底退出进程", "success");
  }

  async function setStartupMode(mode: string) {
    await settingsStore.save({ ...settingsStore.settings, startup_mode: mode });
    if (settingsStore.settings.autostart_enabled) {
      try { await setAutostart(true, mode); } catch { /* ignore */ }
    }
    // 立即对当前窗口应用，给即时反馈（dev/web 下 getCurrentWindow 会抛错，已 catch）。
    // 与启动路径共用 applyStartupWindowMode：windowed 还原成可调整大小的居中窗口，
    // 而不是 maximize——最大化的窗口无法拖拽调整大小。
    try {
      const win = getCurrentWindow();
      await applyStartupWindowMode(mode, win);
    } catch { /* 非 Tauri 环境忽略 */ }
    const label = startupModes.find((m) => m.id === mode)?.label ?? mode;
    uiStore.notify(
      mode === "big-picture" ? `已设为${label}，重启后进入大屏中心` : `启动模式已切换：${label}`,
      "success",
    );
  }

  async function updateAppearance(patch: Record<string, unknown>) {
    await settingsStore.setAppearance({ ...normalizeAppearance(settingsStore.settings.appearance), ...patch });
  }

  async function chooseThemePack(theme_pack: ThemePackId) {
    await updateAppearance({ theme_pack, fixed_wallpaper_id: undefined });
    uiStore.notify("主题包已切换", "success");
  }

  function switchWindowsHandheldMode() {
    displayProfile.update({ mode: displayProfile.enabled ? "desktop" : "handheld" });
    uiStore.setBigPicture(false);
    navigateTo("home", { focus: "none" });
  }
</script>

<PageShell as="div" width="full" scrollable={false} class="settings-v2-shell" labelledBy="settings-page-title" ariaLabel={i18n.t("settings.title")}>
  <div class="stg">
    <div class="v2-grain stg-grain" aria-hidden="true"></div>

    <PageHeader
      id="settings-page-title"
      class="stg-header"
      eyebrow="設置"
      title={i18n.t("settings.title")}
      description={i18n.t("settings.subtitle")}
    />

    {#if platformStore.isAndroid}
      <HandheldSettingsControlCenter />
    {:else}
    <div class="stg-workspace">
      <aside class="stg-index" aria-label={i18n.t("settings.title")}>
        <span>设置目录</span>
        <button type="button" class:is-active={activeSection === "settings-appearance"} onclick={() => scrollToSettings("settings-appearance")}><em>{i18n.t("settings.nav_appearance")}</em></button>
        <button type="button" class:is-active={activeSection === "settings-scrape"} onclick={() => scrollToSettings("settings-scrape")}><em>{i18n.t("settings.nav_scrape")}</em></button>
        <button type="button" class:is-active={activeSection === "settings-library"} onclick={() => scrollToSettings("settings-library")}><em>{i18n.t("settings.nav_library")}</em></button>
        <button type="button" class:is-active={activeSection === "settings-bangumi"} onclick={() => scrollToSettings("settings-bangumi")}><em>{i18n.t("settings.nav_bangumi")}</em></button>
        <button type="button" class:is-active={activeSection === "settings-player"} onclick={() => scrollToSettings("settings-player")}><em>{i18n.t("settings.nav_player")}</em></button>
        <button type="button" class:is-active={activeSection === "settings-rules"} onclick={() => scrollToSettings("settings-rules")}><em>内置源规则</em></button>
        <button type="button" class:is-active={activeSection === "settings-advanced"} onclick={() => scrollToSettings("settings-advanced")}><em>{i18n.t("settings.nav_advanced")}</em></button>
        <button type="button" class:is-active={activeSection === "settings-maintenance"} onclick={() => scrollToSettings("settings-maintenance")}><em>{i18n.t("settings.nav_maintenance")}</em></button>
        <small>{i18n.t("settings.index_hint")}</small>
      </aside>

      <main class="stg-content">
        <StateBoundary state={settingsViewState} onRetry={() => settingsStore.load()} retryLabel={i18n.t("button.retry")}>

        <!-- 外观与窗口 -->
        <span class="section-anchor" id="settings-appearance" aria-hidden="true"></span>
        <Card class="s-section" padding="lg" ariaLabel="settings-appearance">
          <div class="s-head">
            <h2 class="s-title"><Icon name="eye" size={17} className="s-title-ic" /> {i18n.t("settings.section_appearance")}<span class="s-title-sub">外観 / APPEARANCE</span></h2>
          </div>

          <div class="theme-pack-grid" aria-label="主题包">
            {#each THEME_PACKS as pack}
              <button
                class="theme-pack-card"
                class:active={normalizeAppearance(settingsStore.settings.appearance).theme_pack === pack.id}
                type="button"
                aria-pressed={normalizeAppearance(settingsStore.settings.appearance).theme_pack === pack.id}
                onclick={() => chooseThemePack(pack.id)}
              >
                <img src={pack.preview} alt="" />
                <span class="theme-pack-card__scrim"></span>
                <span class="theme-pack-card__copy"><b>{pack.label}</b></span>
              </button>
            {/each}
          </div>

          <div class="s-row">
            <div class="s-info"><span class="s-label">{i18n.t("settings.language")}</span><span class="s-desc">{i18n.t("settings.language_desc")}</span></div>
            <SegmentControl options={languageOptions} value={i18n.lang} onChange={setInterfaceLanguage} size="sm" />
          </div>

          <div class="s-row">
            <div class="s-info"><span class="s-label">电影化主视觉</span><span class="s-desc">首页 Kinetic 电影化媒体舞台；关闭或系统减弱动态时回退为静态渐变</span></div>
            <Switch checked={kineticStageStore.enabled} onchange={(e) => kineticStageStore.setEnabled((e.target as HTMLInputElement).checked)} />
          </div>

          {#if platformStore.capabilities.orientationControl}
            <div class="s-divider"></div>
            <div class="s-info" style="padding-bottom: 12px;">
              <span class="s-label">屏幕方向</span>
              <span class="s-desc">自动跟随设备，或在此设备锁定竖屏/横屏</span>
            </div>
            <div class="mode-grid orientation-grid">
              {#each orientationModes as mode}
                <Card class="mode-card {orientationStore.mode === mode.id ? 'active' : ''}" hoverable onclick={() => orientationStore.setMode(mode.id)} padding="md">
                  <div class="mode-icon"><Icon name={mode.icon} size={22} /></div>
                  <span class="mode-label">{mode.label}</span>
                </Card>
              {/each}
            </div>
            <div class="s-row" style="margin-top: 14px;">
              <div class="s-info"><span class="s-label">视频全屏自动横屏</span><span class="s-desc">退出全屏后恢复原来的方向偏好</span></div>
              <Switch checked={orientationStore.videoAutoLandscape} onchange={() => orientationStore.setVideoAutoLandscape(!orientationStore.videoAutoLandscape)} />
            </div>
          {/if}

          {#if platformStore.capabilities.desktopWindowControl}
          <div class="s-divider"></div>
          <div class="s-info" style="padding-bottom: 12px;">
            <span class="s-label">默认启动模式</span>
            <span class="s-desc">选择打开萌游时的窗口行为</span>
          </div>
          <div class="mode-grid">
            {#each startupModes as mode}
              <Card
                class="mode-card {(settingsStore.settings.startup_mode ?? 'fullscreen') === mode.id ? 'active' : ''}"
                hoverable
                onclick={() => setStartupMode(mode.id)}
                padding="md"
              >
                <div class="mode-icon">
                  <Icon name={mode.icon} size={22} />
                </div>
                <span class="mode-label">{mode.label}</span>
              </Card>
            {/each}
          </div>

          <div class="s-row windows-handheld-row">
            <div class="s-info">
              <span class="s-label">Windows 掌机体验 · 预览</span>
              <span class="s-desc">16:10 多分辨率、手柄浏览与系统中文触摸输入。开启后会记住选择。</span>
            </div>
            <button class="s-link-btn windows-handheld-toggle" type="button" aria-pressed={displayProfile.enabled} onclick={switchWindowsHandheldMode}>
              {displayProfile.enabled ? "切回原界面" : "开启新掌机模式"}
            </button>
          </div>

          <div class="s-divider"></div>
          <div class="s-row close-behavior-row">
            <div class="s-info">
              <span class="s-label">点击右上角关闭</span>
              <span class="s-desc">彻底退出，或隐藏到系统托盘</span>
            </div>
            <SegmentControl
              options={[{ value: "exit", label: "退出进程" }, { value: "tray", label: "驻留托盘" }]}
              value={settingsStore.settings.minimize_to_tray ? "tray" : "exit"}
              onChange={setCloseBehavior}
              size="sm"
            />
          </div>

          <div class="s-divider"></div>
          <div class="s-row">
            <div class="s-info">
              <span class="s-label">{i18n.t("settings.gamepad_layout")}</span>
              <span class="s-desc">{i18n.t("settings.gamepad_layout_desc")}</span>
            </div>
            <SegmentControl options={gamepadLayoutOptions} value={gamepadLayout} onChange={setGamepadLayout} size="sm" />
          </div>
          {#if connectedPads.length > 0}
            <div class="s-row">
              <div class="s-info">
                <span class="s-label">{i18n.t("settings.gamepad_layout_devices")}</span>
                <span class="s-desc">{i18n.t("settings.gamepad_layout_devices_desc")}</span>
              </div>
              <div class="s-pad-list">
                {#each connectedPads as pad, padIndex (pad.id + "#" + pad.index + "-" + padIndex)}
                  <div class="s-pad-item">
                    <span class="s-pad-name" title={pad.id}>
                      <b>{pad.id || ("槽位 " + (pad.index + 1))}</b>
                      <small>
                        {pad.backend} · 槽位 #{pad.index + 1}
                        {#if pad.deviceOverride} · 手动覆盖{/if}
                        {#if pad.layout === "nintendo"} · 任天堂{/if}
                      </small>
                    </span>
                    <SegmentControl options={padLayoutOptions} value={pad.deviceOverride ?? "auto"} onChange={(value) => setPadLayout(padIndex, value)} size="sm" />
                  </div>
                {/each}
              </div>
            </div>
          {/if}
          {#if !platformStore.isAndroid}
            <div class="s-row">
              <div class="s-info">
                <span class="s-label">串流 / 浮窗兼容模式</span>
                <span class="s-desc">兼容 UU 远程悬浮窗或第三方浮层抢占窗口焦点导致手柄无反应；有游戏运行时自动暂停防串台</span>
              </div>
              <Switch checked={nativeBgInput} onchange={(e) => void toggleNativeBackgroundInput((e.target as HTMLInputElement).checked)} />
            </div>
            <div class="s-pad-diag" data-testid="gamepad-diagnostics">
              <div class="s-pad-diag__head">
                <strong>实时手柄诊断与按键测试</strong>
                <span class="s-pad-diag__meta">
                  {nativeGamepadDiag.available
                    ? `原生多后端 (${nativeGamepadDiag.backends.join(" / ") || "XInput"})`
                    : "浏览器 Web Gamepad"}
                  · {nativeGamepadDiag.foreground === false ? "窗口未在焦点" : "输入通道就绪"}
                </span>
              </div>
              {#if livePads.length === 0}
                <p class="s-pad-diag__empty">未检测到已连接手柄；接入手柄或按任意按键即可在此实时看到按键与摇杆反馈。</p>
              {:else}
                {#each livePads as pad, idx (pad.id + idx)}
                  <div class="s-pad-diag__device">
                    <div class="s-pad-diag__title">
                      <em>{pad.backend}</em>
                      <span>{pad.id || ("手柄 #" + (idx + 1))}</span>
                    </div>
                    <div class="s-pad-diag__live">
                      <span class="s-pad-diag__axes">L({pad.lx.toFixed(2)}, {pad.ly.toFixed(2)}) · R({pad.rx.toFixed(2)}, {pad.ry.toFixed(2)})</span>
                      <div class="s-pad-diag__btns">
                        {#if pad.pressedButtons.length > 0}
                          {#each pad.pressedButtons as btnLabel}
                            <kbd class="s-pad-diag__btn active">{btnLabel}</kbd>
                          {/each}
                        {:else}
                          <span class="s-pad-diag__idle">按任意按键或拨动摇杆测试…</span>
                        {/if}
                      </div>
                    </div>
                  </div>
                {/each}
              {/if}
            </div>
          {/if}
          <div class="s-row">
            <div class="s-info">
              <span class="s-label">{i18n.t("settings.gamepad_remap")}</span>
              <span class="s-desc">{i18n.t("settings.gamepad_remap_desc")}</span>
            </div>
            <button class="s-link-btn" onclick={resetBindings}>{i18n.t("settings.gamepad_remap_reset")}</button>
          </div>
          <div class="s-remap-list">
            {#each GAMEPAD_ACTIONS as action}
              <div class="s-remap-row">
                <span class="s-remap-name">
                  <b>{ACTION_LABELS[action]}</b>
                  <small>{glyphFor(action)}</small>
                </span>
                {#if capturingAction === action}
                  <span class="s-remap-capturing">
                    {i18n.t("settings.gamepad_remap_press")}
                    <button onclick={stopCapture}>{i18n.t("settings.gamepad_remap_cancel")}</button>
                  </span>
                {:else}
                  <button class="s-remap-btn" onclick={() => startCapture(action)}>{i18n.t("settings.gamepad_remap_bind")}</button>
                {/if}
              </div>
            {/each}
          </div>
          <div class="s-row">
            <div class="s-info">
              <span class="s-label">{i18n.t("settings.gamepad_tuning")}</span>
              <span class="s-desc">{i18n.t("settings.gamepad_tuning_desc")}</span>
            </div>
          </div>
          <div class="s-row s-row-sub">
            <div class="s-info">
              <span class="s-label">{i18n.t("settings.gamepad_tuning_sensitivity")}</span>
              <span class="s-desc">{i18n.t("settings.gamepad_tuning_sensitivity_desc")}</span>
            </div>
            <SegmentControl options={sensitivityOptions} value={sensitivity} onChange={setSensitivity} size="sm" />
          </div>
          <div class="s-row s-row-sub">
            <div class="s-info">
              <span class="s-label">{i18n.t("settings.gamepad_tuning_repeat")}</span>
              <span class="s-desc">{i18n.t("settings.gamepad_tuning_repeat_desc")}</span>
            </div>
            <SegmentControl options={repeatSpeedOptions} value={repeatSpeed} onChange={setRepeatSpeed} size="sm" />
          </div>
          <div class="s-row">
            <div class="s-info">
              <span class="s-label">{i18n.t("settings.handheld")}</span>
              <span class="s-desc">{i18n.t("settings.handheld_desc")}</span>
            </div>
            <SegmentControl options={handheldModeOptions} value={handheldMode} onChange={setHandheldMode} size="sm" />
          </div>
          {#if platformStore.isAndroid}
            <div class="s-row s-row-sub">
              <div class="s-info">
                <span class="s-label">掌机沉浸式显示</span>
                <span class="s-desc">隐藏 Android 状态栏与底部导航栏，为封面网格和模拟器启动腾出完整横屏空间</span>
              </div>
              <Switch checked={handheldImmersive} onchange={(e) => void setHandheldImmersive((e.target as HTMLInputElement).checked)} />
            </div>
          {/if}
          {#if handheldMode !== "off"}
            <div class="s-row s-row-sub">
              <div class="s-info">
                <span class="s-label">{i18n.t("settings.handheld_hints")}</span>
                <span class="s-desc">{i18n.t("settings.handheld_hints_desc")}</span>
              </div>
              <Switch checked={handheldHints} onchange={(e) => setHandheldHints((e.target as HTMLInputElement).checked)} />
            </div>
            {#if platformStore.isAndroid}<div class="s-row s-row-sub">
              <div class="s-info">
                <span class="s-label">{i18n.t("settings.handheld_keyboard")}</span>
                <span class="s-desc">{i18n.t("settings.handheld_keyboard_desc")}</span>
              </div>
              <Switch checked={handheldKeyboard} onchange={(e) => setHandheldKeyboard((e.target as HTMLInputElement).checked)} />
            </div>{/if}
          {/if}
          {/if}

          {#if platformStore.isAndroid}
            <div class="s-divider"></div>
            <div class="s-info" style="padding-bottom: 12px;">
              <span class="s-label">掌机适配</span>
              <span class="s-desc">为横屏掌机提供更大的操作目标，并管理系统栏显示方式</span>
            </div>
            <div class="s-row">
              <div class="s-info">
                <span class="s-label">掌机模式</span>
                <span class="s-desc">自动识别横屏掌机，也可以强制开启或关闭</span>
              </div>
              <SegmentControl options={handheldModeOptions} value={handheldMode} onChange={setHandheldMode} size="sm" />
            </div>
            <div class="s-row s-row-sub">
              <div class="s-info">
                <span class="s-label">沉浸式显示</span>
                <span class="s-desc">进入掌机页时隐藏 Android 状态栏与底部导航栏；从边缘滑动仍可临时呼出</span>
              </div>
              <Switch checked={handheldImmersive} onchange={(e) => void setHandheldImmersive((e.target as HTMLInputElement).checked)} />
            </div>
            {#if handheldMode !== "off"}
              <div class="s-row s-row-sub">
                <div class="s-info">
                  <span class="s-label">手柄提示条常显</span>
                  <span class="s-desc">连接手柄后直接显示掌机操作提示</span>
                </div>
                <Switch checked={handheldHints} onchange={(e) => setHandheldHints((e.target as HTMLInputElement).checked)} />
              </div>
              <div class="s-row s-row-sub">
                <div class="s-info">
                  <span class="s-label">自动屏幕键盘</span>
                  <span class="s-desc">输入框聚焦时自动弹出系统键盘</span>
                </div>
                <Switch checked={handheldKeyboard} onchange={(e) => setHandheldKeyboard((e.target as HTMLInputElement).checked)} />
              </div>
            {/if}
          {/if}

        </Card>

        <!-- 数据刮削 / 库与导入 / Bangumi / 播放器 / 同步：拆分为 settings/ 子组件 -->
        <ScrapeSection />
        <LibrarySection />
        <BangumiSection />
        <PlayerSection />
        <RulesSection />
        <SyncSettings />

        <!-- 系统与实验功能 -->
        <span class="section-anchor" id="settings-advanced" aria-hidden="true"></span>
        <Card class="s-section" padding="lg" ariaLabel="settings-advanced">
          <div class="s-head">
            <h2 class="s-title"><Icon name="toolbox" size={17} className="s-title-ic" /> {i18n.t("settings.section_advanced")}<span class="s-title-sub">実験</span></h2>
          </div>

          <div class="src-item">
            <div class="src-info">
              <span class="src-name">启用 AI 增强</span>
              <span class="src-desc">使用大语言模型辅助刮削和补全</span>
            </div>
            <Switch checked={settingsStore.settings.ai_enabled} onchange={(e) => setBooleanSetting("ai_enabled", (e.target as HTMLInputElement).checked)} />
          </div>
          {#if settingsStore.settings.ai_enabled}
            <div class="ai-form">
              <label class="ai-field">
                <span class="ai-label">API 地址</span>
                <Input
                  bind:value={settingsStore.settings.ai_api_url}
                  onblur={saveAiSettings}
                  placeholder="https://api.openai.com/v1/chat/completions"
                />
              </label>
              <div class="ai-field">
                <span class="ai-label">API Key · {aiSecretConfigured ? "已配置" : "未配置"}</span>
                <Input
                  type="password"
                  bind:value={aiKeyInput}
                  autocomplete="off"
                  placeholder={aiSecretConfigured ? "输入新 Key 以替换" : "sk-..."}
                />
                <div class="ai-secret-actions">
                  <Button size="sm" variant="secondary" press={saveAiSecret} disabled={aiSecretBusy || !aiKeyInput.trim()}>
                    {aiSecretBusy ? "处理中" : "安全保存"}
                  </Button>
                  {#if aiSecretConfigured}
                    <Button size="sm" variant="ghost" press={deleteAiSecret} disabled={aiSecretBusy}>删除 Key</Button>
                  {/if}
                  {#if aiSecretMessage}<span class="ai-secret-message">{aiSecretMessage}</span>{/if}
                </div>
              </div>
              <label class="ai-field">
                <span class="ai-label">模型</span>
                <Input
                  bind:value={settingsStore.settings.ai_model}
                  onblur={save}
                  placeholder="gpt-4o-mini"
                />
              </label>
            </div>
          {/if}

          {#if platformStore.capabilities.autostart}
            <div class="s-divider"></div>
            <div class="src-item">
            <div class="src-info">
              <span class="src-name">开机自启动</span>
              <span class="s-desc">系统启动时自动打开萌游</span>
            </div>
            <Switch
              checked={settingsStore.settings.autostart_enabled ?? false}
              onchange={(e) => toggleAutostart((e.target as HTMLInputElement).checked)}
              disabled={savingAutostart}
            />
            </div>
          {/if}

          <div class="s-divider"></div>
          <div class="src-item">
            <div class="src-info">
              <span class="src-name">伴生工具路径检测</span>
              <span class="s-desc">自动识别 Locale Emulator、NTLEAS、Magpie 与 LunaTranslator</span>
            </div>
            <Button size="sm" variant="secondary" press={refreshCompanionTools} loading={companionScanning}>
              <Icon name="refresh" size={14} /> 重新检测
            </Button>
          </div>
          <div class="companion-list" aria-label="伴生工具状态">
            {#each [
              { name: "Locale Emulator", path: companionTools.locale_emulator },
              { name: "NTLEAS", path: companionTools.ntleas },
              { name: "Magpie", path: companionTools.magpie },
              { name: "LunaTranslator", path: companionTools.luna_translator },
            ] as tool (tool.name)}
              <div class="companion-row">
                <span class="companion-name">
                  <i class="companion-dot" class:is-found={Boolean(tool.path)} aria-hidden="true"></i>
                  {tool.name}
                </span>
                <span class="companion-state" class:is-found={Boolean(tool.path)} title={tool.path ?? undefined}>
                  {tool.path ?? "未检测到"}
                </span>
              </div>
            {/each}
          </div>
          <div class="ai-form">
            <div class="ai-field">
              <span class="ai-label">自定义路径</span>
              <Input
                bind:value={customLePathInput}
                placeholder="LEProc.exe 路径（留空恢复自动检测）"
              />
              <div class="ai-secret-actions">
                <Button size="sm" variant="secondary" press={saveCustomLePath} loading={savingLePath}>
                  保存 LE 路径
                </Button>
              </div>
            </div>
          </div>

        </Card>

        <!-- 维护与更新 -->
        <span class="section-anchor" id="settings-maintenance" aria-hidden="true"></span>
        <Card class="s-section" padding="lg" ariaLabel="settings-maintenance">
          <div class="s-head">
            <h2 class="s-title"><Icon name="refresh" size={17} className="s-title-ic" /> {i18n.t("settings.section_maintenance")}<span class="s-title-sub">保守</span></h2>
          </div>
          <p class="s-note">清理可重建文件或恢复界面偏好，不会删除游戏库、下载内容、存档和安全存储的账号密钥。</p>

          <div class="maintenance-grid">
            <article class="maintenance-card">
              <div class="maintenance-copy">
                <span class="maintenance-kicker">可安全重建</span>
                <strong>{formatBytes(cacheBytes)}</strong>
                <small>{cacheFiles} 个缩略图、番剧封面代理及在线壁纸缓存文件</small>
              </div>
              <Button variant="secondary" size="sm" press={handleClearCache} loading={cacheBusy}>
                <Icon name="trash" size={14} /> 清除缓存
              </Button>
            </article>

            <article class="maintenance-card maintenance-card--danger">
              <div class="maintenance-copy">
                <span class="maintenance-kicker">仅恢复偏好</span>
                <strong>恢复初始化设置</strong>
                <small>重置主题、窗口、来源、播放器与实验设置；再次点击确认，8 秒后自动取消。</small>
              </div>
              <Button class={resetArmed ? "danger-action is-armed" : "danger-action"} variant="ghost" size="sm" press={handleRestoreDefaults} loading={resetBusy}>
                <Icon name={resetArmed ? "info" : "refresh"} size={14} /> {resetArmed ? "确认恢复默认" : "恢复默认设置"}
              </Button>
            </article>
          </div>

          <div class="s-divider"></div>
          <div class="about-block">
            <div class="about-name">
              <span class="about-brand">萌游</span>
              <span class="about-ver">v{appVersion}</span>
              {#if platformStore.capabilities.desktopUpdater}
                <span class="update-badge"><i></i> 已启用签名自动更新</span>
              {:else}
                <span class="update-badge"><i></i> Android 手机版</span>
              {/if}
            </div>
            {#if platformStore.capabilities.desktopUpdater}
              <div class="about-update-copy">官方正式版启动后自动检查更新；下载包与签名校验通过后才会安装。</div>
              <Button variant="ghost" size="sm" press={() => showUpdateDialog = true}>
                <Icon name="download" size={14} /> 立即检查更新
              </Button>
            {:else}
              <div class="about-update-copy">手机版更新通过新的 Android 安装包完成，不调用 Windows 桌面更新器。</div>
            {/if}
          </div>
        </Card>

        </StateBoundary>
      </main>
    </div>
    {/if}
  </div>
</PageShell>

{#if platformStore.capabilities.desktopUpdater}
  <UpdateDialog bind:open={showUpdateDialog} />
{/if}

<style>
  .windows-handheld-row { gap: 16px; flex-wrap: wrap; }
  .windows-handheld-toggle { min-height: 44px; padding: 8px 16px; white-space: nowrap; }
  :global(.settings-v2-shell) { height: 100%; }
  :global(.settings-v2-shell .v2-page-shell__inner) { height: 100%; padding: 0; }

  .stg {
    position: relative;
    height: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    color: var(--text-primary);
  }

  /* Halftone grain background layer (utility class lives in tokens-v2.css). */
  .stg-grain { position: absolute; inset: 0; z-index: 0; }

  :global(.stg-header) {
    position: relative;
    z-index: 1;
    width: 100%;
    max-width: 1200px;
    margin: 0 auto;
    padding: 32px 32px 20px;
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }
  :global(.stg-header .v2-page-header__title) {
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: clamp(1.65rem, 2.6vw, 2.25rem);
    font-weight: 500;
    letter-spacing: -0.015em;
  }
  :global(.stg-header .v2-page-header__eyebrow) {
    font-family: var(--v2-font-body, var(--font-ui));
    font-size: 11px;
    font-weight: 400;
    letter-spacing: 0.12em;
    color: var(--text-dim);
  }

  /* ── Wide settings workspace ── */
  .stg-workspace {
    position: relative;
    z-index: 1;
    flex: 1;
    min-height: 0;
    width: 100%;
    max-width: 1200px;
    margin: 0 auto;
    padding: 0 32px 48px;
    display: grid;
    grid-template-columns: 196px minmax(0, 1fr);
    gap: 48px;
    overflow: hidden;
  }
  .stg-index {
    align-self: start;
    position: sticky;
    top: 0;
    display: grid;
    gap: 2px;
    padding-top: 28px;
  }
  .stg-index > span {
    padding: 0 0 12px 12px;
    color: var(--text-dim);
    font-family: var(--v2-font-body, var(--font-ui));
    font-size: 11px;
    font-weight: 500;
    letter-spacing: 0.08em;
  }
  .stg-index button {
    width: 100%;
    display: flex;
    align-items: center;
    min-height: 36px;
    padding: 0 8px 0 12px;
    border: 0;
    border-left: 1px solid var(--border);
    border-radius: 0;
    background: transparent;
    color: var(--text-muted);
    text-align: left;
    cursor: pointer;
    transition: border-color 0.18s ease, color 0.18s ease;
  }
  .stg-index button:hover,
  .stg-index button:focus-visible,
  .stg-index button.is-active {
    border-left-color: var(--text-primary);
    color: var(--text-primary);
    background: transparent;
    outline: 0;
  }
  .stg-index em {
    font-family: var(--v2-font-body, var(--font-ui));
    font-size: 13px;
    font-weight: 400;
    font-style: normal;
    line-height: 1.2;
  }
  .stg-index button.is-active em { font-weight: 500; }
  .stg-index small {
    margin-top: 20px;
    padding-left: 12px;
    color: var(--text-dim);
    font-size: 11px;
    line-height: 1.6;
  }
  .stg-content {
    min-height: 0;
    overflow-y: auto;
    width: 100%;
    padding: 0 2px 64px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    scroll-behavior: smooth;
  }
  :global(.stg-content > .ui-card.s-section:first-of-type) {
    border-top: 0;
    padding-top: 28px;
  }

  /* ── Startup / orientation mode cards ── */
  .mode-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 12px;
  }
  :global(.mode-card.ui-card) {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 20px 14px;
    text-align: center;
    border: 1px solid var(--border);
    border-radius: 2px;
    background: transparent;
    box-shadow: none;
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
    clip-path: none;
    color: var(--text-secondary);
    font-family: var(--v2-font-body, var(--font-ui));
    transition: border-color 0.18s ease, color 0.18s ease;
  }
  :global(.mode-card.ui-card:hover) {
    border-color: var(--border-hover, var(--border));
    background: transparent;
    box-shadow: none;
    transform: none;
  }
  :global(.mode-card.ui-card:active) { transform: none; }
  :global(.mode-card.ui-card.active) {
    border-color: var(--text-primary);
    background: transparent;
    color: var(--text-primary);
    box-shadow: none;
  }
  .mode-icon {
    width: 36px;
    height: 36px;
    display: grid;
    place-items: center;
    border-radius: 2px;
    background: transparent;
    color: var(--text-muted);
    transition: color 0.18s ease, background 0.18s ease;
  }
  :global(.mode-card.active) .mode-icon {
    background: var(--text-primary);
    color: var(--bg-deep);
  }
  .mode-label { font-size: 13px; font-weight: 500; }

  /* ── AI form ── */
  .ai-form {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding-top: 16px;
  }
  .ai-field {
    display: grid;
    grid-template-columns: 96px minmax(0, 1fr);
    gap: 14px;
    align-items: center;
  }
  .ai-label {
    font-size: 12.5px;
    color: var(--text-muted);
    font-weight: 500;
  }
  .ai-secret-actions {
    grid-column: 2;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
  }
  .ai-secret-message {
    color: var(--text-muted);
    font-size: 12px;
  }

  /* ── Companion tools status list ── */
  .companion-list {
    display: flex;
    flex-direction: column;
    margin-top: 4px;
    border-top: 1px solid var(--border);
  }
  .companion-row {
    display: grid;
    grid-template-columns: 160px minmax(0, 1fr);
    gap: 16px;
    align-items: center;
    padding: 11px 0;
    border-bottom: 1px solid var(--border);
  }
  .companion-name {
    display: inline-flex;
    align-items: center;
    gap: 9px;
    font-size: 12.5px;
    font-weight: 500;
    color: var(--text-primary);
    white-space: nowrap;
  }
  .companion-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    border: 1px solid var(--text-dim);
    background: transparent;
    flex-shrink: 0;
  }
  .companion-dot.is-found {
    border-color: var(--color-success);
    background: var(--color-success);
    opacity: 0.8;
  }
  .companion-state {
    font-size: 12px;
    color: var(--text-dim);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .companion-state.is-found {
    font-family: var(--font-mono);
    color: var(--text-secondary);
  }

  /* ── Maintenance ── */
  .maintenance-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 28px; margin-top: 18px; }
  .maintenance-card {
    min-height: 140px;
    padding: 20px 0 8px;
    border: 0;
    border-top: 1px solid var(--border);
    border-radius: 0;
    background: transparent;
    box-shadow: none;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: space-between;
    gap: 18px;
  }
  .maintenance-card--danger { border-top-color: color-mix(in srgb, var(--color-error) 40%, var(--border)); }
  .maintenance-copy { display: flex; flex-direction: column; align-items: flex-start; gap: 6px; }
  .maintenance-copy strong {
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: 22px;
    font-weight: 500;
    color: var(--text-primary);
    letter-spacing: -0.01em;
  }
  .maintenance-copy small { color: var(--text-muted); font-size: 12px; line-height: 1.6; max-width: 38ch; }
  .maintenance-kicker { color: var(--text-dim); font-size: 11px; font-weight: 500; letter-spacing: 0.04em; }
  :global(.danger-action.is-armed) {
    border-color: var(--color-error) !important;
    color: var(--color-error) !important;
    background: transparent !important;
  }
  .update-badge {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0;
    border: 0;
    border-radius: 0;
    background: transparent;
    color: var(--text-muted);
    font-size: 11.5px;
    font-weight: 400;
  }
  .update-badge i {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--color-success);
    opacity: 0.78;
    box-shadow: none;
  }
  .about-update-copy { color: var(--text-muted); font-size: 12px; line-height: 1.6; max-width: 58ch; }

  /* ── About ── */
  .about-block { display: flex; flex-direction: column; gap: 10px; padding: 6px 0 0; }
  .about-name { display: flex; align-items: baseline; flex-wrap: wrap; gap: 12px; }
  .about-brand {
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: 20px;
    font-weight: 500;
    letter-spacing: 0.03em;
    color: var(--text-primary);
  }
  :global(.about-ver) {
    font-family: var(--font-mono);
    font-size: 11.5px;
    font-weight: 400;
    color: var(--text-dim);
  }

  /* ── Theme pack cards ── */
  .theme-pack-grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 14px; margin: 10px 0 22px; }
  .theme-pack-card {
    position: relative;
    min-height: 140px;
    overflow: hidden;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 2px;
    background: var(--bg-card);
    color: #f0ede6;
    cursor: pointer;
    text-align: left;
    box-shadow: none;
    transition: border-color 0.18s ease, outline-color 0.18s ease;
  }
  .theme-pack-card:hover { border-color: var(--border-hover); transform: none; }
  .theme-pack-card.active {
    border-color: var(--text-primary);
    outline: 1px solid var(--text-primary);
    outline-offset: 2px;
    box-shadow: none;
  }
  .theme-pack-card:focus-visible { outline: 1px solid var(--text-primary); outline-offset: 2px; box-shadow: none; }
  .theme-pack-card img, .theme-pack-card__scrim { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .theme-pack-card__scrim { background: linear-gradient(0deg, rgba(8, 8, 9, 0.86), rgba(8, 8, 9, 0.08) 72%); }
  .theme-pack-card__copy { position: absolute; left: 14px; right: 14px; bottom: 12px; display: flex; flex-direction: column; gap: 3px; }
  .theme-pack-card__copy b { font-size: 13.5px; font-weight: 500; letter-spacing: 0.03em; }

  /* ── Per-device gamepad layout ── */
  .s-link-btn {
    border: 0;
    border-bottom: 1px solid var(--border-hover, var(--border));
    border-radius: 0;
    padding: 2px 0;
    color: var(--text-secondary);
    background: transparent;
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
    transition: color 0.15s ease, border-color 0.15s ease;
  }
  .s-link-btn:hover { color: var(--text-primary); border-bottom-color: var(--text-primary); }
  .s-remap-list {
    display: flex;
    flex-direction: column;
    gap: 0;
    width: 100%;
    max-width: 520px;
    min-width: 0;
    border-top: 1px solid var(--border);
    margin: 4px 0 8px;
  }
  .s-remap-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 0;
    border: 0;
    border-bottom: 1px solid var(--border);
    border-radius: 0;
    background: transparent;
  }
  .s-remap-name { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .s-remap-name b { font-size: 12.5px; font-weight: 500; color: var(--text-primary); }
  .s-remap-name small {
    padding: 0;
    border: 0;
    border-radius: 0;
    color: var(--text-dim);
    font: 500 11px var(--font-mono);
  }
  .s-remap-capturing { display: flex; align-items: center; gap: 10px; color: var(--text-primary); font-size: 12px; }
  .s-remap-capturing button, .s-remap-btn {
    border: 1px solid var(--border);
    border-radius: 2px;
    padding: 4px 12px;
    color: var(--text-secondary);
    background: transparent;
    font-size: 11.5px;
    cursor: pointer;
    transition: color 0.15s ease, border-color 0.15s ease;
  }
  .s-remap-capturing button:hover, .s-remap-btn:hover {
    color: var(--text-primary);
    border-color: var(--text-primary);
  }
  .s-row-sub { margin-left: 24px; border-bottom-color: var(--border); }
  .s-row-sub .s-label { font-size: 13px; }
  .s-pad-list { display: flex; flex-direction: column; gap: 0; width: min(46vw, 460px); min-width: 0; border-top: 1px solid var(--border); }
  .s-pad-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 0;
    border: 0;
    border-bottom: 1px solid var(--border);
    border-radius: 0;
    background: transparent;
  }
  .s-pad-name { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .s-pad-name b { overflow: hidden; font-size: 12.5px; font-weight: 500; color: var(--text-primary); text-overflow: ellipsis; white-space: nowrap; }
  .s-pad-name small { color: var(--text-muted); font-size: 11px; }
  .s-pad-diag {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px 14px;
    margin: 4px 0 10px;
    border: 1px solid var(--border);
    border-radius: 3px;
    background: color-mix(in srgb, var(--bg-card) 75%, transparent);
  }
  .s-pad-diag__head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px; }
  .s-pad-diag__head strong { font-size: 12.5px; font-weight: 600; color: var(--text-primary); }
  .s-pad-diag__meta { font: 500 11px var(--font-mono); color: var(--text-muted); }
  .s-pad-diag__empty { margin: 0; font-size: 12px; color: var(--text-muted); }
  .s-pad-diag__device { display: flex; flex-direction: column; gap: 6px; padding-top: 8px; border-top: 1px solid var(--border); }
  .s-pad-diag__title { display: flex; align-items: center; gap: 8px; min-width: 0; }
  .s-pad-diag__title em { flex: 0 0 auto; padding: 1px 6px; border-radius: 2px; background: color-mix(in srgb, var(--accent) 18%, transparent); color: var(--text-primary); font: 600 10px var(--font-mono); font-style: normal; }
  .s-pad-diag__title span { overflow: hidden; font-size: 12px; color: var(--text-secondary); text-overflow: ellipsis; white-space: nowrap; }
  .s-pad-diag__live { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px; }
  .s-pad-diag__axes { font: 500 11px var(--font-mono); color: var(--text-muted); }
  .s-pad-diag__btns { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
  .s-pad-diag__btn.active { padding: 2px 8px; border: 1px solid var(--accent); border-radius: 2px; background: color-mix(in srgb, var(--accent) 26%, transparent); color: var(--text-primary); font: 700 11px var(--font-mono); }
  .s-pad-diag__idle { font-size: 11.5px; color: var(--text-dim); }

  /* ── Responsive ── */
  @media (max-width: 720px) {
    .s-pad-list { width: 100%; }
    .s-remap-list { width: 100%; }
    .companion-row { grid-template-columns: 1fr; gap: 4px; }
    .maintenance-grid { grid-template-columns: 1fr; }
    .mode-grid { grid-template-columns: 1fr; }
    .ai-field { grid-template-columns: 1fr; }
    .ai-secret-actions { grid-column: 1; }
    .stg-content { padding: 8px 16px 48px; }
    :global(.stg-header) { padding: 20px 16px 14px; }
  }
  @media (max-width: 760px) { .theme-pack-grid { grid-template-columns: 1fr; } .theme-pack-card { min-height: 120px; } }
  @media (max-width: 980px) {
    .stg-workspace { grid-template-columns: 1fr; padding-inline: 18px; gap: 16px; }
    .stg-index { position: static; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 4px 12px; padding: 16px 0 0; }
    .stg-index > span, .stg-index small { grid-column: 1 / -1; }
    .stg-index button { padding-inline: 10px; }
    :global(.stg-header) { padding-inline: 18px; }
  }
  @media (max-width: 620px) { .stg-index { grid-template-columns: repeat(2, minmax(0, 1fr)); } .stg-workspace { padding-inline: 12px; } :global(.stg-header) { padding-inline: 12px; } }

  /* ── Reduced motion ── */
  @media (prefers-reduced-motion: reduce) {
    .stg-index button, .theme-pack-card, .mode-icon, .s-link-btn, .s-remap-btn, .s-remap-capturing button { transition: none; }
    :global(.mode-card.ui-card) { transition: none; }
    .stg-content { scroll-behavior: auto; }
  }
  :global([data-motion="reduce"]) .stg-index button,
  :global([data-motion="reduce"]) .theme-pack-card,
  :global([data-motion="reduce"]) .mode-icon,
  :global([data-motion="reduce"]) .s-link-btn,
  :global([data-motion="reduce"]) .s-remap-btn,
  :global([data-motion="reduce"]) .s-remap-capturing button { transition: none; }
  :global([data-motion="reduce"] .mode-card.ui-card) { transition: none; }
  :global([data-motion="reduce"]) .stg-content { scroll-behavior: auto; }
</style>
