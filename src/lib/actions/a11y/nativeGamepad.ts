import { isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { invokeCmd } from "../../api/core";
import type { GamepadLike } from "./gamepadFocus";

export const WINDOWS_GAMEPAD_STATE_EVENT = "windows-gamepad-state";
const BACKGROUND_INPUT_STORAGE_KEY = "moeplay-gamepad-bg-input-v1";

export type NativeGamepadBackend = "xinput" | "wgi-gamepad" | "wgi-raw" | "winmm" | "web";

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
const listeners = new Set<() => void>();

function notifyListeners(): void {
  for (const listener of listeners) {
    try {
      listener();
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

/**
 * Start receiving native Windows multi-backend gamepad frames from Rust once per
 * app session. Safe no-op in browser previews, Vitest, Playwright, and non-Windows hosts.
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
 *
 * Key safety rules:
 * 1. Never let a background-silenced native snapshot suppress active WebView2
 *    pads when `document.hasFocus()` is true (prevents "connected icon, zero input").
 * 2. Deduplicate WebView2 XInput entries only when native XInput is active, and
 *    deduplicate WebView2 HID entries matching a native pad's VID:PID.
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

  // If native backend silenced inputs (e.g. an overlay temporarily stole Win32
  // foreground) while WebView2 still reports DOM focus, keep live Web pads ahead
  // instead of black-holing inputs behind zeroed native snapshots.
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
    notifyListeners();
    return;
  }
  applyFrame(frame);
}
