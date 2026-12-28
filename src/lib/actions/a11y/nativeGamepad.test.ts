import { afterEach, describe, expect, it } from "vitest";
import type { GamepadLike } from "./gamepadFocus";
import {
  formatGamepadBattery,
  getNativeGamepadDiagnostics,
  getNativeGamepads,
  isNativeAppFocused,
  mergeGamepadLists,
  readGamepadRumbleEnabled,
  setNativeGamepadFrameForTesting,
  writeGamepadRumbleEnabled,
  type NativeGamepadSnapshot,
} from "./nativeGamepad";

function makeNativePad(slot = 0, overrides: Partial<NativeGamepadSnapshot> = {}): NativeGamepadSnapshot {
  return {
    id: `Xbox 360 Controller (XInput Slot ${slot + 1})`,
    index: 100 + slot,
    connected: true,
    mapping: "standard",
    backend: "xinput",
    buttons: Array.from({ length: 17 }, () => ({ pressed: false, value: 0 })),
    axes: [0, 0, 0, 0],
    ...overrides,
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
  it("falls back to Web Gamepad API entries when no native pads are present", () => {
    const web = makeWebPad("Xbox 360 Controller (XInput STANDARD GAMEPAD)", 0);
    expect(mergeGamepadLists([web], [])).toEqual([web]);
  });

  it("deduplicates WebView2 XInput and matching VID:PID HID entries while preserving distinct pads", () => {
    const nativeXInput = makeNativePad(0);
    const nativeDualSense = makeNativePad(0, {
      id: "DualSense Wireless Controller (wgi-raw Vendor: 054c Product: 0ce6)",
      index: 300,
      backend: "wgi-raw",
      vendorId: 0x054c,
      productId: 0x0ce6,
    });
    const webXInput = makeWebPad("Xbox 360 Controller (XInput STANDARD GAMEPAD)", 0);
    const webDualSense = makeWebPad("DualSense Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 0ce6)", 1);
    const webSwitch = makeWebPad("Pro Controller (STANDARD GAMEPAD Vendor: 057e Product: 2009)", 2);

    const merged = mergeGamepadLists([webXInput, webDualSense, webSwitch], [nativeXInput, nativeDualSense], {
      nativeActive: true,
      documentFocused: true,
    });
    expect(merged).toEqual([nativeXInput, nativeDualSense, webSwitch]);
  });

  it("does not black-hole live WebView2 pads when native backend reports unfocused while document has focus", () => {
    const silencedNative = makeNativePad(0);
    const liveWeb = makeWebPad("Xbox 360 Controller (XInput STANDARD GAMEPAD)", 0);

    const merged = mergeGamepadLists([liveWeb], [silencedNative], {
      nativeActive: false,
      documentFocused: true,
    });
    expect(merged).toEqual([liveWeb]);
  });

  it("tracks native foreground focus, backends, and connected pads from incoming frames", () => {
    expect(isNativeAppFocused()).toBeNull();
    expect(getNativeGamepads()).toEqual([]);

    const pad = makeNativePad(0);
    setNativeGamepadFrameForTesting({
      available: true,
      foreground: true,
      allowBackgroundInput: false,
      backends: ["xinput-ex", "wgi", "winmm"],
      pads: [pad],
    });
    expect(isNativeAppFocused()).toBe(true);
    expect(getNativeGamepads()).toEqual([pad]);
    expect(getNativeGamepadDiagnostics().backends).toEqual(["xinput-ex", "wgi", "winmm"]);
    expect(getNativeGamepadDiagnostics().frameSeq).toBe(1);

    setNativeGamepadFrameForTesting({
      available: true,
      foreground: false,
      allowBackgroundInput: true,
      backends: ["xinput-ex", "wgi", "winmm"],
      pads: [pad],
    });
    expect(isNativeAppFocused()).toBe(false);
    expect(getNativeGamepadDiagnostics().allowBackgroundInput).toBe(true);
  });

  it("formats battery labels and persists tactile rumble toggle", () => {
    expect(formatGamepadBattery("wired")).toBe("有线");
    expect(formatGamepadBattery("full")).toBe("满电");
    expect(formatGamepadBattery("low")).toBe("低电");
    expect(formatGamepadBattery(undefined)).toBe("");

    expect(readGamepadRumbleEnabled()).toBe(true);
    writeGamepadRumbleEnabled(false);
    expect(readGamepadRumbleEnabled()).toBe(false);
    writeGamepadRumbleEnabled(true);
    expect(readGamepadRumbleEnabled()).toBe(true);
  });
});
