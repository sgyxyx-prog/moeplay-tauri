import { afterEach, describe, expect, it } from "vitest";
import type { GamepadLike } from "./gamepadFocus";
import {
  getNativeGamepads,
  isNativeAppFocused,
  mergeGamepadLists,
  setNativeGamepadFrameForTesting,
  type NativeGamepadSnapshot,
} from "./nativeGamepad";

function makeNativePad(slot = 0): NativeGamepadSnapshot {
  return {
    id: `Xbox 360 Controller (XInput Slot ${slot + 1})`,
    index: 100 + slot,
    connected: true,
    mapping: "standard",
    buttons: Array.from({ length: 16 }, () => ({ pressed: false, value: 0 })),
    axes: [0, 0, 0, 0],
  };
}

function makeWebPad(id: string, index = 0): GamepadLike {
  return {
    id,
    index,
    connected: true,
    mapping: "standard",
    buttons: Array.from({ length: 16 }, () => ({ pressed: false, value: 0 })),
    axes: [0, 0],
  };
}

afterEach(() => {
  setNativeGamepadFrameForTesting(null);
});

describe("nativeGamepad merge and focus bridge", () => {
  it("falls back to Web Gamepad API entries when no native XInput pads are present", () => {
    const web = makeWebPad("Xbox 360 Controller (XInput STANDARD GAMEPAD)", 0);
    expect(mergeGamepadLists([web], [])).toEqual([web]);
  });

  it("deduplicates WebView2 XInput entries when native XInput is active while preserving non-XInput HID pads", () => {
    const nativePad = makeNativePad(0);
    const webXInput = makeWebPad("Xbox 360 Controller (XInput STANDARD GAMEPAD)", 0);
    const webDualSense = makeWebPad("DualSense Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 0ce6)", 1);

    const merged = mergeGamepadLists([webXInput, webDualSense], [nativePad]);
    expect(merged).toEqual([nativePad, webDualSense]);
  });

  it("tracks native foreground focus and connected pads from incoming frames", () => {
    expect(isNativeAppFocused()).toBeNull();
    expect(getNativeGamepads()).toEqual([]);

    const pad = makeNativePad(0);
    setNativeGamepadFrameForTesting({
      available: true,
      foreground: true,
      pads: [pad],
    });
    expect(isNativeAppFocused()).toBe(true);
    expect(getNativeGamepads()).toEqual([pad]);

    setNativeGamepadFrameForTesting({
      available: true,
      foreground: false,
      pads: [pad],
    });
    expect(isNativeAppFocused()).toBe(false);
  });
});
