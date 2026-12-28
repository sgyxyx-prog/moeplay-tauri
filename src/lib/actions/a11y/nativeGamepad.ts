import { isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { invokeCmd } from "../../api/core";
import type { GamepadLike } from "./gamepadFocus";

export const WINDOWS_GAMEPAD_STATE_EVENT = "windows-gamepad-state";
export const WINDOWS_GAMEPAD_GUIDE_EVENT = "windows-gamepad-guide";
const BACKGROUND_INPUT_STORAGE_KEY = "moeplay-gamepad-bg-input-v1";
const RUMBLE_STORAGE_KEY = "moeplay-gamepad-rumble-v1";

export type NativeGamepadBackend = "xinput" | "wgi-gamepad" | "wgi-raw" | "winmm" | "web";
export type NativeBatteryLevel = "wired" | "empty" | "low" | "medium" | "full";

export interface NativeGamepadButton {
  pressed: boolean;
  value: number;
}

export interface NativeGamepadSnapshot extends GamepadLike {
  id: string;
  index: number;
  connected: boolean;
  mapping: string;
  backend?: NativeGamepadBackend;
  vendorId?: number;
  productId?: number;
  batteryLevel?: NativeBatteryLevel;
  buttons: NativeGamepadButton[];
  axes: number[];
}

export interface WindowsGamepadFrame {
  available: boolean;
  foreground: boolean;
  allowBackgroundInput?: boolean;
  backends?: string[];
  pads: NativeGamepadSnapshot[];
}

export interface WindowsGamepadGuideEvent {
  broughtToFront: boolean;
  padId: string;
}

export interface NativeGamepadDiagnostics {
  available: boolean;
  foreground: boolean | null;
  allowBackgroundInput: boolean;
  backends: readonly string[];
  pads: readonly NativeGamepadSnapshot[];
  frameSeq: number;
}

const WEB_XINPUT_PATTERN = /xinput|xbox 360 controller/i;
const WEB_VID_PID_PATTERN = /vendor:\s*([0-9a-f]{4}).*product:\s*([0-9a-f]{4})/i;

let bridgeStarted = false;
let nativeAvailable = false;
let nativeForeground: boolean | null = null;
let nativeAllowBackground = false;
let nativeBackends: string[] = [];
let nativePads: NativeGamepadSnapshot[] = [];
let frameSeq = 0;
let unlistenHandle: UnlistenFn | null = null;
let unlistenGuideHandle: UnlistenFn | null = null;
let lastRumbleAt = 0;
const listeners = new Set<() => void>();
const guideListeners = new Set<(event: WindowsGamepadGuideEvent) => void>();

function notifyListeners(): void {
  for (const listener of listeners) {
    try {
      listener();
    } catch {
      // Keep other subscribers running.
    }
  }
}

function notifyGuideListeners(payload: WindowsGamepadGuideEvent): void {
  for (const listener of guideListeners) {
    try {
      listener(payload);
    } catch {
      // Keep other subscribers running.
    }
  }
}

function applyFrame(frame: WindowsGamepadFrame | null | undefined): void {
  if (!frame || typeof frame !== "object") return;
  nativeAvailable = Boolean(frame.available);
  nativeForeground = frame.available ? Boolean(frame.foreground) : null;
  if (typeof frame.allowBackgroundInput === "boolean") {
    nativeAllowBackground = frame.allowBackgroundInput;
  }
  if (Array.isArray(frame.backends)) {
    nativeBackends = frame.backends.filter((entry): entry is string => typeof entry === "string");
  }
  nativePads = Array.isArray(frame.pads)
    ? frame.pads.filter((pad) => pad != null && pad.connected !== false)
    : [];
  frameSeq += 1;
  notifyListeners();
}

function canUseTauriBridge(): boolean {
  if (typeof window === "undefined") return false;
  if ((window as unknown as { __MOEPLAY_TEST__?: unknown }).__MOEPLAY_TEST__) return false;
  try {
    if (isTauri()) return true;
  } catch {
    // Fall through to internal Tauri marker check.
  }
  return "__TAURI_INTERNALS__" in window;
}

export function readNativeGamepadBackgroundMode(): boolean {
  if (typeof localStorage === "undefined") return nativeAllowBackground;
  try {
    return localStorage.getItem(BACKGROUND_INPUT_STORAGE_KEY) === "1";
  } catch {
    return nativeAllowBackground;
  }
}

export async function setNativeGamepadBackgroundMode(enabled: boolean): Promise<WindowsGamepadFrame | null> {
  nativeAllowBackground = enabled;
  if (typeof localStorage !== "undefined") {
    try {
      localStorage.setItem(BACKGROUND_INPUT_STORAGE_KEY, enabled ? "1" : "0");
    } catch {
      // Ignore restricted storage.
    }
  }
  if (!canUseTauriBridge()) {
    notifyListeners();
    return null;
  }
  try {
    const frame = await invokeCmd<WindowsGamepadFrame>("windows_gamepad_set_options", {
      options: { allowBackgroundInput: enabled },
    });
    applyFrame(frame);
    return frame;
  } catch {
    notifyListeners();
    return null;
  }
}

/** Tactile UI rumble toggle (defaults to ON). */
export function readGamepadRumbleEnabled(): boolean {
  if (typeof localStorage === "undefined") return true;
  try {
    const raw = localStorage.getItem(RUMBLE_STORAGE_KEY);
    return raw !== "0";
  } catch {
    return true;
  }
}

export function writeGamepadRumbleEnabled(enabled: boolean): void {
  if (typeof localStorage === "undefined") return;
  try {
    localStorage.setItem(RUMBLE_STORAGE_KEY, enabled ? "1" : "0");
  } catch {
    // Ignore restricted storage.
  }
}

/**
 * Trigger a short, rate-limited UI tactile rumble pulse on connected controllers.
 * Prefers native Win32 `XInputSetState` on Tauri Windows, falling back to Web
 * Gamepad `vibrationActuator.playEffect`.
 */
export function triggerGamepadRumble(strength = 0.22, durationMs = 24): void {
  if (!readGamepadRumbleEnabled()) return;
  const now = typeof performance !== "undefined" ? performance.now() : Date.now();
  if (now - lastRumbleAt < 65) return;
  lastRumbleAt = now;

  if (canUseTauriBridge() && nativeAvailable) {
    void invokeCmd<boolean>("windows_gamepad_rumble", { strength, durationMs }).catch(() => {});
    return;
  }
  if (typeof navigator !== "undefined" && typeof navigator.getGamepads === "function") {
    try {
      const pads = navigator.getGamepads();
      for (let i = 0; i < pads.length; i += 1) {
        const pad = pads[i];
        const act = pad?.connected ? (pad as Gamepad & { vibrationActuator?: { playEffect?: (type: string, params: Record<string, number>) => Promise<unknown> } }).vibrationActuator : null;
        if (act && typeof act.playEffect === "function") {
          void act.playEffect("dual-rumble", {
            duration: durationMs,
            strongMagnitude: strength * 0.42,
            weakMagnitude: strength,
          }).catch(() => {});
          break;
        }
      }
    } catch {
      // Ignore unsupported browser actuator implementations.
    }
  }
}

/**
 * Start receiving native Windows multi-backend gamepad frames and Guide button
 * events from Rust once per app session.
 */
export function startNativeGamepadBridge(): void {
  if (bridgeStarted || !canUseTauriBridge()) return;
  bridgeStarted = true;

  void listen<WindowsGamepadFrame>(WINDOWS_GAMEPAD_STATE_EVENT, (event) => {
    applyFrame(event.payload);
  })
    .then((unlisten) => {
      unlistenHandle = unlisten;
    })
    .catch(() => {});

  void listen<WindowsGamepadGuideEvent>(WINDOWS_GAMEPAD_GUIDE_EVENT, (event) => {
    if (event.payload && typeof event.payload === "object") {
      notifyGuideListeners(event.payload);
    }
  })
    .then((unlisten) => {
      unlistenGuideHandle = unlisten;
    })
    .catch(() => {});

  const persistedBg = readNativeGamepadBackgroundMode();
  if (persistedBg) {
    void setNativeGamepadBackgroundMode(true);
  } else {
    void invokeCmd<WindowsGamepadFrame>("windows_gamepad_state")
      .then((frame) => {
        applyFrame(frame);
      })
      .catch(() => {});
  }
}

export function subscribeNativeGamepads(listener: () => void): () => void {
  startNativeGamepadBridge();
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function subscribeNativeGuideButton(listener: (event: WindowsGamepadGuideEvent) => void): () => void {
  startNativeGamepadBridge();
  guideListeners.add(listener);
  return () => {
    guideListeners.delete(listener);
  };
}

/** Format native battery level for HUD / header badges. */
export function formatGamepadBattery(level: NativeBatteryLevel | undefined): string {
  switch (level) {
    case "wired": return "有线";
    case "full": return "满电";
    case "medium": return "中电";
    case "low": return "低电";
    case "empty": return "极低";
    default: return "";
  }
}

/**
 * Returns `true` when the native Windows bridge confirms input should be routed
 * to our app (foreground or background-compat enabled without a running game),
 * `false` when confirmed inactive, or `null` when native bridge is unavailable.
 */
export function isNativeAppFocused(): boolean | null {
  return nativeAvailable ? nativeForeground : null;
}

export function getNativeGamepads(): readonly NativeGamepadSnapshot[] {
  return nativePads;
}

export function getNativeGamepadDiagnostics(): NativeGamepadDiagnostics {
  return {
    available: nativeAvailable,
    foreground: isNativeAppFocused(),
    allowBackgroundInput: nativeAllowBackground || readNativeGamepadBackgroundMode(),
    backends: nativeBackends,
    pads: nativePads,
    frameSeq,
  };
}

function extractWebVidPid(id: string): string | null {
  const match = WEB_VID_PID_PATTERN.exec(id);
  if (!match) return null;
  return `${match[1].toLowerCase()}:${match[2].toLowerCase()}`;
}

function padVidPidKey(pad: GamepadLike): string | null {
  const native = pad as Partial<NativeGamepadSnapshot>;
  if (typeof native.vendorId === "number" && typeof native.productId === "number" && (native.vendorId !== 0 || native.productId !== 0)) {
    return `${native.vendorId.toString(16).padStart(4, "0")}:${native.productId.toString(16).padStart(4, "0")}`;
  }
  return pad.id ? extractWebVidPid(pad.id) : null;
}

/**
 * Merge native Windows multi-backend snapshots with browser `navigator.getGamepads()`.
 */
export function mergeGamepadLists(
  webPads: ArrayLike<GamepadLike | null> | null | undefined,
  nativeList: readonly GamepadLike[] = nativePads,
  options: { nativeActive?: boolean; documentFocused?: boolean } = {},
): GamepadLike[] {
  const connectedNative = Array.from(nativeList ?? []).filter(
    (pad): pad is GamepadLike => pad != null && pad.connected !== false,
  );
  const connectedWeb = Array.from(webPads ?? []).filter(
    (pad): pad is GamepadLike => pad != null && pad.connected !== false,
  );

  if (connectedNative.length === 0) return connectedWeb;

  const nativeActive = options.nativeActive ?? (nativeForeground !== false);
  const documentFocused = options.documentFocused
    ?? (typeof document !== "undefined" && typeof document.hasFocus === "function" ? document.hasFocus() : false);

  if (!nativeActive && documentFocused && connectedWeb.length > 0) {
    return connectedWeb;
  }

  const hasNativeXInput = connectedNative.some((pad) => {
    const backend = (pad as Partial<NativeGamepadSnapshot>).backend;
    return backend === "xinput" || (backend === undefined && WEB_XINPUT_PATTERN.test(pad.id ?? ""));
  });
  const nativeVidPids = new Set<string>();
  for (const pad of connectedNative) {
    const key = padVidPidKey(pad);
    if (key) nativeVidPids.add(key);
  }

  const dedupedWeb = connectedWeb.filter((pad) => {
    const id = pad.id ?? "";
    if (hasNativeXInput && WEB_XINPUT_PATTERN.test(id)) return false;
    const key = extractWebVidPid(id);
    if (key && nativeVidPids.has(key)) return false;
    return true;
  });

  return [...connectedNative, ...dedupedWeb];
}

export function getCombinedGamepads(): GamepadLike[] {
  startNativeGamepadBridge();
  let webPads: ArrayLike<GamepadLike | null> | null = null;
  if (typeof navigator !== "undefined" && typeof navigator.getGamepads === "function") {
    try {
      webPads = navigator.getGamepads() as unknown as ArrayLike<GamepadLike | null>;
    } catch {
      webPads = null;
    }
  }
  return mergeGamepadLists(webPads, nativePads);
}

/** Test hook to inject/reset native gamepad frames deterministically. */
export function setNativeGamepadFrameForTesting(frame: WindowsGamepadFrame | null): void {
  if (!frame) {
    nativeAvailable = false;
    nativeForeground = null;
    nativeAllowBackground = false;
    nativeBackends = [];
    nativePads = [];
    frameSeq = 0;
    bridgeStarted = false;
    unlistenHandle?.();
    unlistenHandle = null;
    unlistenGuideHandle?.();
    unlistenGuideHandle = null;
    notifyListeners();
    return;
  }
  applyFrame(frame);
}
