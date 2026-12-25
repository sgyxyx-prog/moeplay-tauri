import { isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { invokeCmd } from "../../api/core";
import type { GamepadLike } from "./gamepadFocus";

export const WINDOWS_GAMEPAD_STATE_EVENT = "windows-gamepad-state";

export interface NativeGamepadButton {
  pressed: boolean;
  value: number;
}

export interface NativeGamepadSnapshot extends GamepadLike {
  id: string;
  index: number;
  connected: boolean;
  mapping: string;
  buttons: NativeGamepadButton[];
  axes: number[];
}

export interface WindowsGamepadFrame {
  available: boolean;
  foreground: boolean;
  pads: NativeGamepadSnapshot[];
}

const WEB_XINPUT_PATTERN = /xinput/i;

let bridgeStarted = false;
let nativeAvailable = false;
let nativeForeground: boolean | null = null;
let nativePads: NativeGamepadSnapshot[] = [];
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
  nativePads = Array.isArray(frame.pads)
    ? frame.pads.filter((pad) => pad != null && pad.connected !== false)
    : [];
  notifyListeners();
}

function canUseTauriBridge(): boolean {
  if (typeof window === "undefined") return false;
  if ((window as unknown as { __MOEPLAY_TEST__?: unknown }).__MOEPLAY_TEST__) return false;
  try {
    return isTauri();
  } catch {
    return false;
  }
}

/**
 * Start receiving native Windows XInput frames from Rust once per app session.
 * Safe no-op in browser previews, Vitest, Playwright, and non-Windows hosts.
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

  void invokeCmd<WindowsGamepadFrame>("windows_gamepad_state")
    .then((frame) => {
      applyFrame(frame);
    })
    .catch(() => {});
}

export function subscribeNativeGamepads(listener: () => void): () => void {
  startNativeGamepadBridge();
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/**
 * Returns `true` when the native Windows app window is confirmed foreground,
 * `false` when confirmed background, or `null` when native bridge is inactive.
 */
export function isNativeAppFocused(): boolean | null {
  return nativeAvailable ? nativeForeground : null;
}

export function getNativeGamepads(): readonly NativeGamepadSnapshot[] {
  return nativePads;
}

/**
 * Merge native Windows XInput snapshots with browser `navigator.getGamepads()`.
 * When native XInput reports active controllers, duplicate WebView2 XInput
 * entries are filtered out to prevent double-trigger jitter while preserving
 * non-XInput HID devices (PlayStation DualSense / Switch Pro / DirectInput).
 */
export function mergeGamepadLists(
  webPads: ArrayLike<GamepadLike | null> | null | undefined,
  nativeList: readonly GamepadLike[] = nativePads,
): GamepadLike[] {
  const connectedNative = Array.from(nativeList ?? []).filter(
    (pad): pad is GamepadLike => pad != null && pad.connected !== false,
  );
  const connectedWeb = Array.from(webPads ?? []).filter(
    (pad): pad is GamepadLike => pad != null && pad.connected !== false,
  );

  if (connectedNative.length === 0) return connectedWeb;

  const dedupedWeb = connectedWeb.filter((pad) => {
    const id = pad.id ?? "";
    // WebView2 labels XInput devices with "(XInput ...)" or "Xbox ... (STANDARD GAMEPAD ...)"
    return !WEB_XINPUT_PATTERN.test(id);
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
    nativePads = [];
    bridgeStarted = false;
    unlistenHandle?.();
    unlistenHandle = null;
    notifyListeners();
    return;
  }
  applyFrame(frame);
}
