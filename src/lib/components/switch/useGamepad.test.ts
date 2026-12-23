import { afterEach, describe, expect, it, vi } from "vitest";
import {
  createGamepadFocusRuntime,
  type GamepadClock,
  type GamepadLike,
} from "../../actions/a11y/gamepadFocus";
import { attachGamepad } from "./useGamepad.svelte";
import {
  SCENE_PALETTES,
  contrastRatio,
  ensureReadableAccent,
  fallbackScenePalette,
  paletteToScenePalette,
} from "../BigPicturePage.svelte";

class IdleClock implements GamepadClock {
  now() { return 0; }
  requestFrame() { return 1; }
  cancelFrame() {}
}

function harness() {
  const pad: GamepadLike = {
    connected: true,
    buttons: Array.from({ length: 16 }, () => ({ pressed: false, value: 0 })),
    axes: [0, 0],
  };
  const runtime = createGamepadFocusRuntime({
    navigator: { getGamepads: () => [pad] },
    clock: new IdleClock(),
    hasFocus: () => true,
  });
  cleanups.push(() => runtime.destroy());
  return { pad, runtime };
}

function press(pad: GamepadLike, index: number, value: boolean) {
  const button = pad.buttons[index] as { pressed: boolean; value?: number };
  button.pressed = value;
  button.value = value ? 1 : 0;
}

const cleanups: Array<() => void> = [];
afterEach(() => {
  while (cleanups.length) cleanups.pop()?.();
});

describe("attachGamepad compatibility", () => {
  it("remains a callable detach function and exposes pause/resume controls", () => {
    const { runtime } = harness();
    const attachment = attachGamepad({}, { runtime, id: "compat" });
    expect(typeof attachment).toBe("function");
    expect(attachment.id).toBe("compat");
    attachment.pause();
    attachment.resume();
    attachment.activate();
    attachment.setZone("wheel");
    attachment.setPriority(10);
    attachment.setOverlay(true);
    attachment.setEnabled(true);
    attachment();
    attachment();
    expect(runtime.getActiveScopeId()).toBeNull();
  });

  it("maps D-pad up/down to legacy pageLeft/pageRight handlers", () => {
    const { runtime, pad } = harness();
    const pageLeft = vi.fn();
    const pageRight = vi.fn();
    const detach = attachGamepad({ pageLeft, pageRight }, { runtime });
    runtime.poll(0);

    press(pad, 12, true);
    runtime.poll(1);
    expect(pageLeft).toHaveBeenCalledOnce();
    press(pad, 12, false);
    runtime.poll(2);
    press(pad, 13, true);
    runtime.poll(3);
    expect(pageRight).toHaveBeenCalledOnce();
    detach();
  });

  it("routes only to the newest equal-priority legacy attachment", () => {
    const { runtime, pad } = harness();
    const background = vi.fn();
    const foreground = vi.fn();
    const detachBackground = attachGamepad({ back: background }, { runtime });
    const detachForeground = attachGamepad({ back: foreground }, { runtime });
    runtime.poll(0);

    press(pad, 1, true);
    runtime.poll(1);
    expect(foreground).toHaveBeenCalledOnce();
    expect(background).not.toHaveBeenCalled();

    press(pad, 1, false);
    runtime.poll(2);
    detachForeground();
    runtime.poll(3);
    press(pad, 1, true);
    runtime.poll(4);
    expect(background).toHaveBeenCalledOnce();
    detachBackground();
  });
});

function hexToRgb(hex: string) {
  const clean = hex.replace("#", "");
  return {
    r: parseInt(clean.slice(0, 2), 16),
    g: parseInt(clean.slice(2, 4), 16),
    b: parseInt(clean.slice(4, 6), 16),
  };
}

describe("Big Picture dynamic palette helpers", () => {
  it("wraps safely into curated fallback SCENE_PALETTES", () => {
    expect(fallbackScenePalette(0)).toEqual(SCENE_PALETTES[0]);
    expect(fallbackScenePalette(SCENE_PALETTES.length + 2)).toEqual(SCENE_PALETTES[2]);
    expect(fallbackScenePalette(-1)).toEqual(SCENE_PALETTES[SCENE_PALETTES.length - 1]);
    expect(fallbackScenePalette(Number.NaN).source).toBe("fallback");
  });

  it("falls back to curated palettes when extracted palette is missing or not from media", () => {
    expect(paletteToScenePalette(null, 1)).toEqual(SCENE_PALETTES[1]);
    expect(
      paletteToScenePalette(
        {
          primary: { r: 20, g: 30, b: 40 },
          secondary: { r: 50, g: 60, b: 70 },
          accent: { r: 10, g: 20, b: 30 },
          surface: { r: 8, g: 9, b: 12 },
          foreground: { r: 245, g: 245, b: 245 },
          isDark: true,
          source: "fallback",
        },
        3,
      ),
    ).toEqual(SCENE_PALETTES[3]);
  });

  it("lifts dark extracted accents to maintain readable contrast on stage and action pills", () => {
    const stageBg = { r: 8, g: 9, b: 12 };
    const lifted = ensureReadableAccent({ r: 18, g: 24, b: 56 }, stageBg);
    expect(contrastRatio(lifted, stageBg)).toBeGreaterThanOrEqual(4.5);

    const resolved = paletteToScenePalette(
      {
        primary: { r: 18, g: 24, b: 56 },
        secondary: { r: 44, g: 52, b: 92 },
        accent: { r: 18, g: 24, b: 56 },
        surface: stageBg,
        foreground: { r: 248, g: 246, b: 240 },
        isDark: true,
        source: "media",
      },
      0,
    );

    expect(resolved.source).toBe("media");
    expect(contrastRatio(hexToRgb(resolved.accent), stageBg)).toBeGreaterThanOrEqual(4.5);
    expect(contrastRatio(hexToRgb(resolved.accent), hexToRgb(resolved.onAccent))).toBeGreaterThanOrEqual(4.5);
  });
});
