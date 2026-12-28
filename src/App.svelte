<script lang="ts">
  import { onMount } from "svelte";
  import { fade } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import { shortcut } from "@svelte-put/shortcut";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { LogicalSize } from "@tauri-apps/api/dpi";
  import { onBackButtonPress } from "@tauri-apps/api/app";
  import { listen as tauriListen } from "@tauri-apps/api/event";
  import { invoke as tauriInvoke } from "@tauri-apps/api/core";
  import { gameStore } from "./lib/stores/games.svelte";
  import { settingsStore } from "./lib/stores/settings.svelte";
  import { uiStore } from "./lib/stores/ui.svelte";
  import { continueStore } from "./lib/stores/continue.svelte";
  import SwitchHome from "./lib/components/switch/SwitchHome.svelte";
  import { GlobalTopNavigation, MobileAppShell } from "./lib/shell";
  import Notifications from "./lib/components/Notifications.svelte";
  import WallpaperStage from "./lib/components/WallpaperStage.svelte";
  import GamepadHintBar from "./lib/components/GamepadHintBar.svelte";
  import WorkspaceFocusToggle from "./lib/components/WorkspaceFocusToggle.svelte";
  import Icon from "./lib/components/Icon.svelte";
  import { Drawer } from "./lib/components/ui-v2";
  import { loadGamepadApi } from "./lib/actions/a11y/gamepadFacade";
  import type { GamepadInputMode } from "./lib/actions/a11y/gamepadFocus";
  import { DOCK_ITEMS, PRIMARY_CONTENT_VIEWS, TOOL_ITEMS, getViewLabel } from "./lib/nav";
  import { buildShortcutParameter, type ShortcutActions } from "./lib/shortcuts";
  import {
    closeOverlay,
    focusCurrentRouteSearch,
    handleBackNavigation,
    initRouter,
    navigateTo,
    openOverlay,
  } from "./lib/stores/router.svelte";
  import { motionStore } from "./lib/stores/motion.svelte";
  import { createJobsStore } from "./lib/features/jobs/store";
  import { invokeCmd } from "./lib/api/core";
  import { startImportWatcher } from "./lib/api/settings";
  import { checkAndUpdateRules } from "./lib/api/rules";
  import { wallpaperStore } from "./lib/stores/wallpapers.svelte";
  import { workspaceFocusStore } from "./lib/stores/workspaceFocus.svelte";
  import { nativeFullscreenHealthy, reassertNativeFullscreen } from "./lib/utils/window-fullscreen";
  import { applyStartupWindowMode } from "./lib/utils/startup-window-mode";
  import { isViewSupportedOnPlatform, orientationStore, platformStore } from "./lib/platform";
  import {
    installHandheldWatcher,
    onHandheldPrefsChanged,
    readHandheldHintsPreference,
    readHandheldImmersivePreference,
  } from "./lib/platform/handheld";
  import { setHandheldSystemBars } from "./lib/features/handheld/api";
  import { resolveConnectedPadLayouts, type ConnectedPadLike } from "./lib/platform/gamepadLayout";
  import { paletteStore } from "./lib/features/palette/store.svelte";
  import HandheldKeyboardOverlay from "./lib/components/HandheldKeyboardOverlay.svelte";
  import HandheldRouteShell, { type HandheldRouteId } from "./lib/features/handheld/HandheldRouteShell.svelte";
  import { displayProfile } from "./lib/features/windows-handheld/profile.svelte";

  const TOOLS_DRAWER_ID = "tools-drawer";
  const SHORTCUT_HELP_OVERLAY_ID = "shortcut-help";
  const SCRAPE_OVERLAY_ID = "scrape-dialog";
  const UPDATE_OVERLAY_ID = "update-dialog";

  continueStore.start();
  // 迷你置顶播放窗（#mini）：只渲染迷你播放器，跳过主壳与重型初始化
  const isMiniWindow = $state(typeof window !== "undefined" && window.location.hash.startsWith("#mini"));
  const isAndroid = $derived(platformStore.isAndroid);
  const isWindowsHandheld = $derived(displayProfile.enabled);
  const isBigPicture = $derived(uiStore.bigPictureActive && !isAndroid && !isWindowsHandheld);
  const isMediaView = $derived(isAndroid && (uiStore.currentView === "anime" || uiStore.currentView === "comic" || uiStore.currentView === "novel"));
  // Android 所有非媒体路由都使用统一掌机外壳；媒体播放/阅读页由各自的沉浸式媒体壳接管。
  // 旧 handheld hash 仍走统一首页并在路由 effect 中归一化。
  const isHandheldView = $derived(isAndroid && !isMediaView);
  const isHandheldUtilityView = $derived(isHandheldView && uiStore.currentView !== "home" && uiStore.currentView !== "handheld");
  const handheldRouteActive = $derived<HandheldRouteId>(
    uiStore.currentView === "game-library" || uiStore.currentView === "game-detail" || uiStore.currentView === "handheld-import"
      ? "game-library"
      : uiStore.currentView === "settings" ? "settings"
      : uiStore.currentView === "anime" ? "anime"
      : uiStore.currentView === "comic" ? "comic"
      : uiStore.currentView === "novel" ? "novel"
      : uiStore.currentView === "home" || uiStore.currentView === "handheld" ? "home"
      : "more",
  );
  const handheldRouteTitle = $derived(getViewLabel(uiStore.currentView));
  const toolsDrawerOpen = $derived(uiStore.drawerOpen && uiStore.drawerView === "tools");
  const managementViews = new Set(["scraper","tasks","sources","downloads","backup","stats","diagnostics","settings","steam-import","emulator"]);
  const wallpaperSurface = $derived(managementViews.has(uiStore.currentView) ? "management" : uiStore.currentView === "game-detail" ? "immersive" : "browse");
  let isWindowFullscreen = $state(false);
  let gamepadInputMode = $state<GamepadInputMode>("keyboard");
  let gamepadConnected = $state(false);
  let gamepadLabel = $state("");
  let gamepadPads = $state<{ label: string; layout: "xbox" | "nintendo" | "playstation" }[]>([]);
  let handheldActive = $state(false);
  let handheldHintsAlways = $state(readHandheldHintsPreference());
  let handheldImmersive = $state(readHandheldImmersivePreference());
  let androidStartupNormalized = $state(false);

  function applyAndroidSystemBars() {
    if (platformStore.isAndroid) {
      void setHandheldSystemBars(readHandheldImmersivePreference()).catch(() => {});
    }
  }

  const workspaceFocusAvailable = $derived(workspaceFocusStore.supports(uiStore.currentView));
  const workspaceFocusEnabled = $derived(workspaceFocusStore.isEnabled(uiStore.currentView));
  const taskBadgeStore = createJobsStore();
  let taskActiveCount = $state(0);
  let taskFailedCount = $state(0);
  const unsubscribeTaskBadge = taskBadgeStore.subscribe((snapshot) => {
    taskActiveCount = snapshot.counts.active;
    taskFailedCount = snapshot.counts.failed;
  });

  const TOOL_VIEWS = new Set(TOOL_ITEMS.map(item => item.view));
  const TOOL_SUBTITLES: Record<string, string> = {
    continue: "续玩与统一媒体时间线",
    discovery: "跨源搜索、推荐与合集",
    scraper: "多站点补齐封面与资料",
    tasks: "下载、同步与后台队列",
    sources: "内置源状态与健康度",
    downloads: "断点续传与离线资源",
    backup: "本地快照与云端存档",
    stats: "时长趋势与完成分布",
    "steam-import": "导入 Steam / 本地库",
    emulator: "扫描掌机与模拟器 ROM",
    diagnostics: "环境自检与脱敏日志",
  };
  const isToolView = $derived(TOOL_VIEWS.has(uiStore.currentView));

  function appWindow() {
    if (typeof window === "undefined" || !(window as any).__TAURI_INTERNALS__) return null;
    try {
      return getCurrentWindow();
    } catch {
      return null;
    }
  }

  function openToolsDrawer() {
    uiStore.openDrawer("tools");
    openOverlay(
      { id: TOOLS_DRAWER_ID, kind: "drawer", returnFocusKey: "system-dock-tools" },
      () => uiStore.closeDrawer(),
    );
  }

  function closeToolsDrawer() {
    uiStore.closeDrawer();
    closeOverlay(TOOLS_DRAWER_ID);
  }

  function toggleToolsDrawer() {
    if (toolsDrawerOpen) closeToolsDrawer();
    else openToolsDrawer();
  }

  function setShortcutHelp(open: boolean) {
    showShortcutHelp = open;
    if (open) {
      openOverlay(
        { id: SHORTCUT_HELP_OVERLAY_ID, kind: "dialog" },
        () => { showShortcutHelp = false; },
      );
    } else {
      closeOverlay(SHORTCUT_HELP_OVERLAY_ID);
    }
  }

  function pickDock(view: string) {
    if (view === "__bigpicture") {
      if (isAndroid) return;
      closeToolsDrawer();
      uiStore.setBigPicture(true);
      return;
    }
    if (view === "__tools") {
      toggleToolsDrawer();
      return;
    }
    closeToolsDrawer();
    if (view === "home") gameStore.quickFilter = null;
    navigateTo(view);
  }

  function pickTool(view: string) {
    closeToolsDrawer();
    navigateTo(view);
  }

  function toggleWorkspaceFocus() {
    if (!workspaceFocusAvailable) return;
    const enabled = workspaceFocusStore.toggle(uiStore.currentView);
    uiStore.notify(enabled ? "已进入专注模式；按 View 或右下角“退出专注”恢复" : "已退出专注模式", "info");
    requestAnimationFrame(() => {
      const active = document.activeElement;
      if (active instanceof HTMLElement && active.getClientRects().length === 0) {
        visibleNavigationTarget(uiStore.currentView)?.focus({ preventScroll: true });
      }
    });
  }

  let combinedGamepadsReader: (() => ArrayLike<ConnectedPadLike | null>) | null = null;

  function refreshGamepadConnection() {
    let rawPads: ArrayLike<ConnectedPadLike | null> | null = null;
    if (combinedGamepadsReader) {
      rawPads = combinedGamepadsReader();
    } else if (typeof navigator !== "undefined" && typeof navigator.getGamepads === "function") {
      rawPads = navigator.getGamepads();
    }
    if (!rawPads) {
      gamepadConnected = false;
      gamepadLabel = "";
      gamepadPads = [];
      return;
    }
    const pads = resolveConnectedPadLayouts(rawPads);
    gamepadConnected = pads.length > 0;
    gamepadLabel = pads[0]?.id ?? "";
    gamepadPads = pads.map((pad) => ({ label: pad.id, layout: pad.layout }));
  }

  function gamepadNavigationRoot(): ParentNode {
    const dialogs = Array.from(document.querySelectorAll<HTMLElement>("[aria-modal='true']"))
      .filter((dialog) => {
        const style = getComputedStyle(dialog);
        const rect = dialog.getBoundingClientRect();
        return style.display !== "none" && style.visibility !== "hidden" && rect.width > 0 && rect.height > 0;
      });
    return dialogs.at(-1) ?? document.querySelector("[data-testid='app-shell']") ?? document;
  }

  function visibleNavigationTarget(view: string): HTMLElement | null {
    return Array.from(document.querySelectorAll<HTMLElement>(`[data-nav-view="${view}"]`))
      .find((element) => {
        const style = getComputedStyle(element);
        const rect = element.getBoundingClientRect();
        return style.display !== "none" && style.visibility !== "hidden" && rect.width > 0 && rect.height > 0;
      }) ?? null;
  }

  function moveNormalModeFocus(direction: "up" | "down" | "left" | "right") {
    // 手柄运行时按需加载（无手柄用户不解析/轮询手柄模块）
    void loadGamepadApi().then((m) => {
      if (m.adjustFocusedGamepadControl(direction)) return;
      const root = gamepadNavigationRoot();
      const active = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      // Inside a controller surface (home visual/scene stage) the stick drives the
      // stage directly: up/down switch the selected game, left/right step media.
      // Focus is pinned to the stable surface root so per-game button re-keys can
      // no longer drop the gamepad context back to the global dock.
      const surface = m.controllerSurfaceFor(active);
      if (surface) {
        m.dispatchSurfaceDirection(surface, direction);
        return;
      }
      const focusable = m.collectGamepadFocusable({ root });
      const hasUsableFocus = active != null && focusable.includes(active);
      if (!hasUsableFocus) {
        // First stick press enters a visible controller surface right away (and
        // already steps the selection) instead of landing on the dock.
        const entrySurface = m.findControllerSurface(root);
        if (entrySurface) {
          m.dispatchSurfaceDirection(entrySurface, direction);
          return;
        }
      }
      const initial = hasUsableFocus ? active : visibleNavigationTarget(uiStore.currentView) ?? focusable[0] ?? null;
      if (!initial) return;
      if (!hasUsableFocus) initial.focus({ preventScroll: true });
      m.moveGamepadFocus(direction, { root, activeElement: initial });
    });
  }

  function activateNormalModeFocus() {
    void loadGamepadApi().then((m) => {
      const surface = m.controllerSurfaceFor(document.activeElement);
      if (surface) {
        // A on a home stage behaves like Enter: open the featured archive.
        m.dispatchSurfaceKey(surface, "Enter");
        return;
      }
      m.activateGamepadFocus({ root: gamepadNavigationRoot() });
    });
  }

  /** B while focused inside a home stage escapes back to the global dock. */
  async function escapeControllerSurface(): Promise<boolean> {
    const m = await loadGamepadApi();
    const surface = m.controllerSurfaceFor(document.activeElement);
    if (!surface) return false;
    const target = visibleNavigationTarget(uiStore.currentView);
    if (target) {
      target.focus({ preventScroll: true });
      target.scrollIntoView({ block: "nearest", inline: "nearest" });
    } else {
      (document.activeElement instanceof HTMLElement ? document.activeElement : null)?.blur();
    }
    return true;
  }

  function cyclePrimaryContent(delta: number) {
    const available = PRIMARY_CONTENT_VIEWS.filter((view) => isViewSupportedOnPlatform(view, platformStore.capabilities));
    if (available.length === 0) return;
    const current = available.indexOf(uiStore.currentView as (typeof PRIMARY_CONTENT_VIEWS)[number]);
    const nextIndex = current < 0 ? 0 : (current + delta + available.length) % available.length;
    const nextView = available[nextIndex];
    pickDock(nextView);
    requestAnimationFrame(() => {
      // Landing on a view with a controller surface (home stages) should hand
      // focus straight to the stage so the next stick press switches games.
      const root = gamepadNavigationRoot();
      void loadGamepadApi().then((m) => {
        const surface = m.findControllerSurface(root);
        const target = surface ?? visibleNavigationTarget(nextView);
        if (target) {
          target.focus({ preventScroll: true });
          target.scrollIntoView({ block: "nearest", inline: "nearest" });
        }
      });
    });
  }

  let focusSearchRunId = 0;

  function focusCurrentSearch() {
    if (isBigPicture) return;
    const view = uiStore.currentView;
    const runId = ++focusSearchRunId;
    const deadline = Date.now() + 4500;
    uiStore.requestFocusSearch(view);
    const originActive = document.activeElement;
    let attempt = 0;
    const focus = () => {
      if (runId !== focusSearchRunId) return;
      if (uiStore.currentView !== view) {
        uiStore.consumeFocusSearchSignal();
        return;
      }
      const active = document.activeElement;
      const searchFocused = active instanceof HTMLInputElement
        && (active.type === "search" || active.placeholder.includes("搜索"));
      if (searchFocused) {
        uiStore.consumeFocusSearchSignal();
        return;
      }
      const userMovedFocus = active instanceof HTMLElement
        && /^(BUTTON|A|INPUT|TEXTAREA|SELECT)$/.test(active.tagName);
      if (attempt > 0 && userMovedFocus && active !== originActive) {
        uiStore.consumeFocusSearchSignal();
        return;
      }
      if (focusCurrentRouteSearch(view)) {
        uiStore.consumeFocusSearchSignal();
        return;
      }
      attempt++;
      if (Date.now() < deadline) window.setTimeout(focus, 80);
      else uiStore.consumeFocusSearchSignal();
    };
    queueMicrotask(focus);
  }

  async function layeredBack(): Promise<boolean> {
    if (uiStore.showFirstRunWizard) return true;
    if (document.fullscreenElement) {
      await document.exitFullscreen().catch(() => {});
      return true;
    }
    const result = handleBackNavigation();
    if (result !== "none") return true;
    if (isWindowsHandheld && uiStore.currentView !== "home") {
      navigateTo("home", { focus: "none" });
      return true;
    }
    if (isBigPicture) {
      uiStore.setBigPicture(false);
      return true;
    }
    return false;
  }

  function onKeydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || event.defaultPrevented || event.isComposing || !document.hasFocus()) return;
    void layeredBack().then((handled) => {
      if (handled) event.preventDefault();
    });
  }

  const shortcutActions: ShortcutActions = {
    navigate(view: string) {
      if (isBigPicture) return;
      pickDock(view);
    },
    toggleTools() {
      if (isBigPicture) return;
      toggleToolsDrawer();
    },
    focusSearch: focusCurrentSearch,
    toggleHelp() {
      if (isBigPicture) return;
      setShortcutHelp(!showShortcutHelp);
    },
    goBack() {
      if (isBigPicture) return;
      void layeredBack();
    },
    openPalette() {
      if (isBigPicture || isMiniWindow) return;
      paletteStore.setOpen(true);
    },
  };

  const shortcutParameter = $derived(buildShortcutParameter(shortcutActions));

  $effect(() => {
    if (!platformStore.loaded || isAndroid || isMiniWindow) return;
    void appWindow()?.setMinSize(new LogicalSize(isWindowsHandheld ? 640 : 900, isWindowsHandheld ? 400 : 600)).catch(() => {});
  });

  $effect(() => {
    // Android has one canonical landing surface. The router may restore the
    // last desktop/media hash before the native capability probe completes;
    // normalize that single initial route after Android is known, without
    // hijacking later user navigation.
    if (isAndroid && !androidStartupNormalized) {
      androidStartupNormalized = true;
      if (uiStore.currentView !== "home") {
        navigateTo("home", { replace: true });
        return;
      }
    }
    if (isAndroid && uiStore.currentView === "handheld") {
      navigateTo("home", { replace: true });
      return;
    }
    if (isAndroid && !isViewSupportedOnPlatform(uiStore.currentView, platformStore.capabilities)) {
      navigateTo("home", { replace: true });
      return;
    }
    if (uiStore.currentView === "game-detail" && !gameStore.selectedGame && gameStore.games[0]) {
      gameStore.selectGame(gameStore.games[0].id);
    }
  });

  // Android 全局采用同一套沉浸式系统栏策略。媒体页、设置页和掌机首页
  // 不应因为路由切换重新露出机身底部导航栏；偏好变化通过本地事件立即同步。
  $effect(() => {
    // Read storage at call time as well as keeping the reactive mirror. This
    // covers WebViews that create localStorage after the initial module pass.
    const preference = handheldImmersive;
    const immersive = isAndroid && (preference || readHandheldImmersivePreference());
    if (!isAndroid) return;
    // Reading the effective mode makes this policy rerun after media/video
    // orientation scopes change, including the configuration transition that
    // can restore Android system bars.
    void orientationStore.effectiveMode;
    void setHandheldSystemBars(immersive).catch(() => {});
  });

  $effect(() => {
    workspaceFocusStore.reconcile(uiStore.currentView);
  });

  async function toggleWindowFullscreen() {
    if (!platformStore.capabilities.desktopWindowControl) return;
    try {
      const win = appWindow();
      if (!win) return;
      const reportedFullscreen = await win.isFullscreen();
      if (reportedFullscreen && !(await nativeFullscreenHealthy(win))) {
        await reassertNativeFullscreen(win, true);
        isWindowFullscreen = true;
      } else if (reportedFullscreen) {
        // 退出全屏时还原为可调整大小的窗口；最大化窗口无法拖拽边缘调整（与窗口模式修复同源）。
        await applyStartupWindowMode("windowed", win);
        isWindowFullscreen = false;
      } else {
        await reassertNativeFullscreen(win, true);
        isWindowFullscreen = true;
      }
    } catch {}
  }

  let booted = $state(false);
  let _detachGamepad = () => {};

  $effect(() => {
    if (typeof document === "undefined") return;
    document.documentElement.dataset.uiReady = booted ? "true" : "false";
  });
  let showShortcutHelp = $state(false);
  let showUpdateDialog = $state(false);
  let availableUpdateVersion = $state<string | null>(null);
  const UPDATE_SNOOZE_KEY = "moeplay-update-snooze-version-v1";

  function readSnoozedUpdateVersion(): string | null {
    try {
      return localStorage.getItem(UPDATE_SNOOZE_KEY);
    } catch {
      return null;
    }
  }

  function snoozeUpdateVersion(version: string) {
    try {
      localStorage.setItem(UPDATE_SNOOZE_KEY, version);
    } catch {
      /* ignore */
    }
  }

  $effect(() => {
    if (uiStore.showScrapeDialog) {
      openOverlay({ id: SCRAPE_OVERLAY_ID, kind: "dialog" }, () => uiStore.closeScrapeDialog());
    } else {
      closeOverlay(SCRAPE_OVERLAY_ID);
    }
  });

  $effect(() => {
    if (showUpdateDialog) {
      openOverlay({ id: UPDATE_OVERLAY_ID, kind: "dialog" }, () => { showUpdateDialog = false; });
    } else {
      closeOverlay(UPDATE_OVERLAY_ID);
    }
  });

  onMount(() => {
    if (isMiniWindow) return;
    const platformReady = platformStore.initialize();
    const systemBarRetryTimers: number[] = [];
    void platformReady.then(() => orientationStore.initialize());
    void platformReady.then(async () => {
      // platformStore.initialize() may be the first point at which a native
      // WebView is known to be Android. Apply the persisted preference here
      // as well as in the reactive effect, whose first run can happen before
      // the Tauri plugin bridge is ready. Keep this independent from the
      // orientation listener setup so a listener failure cannot expose bars.
      if (platformStore.isAndroid) {
        await setHandheldSystemBars(readHandheldImmersivePreference()).catch(() => {});
        // A few Android WebViews apply the inset change after the orientation
        // callback has returned. Retry at the end of the startup transition;
        // each retry rereads the preference so disabling immersive remains
        // immediate and is not overwritten by a stale value.
        for (const delay of [250, 1000]) {
          systemBarRetryTimers.push(window.setTimeout(applyAndroidSystemBars, delay));
        }
      }
    });
    const releaseMotion = motionStore.initialize();
    if (!booted) {
      booted = true;
      gameStore.load();
      settingsStore.load();
    }
    // 启动静默检查规则包更新（spec task-02 Step 7.6）：失败静默忽略，回退本地规则。
    void checkAndUpdateRules(false).catch(() => {});
    const releaseRouter = initRouter();
    let androidBackListener: { unregister: () => Promise<void> } | null = null;
    void platformReady.then(async () => {
      if (!platformStore.isAndroid) return;
      androidBackListener = await onBackButtonPress(() => {
        void layeredBack().then((handled) => {
          if (handled) return;
          if (uiStore.currentView !== "home") navigateTo("home", { replace: true });
          else void tauriInvoke("plugin:app|exit");
        });
      }).catch(() => null);
    });
    const win = platformStore.capabilities.desktopWindowControl ? appWindow() : null;
    win?.isFullscreen().then(value => { isWindowFullscreen = value; }).catch(() => {});
    window.addEventListener("keydown", onKeydown);
    void taskBadgeStore.load();
    const taskBadgeTimer = window.setInterval(() => void taskBadgeStore.refresh(), 5000);
    const runBackgroundUpdateCheck = async () => {
      await platformReady.catch(() => {});
      if (!platformStore.capabilities.desktopUpdater) return;
      try {
        const result = await invokeCmd<{ available: boolean; latestVersion?: string | null }>("start_update_check_task");
        if (result.available) {
          const detectedVersion = result.latestVersion?.trim() || "新版";
          availableUpdateVersion = detectedVersion;
          if (readSnoozedUpdateVersion() !== detectedVersion) {
            showUpdateDialog = true;
          }
        }
      } catch {
        // The backend records a redacted failed task; startup remains quiet.
      }
    };
    const updateTimer = window.setTimeout(() => void runBackgroundUpdateCheck(), 5000);
    const updateInterval = window.setInterval(() => void runBackgroundUpdateCheck(), 4 * 60 * 60 * 1000);
    const onOpenUpdateEvent = () => {
      if (platformStore.capabilities.desktopUpdater) showUpdateDialog = true;
    };
    window.addEventListener("moeplay:open-update-dialog", onOpenUpdateEvent);
    let releaseGamepadMode = () => {};
    let releaseNativeGamepad = () => {};
    let releaseGuideButton = () => {};
    let unlistenPlayEnded: (() => void) | null = null;
    let disposedGamepadMount = false;
    const onGamepadVisibilityRefresh = () => {
      if (!document.hidden) refreshGamepadConnection();
    };
    const releaseHandheldWatcher = installHandheldWatcher((on) => { handheldActive = on; });
    const offHandheldPrefs = onHandheldPrefsChanged(() => {
      handheldHintsAlways = readHandheldHintsPreference();
      handheldImmersive = readHandheldImmersivePreference();
    });
    document.addEventListener("visibilitychange", applyAndroidSystemBars);
    window.addEventListener("moeplay-orientation-applied", applyAndroidSystemBars);
    if (!isMiniWindow) {
      // 手柄运行时按需加载：加载完成后注册连接监听、输入模式订阅与全局 scope。
      // Android 掌机同样需要全局 dpad 空间导航（漫画/番剧/小说等页面）；
      // 内容区页面（掌机模式、阅读器）以 zone/overlay scope 优先于全局兜底。
      void loadGamepadApi().then((m) => {
        if (disposedGamepadMount) return;
        combinedGamepadsReader = () =>
          m.getCombinedGamepads().map((pad) => ({
            id: pad.id ?? "",
            index: typeof pad.index === "number" ? pad.index : 0,
            connected: pad.connected !== false,
          }));
        refreshGamepadConnection();
        window.addEventListener("gamepadconnected", refreshGamepadConnection);
        window.addEventListener("gamepaddisconnected", refreshGamepadConnection);
        window.addEventListener("focus", refreshGamepadConnection);
        document.addEventListener("visibilitychange", onGamepadVisibilityRefresh);
        releaseNativeGamepad = m.subscribeNativeGamepads(refreshGamepadConnection);
        releaseGuideButton = m.subscribeNativeGuideButton((ev) => {
          if (ev.broughtToFront) {
            uiStore.notify("已通过手柄 Guide 键切回萌游", "info");
            return;
          }
          if (isWindowsHandheld) {
            window.dispatchEvent(new CustomEvent("moeplay:guide-pressed"));
          } else if (isBigPicture) {
            uiStore.setBigPicture(false);
          } else if (!isAndroid) {
            closeToolsDrawer();
            uiStore.setBigPicture(false);
            displayProfile.update({ mode: "handheld" });
            navigateTo("home", { focus: "none" });
          }
        });
        releaseGamepadMode = m.getDefaultGamepadFocusRuntime()?.subscribeInputMode((mode) => {
          gamepadInputMode = mode;
          document.documentElement.dataset.inputMode = mode;
          if (mode === "gamepad") refreshGamepadConnection();
        }) ?? (() => {});
        if (isAndroid) {
          // 让 zone:"content" 的页面 scope（掌机模式等）优先于全局兜底 scope
          m.getDefaultGamepadFocusRuntime()?.setActiveZone("content");
        }
        _detachGamepad = m.attachGamepad({
        up: () => { if (!isBigPicture) moveNormalModeFocus("up"); },
        down: () => { if (!isBigPicture) moveNormalModeFocus("down"); },
        left: () => { if (!isBigPicture) moveNormalModeFocus("left"); },
        right: () => { if (!isBigPicture) moveNormalModeFocus("right"); },
        launch: () => { if (!isBigPicture) activateNormalModeFocus(); },
        activate: () => { if (!isBigPicture) void loadGamepadApi().then((m) => m.activateGamepadSecondaryFocus({ root: gamepadNavigationRoot() })); },
        favorite: () => { if (!isBigPicture) void loadGamepadApi().then((m) => m.focusGamepadSearch(gamepadNavigationRoot())); },
        filter: () => { if (!isBigPicture) toggleWorkspaceFocus(); },
        pageLeft: () => { if (!isBigPicture) cyclePrimaryContent(-1); },
        pageRight: () => { if (!isBigPicture) cyclePrimaryContent(1); },
        back: () => { void escapeControllerSurface().then((escaped) => { if (!escaped) void layeredBack(); }); },
        start: () => {
          // Android 掌机无大屏模式：START 聚焦当前模块搜索框
          if (isBigPicture || isWindowsHandheld) return;
          if (isAndroid) focusCurrentSearch();
          else uiStore.setBigPicture(true);
        },
        // Android 上作为页面级 zone/overlay scope 的兜底（低优先级）
      }, { id: "app-global-gamepad", priority: isAndroid ? -10 : 10 });
      });
    }
    let unlistenImportEvent: (() => void) | null = null;
    let importRefreshTimer: ReturnType<typeof setTimeout> | null = null;
    if (!isMiniWindow && platformStore.capabilities.localGameScan && !(window as any).__MOEPLAY_TEST__) {
      void tauriListen<{ game_id?: string; duration_seconds?: number }>("play-session-ended", (event) => {
        void gameStore.load();
        const gameId = event.payload?.game_id;
        if (!gameId) return;
        try {
          const raw = localStorage.getItem("moeplay-cloud-save-config-v1");
          if (!raw) return;
          const cfg = JSON.parse(raw) as { enabled?: boolean; auto_sync?: boolean };
          if (!cfg?.enabled || !cfg?.auto_sync) return;
          void invokeCmd("create_save_snapshot", { gameId, saveDir: null, note: "退出游戏自动备份" })
            .then(() => invokeCmd("sync_save_snapshots_to_cloud", { gameId, config: cfg }))
            .then(() => uiStore.notify("游戏退出，已自动备份并同步存档", "success"))
            .catch(() => {});
        } catch {
          // Ignore invalid stored cloud sync config.
        }
      }).then((fn) => {
        unlistenPlayEnded = fn;
      }).catch(() => {});
      void tauriListen<{ type?: string; imported?: number }>("import-event", (event) => {
        const kind = event.payload?.type;
        if (kind === "game_imported" || (kind === "scan_finished" && (event.payload?.imported ?? 0) > 0)) {
          if (importRefreshTimer) clearTimeout(importRefreshTimer);
          importRefreshTimer = setTimeout(() => {
            void gameStore.load();
          }, 450);
        }
      }).then((fn) => {
        unlistenImportEvent = fn;
      }).catch(() => {});
    }

    return () => {
      releaseMotion();
      releaseRouter();
      void androidBackListener?.unregister();
      unlistenImportEvent?.();
      unlistenPlayEnded?.();
      if (importRefreshTimer) clearTimeout(importRefreshTimer);
      clearTimeout(updateTimer);
      clearInterval(updateInterval);
      window.removeEventListener("moeplay:open-update-dialog", onOpenUpdateEvent);
      clearInterval(taskBadgeTimer);
      unsubscribeTaskBadge();
      disposedGamepadMount = true;
      window.removeEventListener("keydown", onKeydown);
      window.removeEventListener("gamepadconnected", refreshGamepadConnection);
      window.removeEventListener("gamepaddisconnected", refreshGamepadConnection);
      window.removeEventListener("focus", refreshGamepadConnection);
      document.removeEventListener("visibilitychange", onGamepadVisibilityRefresh);
      combinedGamepadsReader = null;
      _detachGamepad();
      releaseNativeGamepad();
      releaseGuideButton();
      releaseGamepadMode();
      releaseHandheldWatcher();
      offHandheldPrefs();
      document.removeEventListener("visibilitychange", applyAndroidSystemBars);
      window.removeEventListener("moeplay-orientation-applied", applyAndroidSystemBars);
      for (const timer of systemBarRetryTimers) window.clearTimeout(timer);
    };
  });

  let _wallpaperSyncStarted = false;
  $effect(() => {
    if (_wallpaperSyncStarted || isMiniWindow || !settingsStore.loaded) return;
    _wallpaperSyncStarted = true;
    if (!(window as any).__MOEPLAY_TEST__) void wallpaperStore.initialize(settingsStore.appearance, settingsStore.settings.nsfw_display_mode ?? "blur");
  });

  let _startupApplied = false;
  $effect(() => {
    if (_startupApplied || isMiniWindow) return;
    if (!settingsStore.loaded) return;
    _startupApplied = true;

    if (!platformStore.capabilities.desktopWindowControl) return;
    const mode = settingsStore.settings.startup_mode ?? "fullscreen";
    const win = appWindow();
    if (mode === "big-picture") {
      uiStore.setBigPicture(true);
    } else if (mode === "fullscreen") {
      // 已由 tauri.conf.json fullscreen:true 原生全屏，无需处理
    } else {
      // windowed 及历史值（如 dashboard）：窗口按配置原生全屏启动，
      // 这里带校验与重试地切回窗口/最大化——Windows 早期 setFullscreen
      // 可能静默失败，单次调用不可靠。fire-and-forget，不阻塞启动。
      if (!win) return;
      void applyStartupWindowMode(mode, win);
    }
  });

  let _watcherStarted = false;
  $effect(() => {
    if (_watcherStarted || isMiniWindow || !settingsStore.loaded) return;
    if (!platformStore.capabilities.localGameScan) return;
    if ((window as any).__MOEPLAY_TEST__) return;
    if ((settingsStore.settings.watch_dirs?.length ?? 0) === 0) return;
    _watcherStarted = true;
    void startImportWatcher().catch(() => {});
  });

  const _skipWizard = typeof window !== "undefined" && new URLSearchParams(window.location.search).has("skip_wizard");
  let _firstRunWizardShown = $state(false);
  $effect(() => {
    if (_skipWizard || _firstRunWizardShown || isAndroid) return;
    if (!booted || gameStore.loading || settingsStore.loading) return;
    if (settingsStore.settings && gameStore.games.length === 0 && !(settingsStore.settings.watch_dirs?.length)) {
      _firstRunWizardShown = true;
      uiStore.showFirstRunWizard = true;
    }
  });
</script>

{#snippet appRouteContent()}
  {#key uiStore.currentView}
    <div
      class="view-wrapper"
      data-route-root
      data-route-view={uiStore.currentView}
      data-module-style={uiStore.currentView === "home" || uiStore.currentView === "game-detail" ? "cinematic" : uiStore.currentView === "anime" || uiStore.currentView === "novel" ? "editorial" : uiStore.currentView === "comic" ? "kinetic" : "system"}
      aria-label={getViewLabel(uiStore.currentView)}
      tabindex="-1"
      in:fade={{ duration: 240, easing: cubicOut }}
      out:fade={{ duration: 160 }}
    >
      {#if uiStore.currentView === "scraper"}
        {#await import("./lib/components/ScraperPage.svelte") then { default: Comp }}
          <Comp />
        {/await}
      {:else if uiStore.currentView === "tasks"}
        {#await import("./lib/features/jobs/TaskCenterPage.svelte") then { default: Comp }}
          <Comp />
        {/await}
      {:else if uiStore.currentView === "sources"}
        {#await import("./lib/features/sources/SourceCenterPage.svelte") then { default: Comp }}
          <Comp />
        {/await}
      {:else if uiStore.currentView === "downloads"}
        {#await import("./lib/components/DownloadPage.svelte") then { default: Comp }}
          <Comp />
        {/await}
      {:else if uiStore.currentView === "backup"}
        {#await import("./lib/components/BackupPage.svelte") then { default: Comp }}
          <Comp />
        {/await}
      {:else if uiStore.currentView === "stats"}
        {#await import("./lib/components/StatsPage.svelte") then { default: Comp }}
          <Comp />
        {/await}
      {:else if uiStore.currentView === "discovery"}
        {#await import("./lib/components/DiscoveryPage.svelte") then { default: Comp }}
          <Comp />
        {/await}
      {:else if uiStore.currentView === "records"}
        {#await import("./lib/components/PlayRecordsDashboard.svelte") then { default: Comp }}
          <Comp />
        {/await}
      {:else if uiStore.currentView === "anime"}
        {#await import("./lib/components/AnimePage.svelte") then { default: Comp }}
          <Comp />
        {/await}
      {:else if uiStore.currentView === "continue"}
        {#await import("./lib/components/ContinueHub.svelte") then { default: Comp }}
          <Comp />
        {/await}
      {:else if uiStore.currentView === "comic"}
        {#await import("./lib/components/ComicPage.svelte") then { default: Comp }}
          <Comp />
        {/await}
      {:else if uiStore.currentView === "novel"}
        {#await import("./lib/components/NovelPage.svelte") then { default: Comp }}
          <Comp />
        {/await}
      {:else if uiStore.currentView === "diagnostics"}
        {#await import("./lib/components/DiagnosticsPage.svelte") then { default: Comp }}
          <Comp />
        {/await}
      {:else if uiStore.currentView === "settings"}
        {#await import("./lib/components/SettingsPage.svelte") then { default: Comp }}
          <Comp />
        {/await}
      {:else if uiStore.currentView === "game-detail"}
        {#await import("./lib/components/GameDetailPage.svelte") then { default: Comp }}
          <Comp />
        {/await}
      {:else if uiStore.currentView === "steam-import"}
        {#await import("./lib/components/SteamImportDialog.svelte") then { default: Comp }}
          <Comp />
        {/await}
      {:else if uiStore.currentView === "emulator"}
        {#await import("./lib/components/EmulatorImportDialog.svelte") then { default: Comp }}
          <Comp />
        {/await}
      {:else if uiStore.currentView === "home" && isAndroid}
        {#await import("./lib/features/handheld/HandheldPage.svelte") then { default: Comp }}
          <Comp />
        {/await}
      {:else if uiStore.currentView === "handheld"}
        {#await import("./lib/features/handheld/HandheldPage.svelte") then { default: Comp }}
          <Comp />
        {/await}
      {:else if uiStore.currentView === "game-library"}
        <SwitchHome {taskActiveCount} {taskFailedCount} />
      {:else if uiStore.currentView === "handheld-import"}
        {#await import("./lib/features/handheld/HandheldImportPage.svelte") then { default: Comp }}
          <Comp />
        {/await}
      {:else}
        <SwitchHome {taskActiveCount} {taskFailedCount} />
      {/if}
    </div>
  {/key}
{/snippet}

<svelte:window use:shortcut={shortcutParameter} />

{#if isMiniWindow}
  {#await import("./lib/components/mini/MiniPlayer.svelte") then { default: MiniPlayer }}
    <MiniPlayer />
  {/await}
{:else}
<div
  class="app-container"
  class:fullscreen={isBigPicture}
  class:windows-handheld={isWindowsHandheld}
  class:mobile-shell={isAndroid}
  class:handheld-full={isAndroid && isHandheldView}
  class:media-full={isMediaView}
  class:topnav-hidden={uiStore.topNavHidden}
  data-testid="app-shell"
  data-ui-ready={booted ? "true" : "false"}
  data-gamepad-connected={gamepadConnected ? "true" : "false"}
  data-shell-mode={workspaceFocusEnabled ? "focus" : "standard"}
  data-workspace-focus={workspaceFocusEnabled ? "true" : undefined}
  data-workspace-focus-view={workspaceFocusEnabled ? (workspaceFocusStore.scopeFor(uiStore.currentView) ?? undefined) : undefined}
>
  {#if isWindowsHandheld}
    {#await import("./lib/features/windows-handheld/HandheldShell.svelte") then { default: HandheldShell }}
    <HandheldShell {taskActiveCount} {taskFailedCount}>
      {@render appRouteContent()}
    </HandheldShell>
    {/await}
  {:else if !isBigPicture}
    <WallpaperStage surface={wallpaperSurface} />

    {#if isAndroid}
      {#if !isHandheldView && !isMediaView}
        <MobileAppShell
          currentView={uiStore.currentView}
          onNavigate={pickDock}
          onSearch={focusCurrentSearch}
          {taskActiveCount}
          {taskFailedCount}
        />
      {/if}
    {:else}
      <div class="global-top-navigation">
        <GlobalTopNavigation
          currentView={uiStore.currentView}
          contentItems={DOCK_ITEMS.filter(item => item.surface === "content")}
          onNavigate={pickDock}
          onSearch={focusCurrentSearch}
          onStatus={() => navigateTo("tasks")}
          onTools={openToolsDrawer}
          onSettings={() => navigateTo("settings")}
          onToggleFullscreen={toggleWindowFullscreen}
          onBigPicture={() => pickDock("__bigpicture")}
          onHandheld={() => {
            closeToolsDrawer();
            uiStore.setBigPicture(false);
            displayProfile.update({ mode: "handheld" });
            navigateTo("home", { focus: "none" });
          }}
          windowFullscreen={isWindowFullscreen}
          toolsOpen={toolsDrawerOpen}
          {taskActiveCount}
          {taskFailedCount}
          updateAvailableVersion={availableUpdateVersion}
          onOpenUpdate={() => { showUpdateDialog = true; }}
        />
      </div>
    {/if}

    <div id="main-content" class="main-content" data-testid="main-content">
      {#if isHandheldUtilityView}
        <HandheldRouteShell
          active={handheldRouteActive}
          title={handheldRouteTitle}
          subtitle={handheldRouteActive === "more" ? "横屏掌机 · 功能与维护入口已统一收纳" : "横屏掌机 · 内容与操作保持同一层级"}
          onBack={() => navigateTo("home")}
          onNavigate={pickDock}
        >
          {#snippet children()}{@render appRouteContent()}{/snippet}
        </HandheldRouteShell>
      {:else}
        {@render appRouteContent()}
      {/if}
    </div>

    {#if !isAndroid}
    <Drawer
      id={TOOLS_DRAWER_ID}
      open={toolsDrawerOpen}
      title="工具"
      description="从当前内容入口打开辅助功能。"
      side="bottom"
      size="sm"
      initialFocus="[data-tool-item]"
      returnFocus="#system-dock-tools"
      onClose={closeToolsDrawer}
    >
      <div class="tools-grid">
        {#each TOOL_ITEMS as tool (tool.id)}
          <button
            type="button"
            class="tool-cell"
            class:active={uiStore.currentView === tool.view}
            data-tool-item
            aria-label={tool.ariaLabel}
            aria-current={uiStore.currentView === tool.view ? "page" : undefined}
            onclick={() => pickTool(tool.view)}
          >
            <span class="tool-icon tool-icon--{tool.group}"><Icon name={tool.icon} size={20} /></span>
            <span class="tool-copy">
              <span class="tool-label">{tool.label}</span>
              {#if TOOL_SUBTITLES[tool.view]}<small class="tool-sub">{TOOL_SUBTITLES[tool.view]}</small>{/if}
            </span>
          </button>
        {/each}
        <button
          type="button"
          class="tool-cell"
          data-tool-item
          aria-label="进入 Windows 掌机模式"
          onclick={() => {
            closeToolsDrawer();
            uiStore.setBigPicture(false);
            displayProfile.update({ mode: "handheld" });
            navigateTo("home", { focus: "none" });
          }}
        >
          <span class="tool-icon tool-icon--content"><Icon name="gamepad" size={20} /></span>
          <span class="tool-copy">
            <span class="tool-label">掌机模式</span>
            <small class="tool-sub">全屏手柄主机界面</small>
          </span>
        </button>
      </div>
    </Drawer>
      {#if workspaceFocusAvailable}
        <WorkspaceFocusToggle
          active={workspaceFocusEnabled}
          view={workspaceFocusStore.scopeFor(uiStore.currentView) ?? uiStore.currentView}
          controllerActive={gamepadConnected && gamepadInputMode === "gamepad"}
          onToggle={toggleWorkspaceFocus}
        />
      {/if}
      <GamepadHintBar
        connected={gamepadConnected}
        padLabel={gamepadLabel}
        pads={gamepadPads}
        inputMode={gamepadInputMode}
        currentView={uiStore.currentView}
        focusModeAvailable={workspaceFocusAvailable}
        focusMode={workspaceFocusEnabled}
        handheld={handheldActive}
        hintsAlways={handheldHintsAlways}
      />
      <HandheldKeyboardOverlay />
    {/if}

  {:else}
    {#await import("./lib/components/BigPicturePage.svelte") then { default: Comp }}
      <Comp />
    {/await}
  {/if}
</div>

{#if uiStore.showScrapeDialog}
  {#await import("./lib/components/ScrapeDialog.svelte") then { default: Comp }}
    <Comp />
  {/await}
{/if}

{#if uiStore.showFirstRunWizard}
  {#await import("./lib/components/FirstRunWizard.svelte") then { default: Comp }}
    <Comp />
  {/await}
{/if}

{#if !isAndroid}
  {#await import("./lib/components/ShortcutHelp.svelte") then { default: ShortcutHelp }}
    <ShortcutHelp open={showShortcutHelp} onclose={() => setShortcutHelp(false)} />
  {/await}
  {#await import("./lib/features/palette/CommandPalette.svelte") then { default: CommandPalette }}
    <CommandPalette />
  {/await}
  {#await import("./lib/components/UpdateDialog.svelte") then { default: UpdateDialog }}
    <UpdateDialog bind:open={showUpdateDialog} onSnooze={snoozeUpdateVersion} />
  {/await}
{/if}

<Notifications />
{/if}

<style>
  .app-container {
    --app-topbar-size: 64px;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: var(--app-topbar-size) minmax(0, 1fr);
    inline-size: 100%;
    max-inline-size: 100vw;
    block-size: 100dvh;
    min-block-size: 0;
    position: relative;
    overflow: hidden;
    background: var(--c-black, #050505);
  }
  .app-container.fullscreen { display: block; background: #050914; }
  .app-container.windows-handheld { display: block; }
  /* 番剧播放页沉浸模式：播放 20s 后隐藏顶部导航（class 由 uiStore.topNavHidden 驱动） */
  .app-container { transition: grid-template-rows 240ms ease; }
  .app-container.topnav-hidden { grid-template-rows: 0px minmax(0, 1fr); }
  .app-container.topnav-hidden .global-top-navigation { opacity: 0; pointer-events: none; }
  .app-container.mobile-shell { display: block; height: 100dvh; min-height: 100svh; }
  .app-container.mobile-shell .main-content { position: absolute; inset: calc(56px + env(safe-area-inset-top)) 0 calc(64px + env(safe-area-inset-bottom)); overflow: hidden; }
  .app-container.mobile-shell.handheld-full .main-content { inset: 0; }
  .app-container.mobile-shell.media-full .main-content { inset: 0; }
  .app-container.mobile-shell .view-wrapper { touch-action: pan-x pan-y; }
  .global-top-navigation { grid-column: 1; grid-row: 1; position: relative; z-index: 95; min-width: 0; overflow: hidden; min-height: 0; transition: opacity 200ms ease; }
  .main-content { grid-column: 1; grid-row: 2; min-width: 0; min-height: 0; max-width: 100%; position: relative; z-index: 1; overflow: hidden; isolation: isolate; }
  .view-wrapper { position: absolute; inset: 0; display: flex; min-width: 0; min-height: 0; max-width: 100%; flex-direction: column; overflow: hidden; outline: none; z-index: 1; }

  .tools-grid { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 10px; padding: 14px; }
  .tool-cell { min-height: 76px; display: grid; grid-template-columns: 38px minmax(0, 1fr); align-items: center; gap: 12px; padding: 14px 16px; border: 1px solid var(--c-line, var(--border)); border-radius: 3px; background: color-mix(in srgb, var(--bg-card, var(--c-surface-2)) 78%, transparent); color: var(--c-muted, var(--text-secondary)); text-align: left; cursor: pointer; transition: color 160ms ease, background 160ms ease, border-color 160ms ease, transform 160ms ease; }
  .tool-cell:hover, .tool-cell.active { color: var(--c-paper, var(--text-primary)); background: color-mix(in srgb, var(--bg-hover, var(--c-surface-3)) 92%, transparent); }
  .tool-cell.active { box-shadow: inset 2px 0 var(--c-accent, var(--accent)); }
  .tool-icon { width: 38px; height: 38px; display: grid; place-items: center; border: 1px solid var(--c-line, var(--border)); border-radius: 3px; }
  .tool-copy { display: grid; gap: 4px; min-width: 0; }
  .tool-label { font: 600 13px/1.15 var(--font-ui); letter-spacing: .04em; color: var(--text-primary); }
  .tool-sub { font: 400 11px/1.25 var(--font-ui); color: var(--text-muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tool-cell:focus-visible { outline: 1px solid var(--c-paper, white); outline-offset: -3px; }

  @media (orientation: landscape) and (max-height: 600px) {
    .app-container.mobile-shell .main-content { inset: 0 0 0 calc(72px + env(safe-area-inset-left)); }
  }

  @media (max-width: 760px) {
    .app-container { --app-topbar-size: 56px; grid-template-columns: minmax(0, 1fr); }
    .global-top-navigation { grid-column: 1; grid-row: 1; }
    .main-content { grid-column: 1; grid-row: 2; }
    .tools-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  }
  @media (max-height: 560px) { .app-container { --app-topbar-size: 56px; } }
  @media (max-width: 520px) { .tools-grid { grid-template-columns: 1fr; } }
  @media (prefers-reduced-motion: reduce) { .tool-cell { transition: none; } }
</style>
