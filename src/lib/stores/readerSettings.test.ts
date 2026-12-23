// readerSettings.ts 单测（spec §6.1 U10~U13）
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  clampReaderPreferences,
  createReaderSettingsStore,
  DEFAULT_READER_PREFERENCES,
  DEFAULT_SETTINGS,
  getReaderPaperTokens,
  GLOBAL_SETTINGS_KEY,
  loadSettings,
  mangaSettingsKey,
  READER_PREFERENCES_KEY,
  readReaderPreferences,
  saveReaderPreferences,
  saveSettings,
} from "./readerSettings";

beforeEach(() => {
  localStorage.clear();
  vi.restoreAllMocks();
});

describe("loadSettings / saveSettings", () => {
  it("U10：无存储时返回内置默认 {single, rtl, false}", () => {
    expect(loadSettings()).toEqual(DEFAULT_SETTINGS);
    expect(loadSettings("manga-a")).toEqual(DEFAULT_SETTINGS);
  });

  it("U11：单漫画覆盖优先于全局（全局 dual + 漫画A single）", () => {
    saveSettings(null, { pageMode: "dual" });
    saveSettings("manga-a", { pageMode: "single" });

    expect(loadSettings("manga-a").pageMode).toBe("single");
    expect(loadSettings("manga-a").direction).toBe("rtl"); // 未覆盖字段回落到全局/默认
    expect(loadSettings("manga-b").pageMode).toBe("dual");
  });

  it("U12：localStorage JSON 损坏 → 回退默认并 warn，不抛异常", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    localStorage.setItem(GLOBAL_SETTINGS_KEY, "{ not valid json ");
    expect(loadSettings()).toEqual(DEFAULT_SETTINGS);
    expect(warn).toHaveBeenCalled();
  });

  it("U12b：损坏的单漫画键不污染全局读取", () => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
    saveSettings(null, { pageMode: "dual" });
    localStorage.setItem(mangaSettingsKey("manga-a"), "oops");
    expect(loadSettings("manga-a").pageMode).toBe("dual"); // 全局兜底
  });

  it("saveSettings 对单漫画键写 Partial（merge 语义，不写死全局值）", () => {
    saveSettings("manga-a", { pageMode: "dual" });
    const raw = JSON.parse(localStorage.getItem(mangaSettingsKey("manga-a"))!);
    expect(raw).toEqual({ pageMode: "dual" }); // 只有被覆盖的字段
  });

  it("saveSettings 对全局键写完整 ReaderSettings（merge 语义）", () => {
    saveSettings(null, { direction: "ltr" });
    const raw = JSON.parse(localStorage.getItem(GLOBAL_SETTINGS_KEY)!);
    expect(raw.direction).toBe("ltr");
    expect(raw.pageMode).toBe("single");
    expect(raw.forceNarrowDual).toBe(false);
  });

  it("sanitize：写入非法枚举被丢弃", () => {
    saveSettings(null, { pageMode: "weird" as never });
    expect(loadSettings().pageMode).toBe("single");
  });

  it("Android 默认双页，但全局和单漫画覆盖仍按优先级生效", () => {
    expect(loadSettings("android-a", { android: true }).pageMode).toBe("dual");
    saveSettings(null, { pageMode: "single" });
    expect(loadSettings("android-a", { android: true }).pageMode).toBe("single");
    saveSettings("android-a", { pageMode: "dual" });
    expect(loadSettings("android-a", { android: true }).pageMode).toBe("dual");
  });
});

describe("createReaderSettingsStore", () => {
  it("U13：store update 后单漫画键被写入", () => {
    const store = createReaderSettingsStore("manga-a");
    store.update((settings) => ({ ...settings, direction: "ltr" }));
    const raw = JSON.parse(localStorage.getItem(mangaSettingsKey("manga-a"))!);
    expect(raw.direction).toBe("ltr");
  });

  it("store set 后键被写入完整值", () => {
    const store = createReaderSettingsStore("manga-b");
    store.set({ pageMode: "dual", direction: "ltr", forceNarrowDual: true });
    const raw = JSON.parse(localStorage.getItem(mangaSettingsKey("manga-b"))!);
    expect(raw).toEqual({ pageMode: "dual", direction: "ltr", forceNarrowDual: true });
  });

  it("创建时读取既有单漫画覆盖", () => {
    saveSettings("manga-c", { pageMode: "dual" });
    const store = createReaderSettingsStore("manga-c");
    let value: { pageMode: string } | undefined;
    store.subscribe((v) => (value = v))();
    expect(value?.pageMode).toBe("dual");
  });
});

describe("Bunkobon ReaderPreferences & paper presets", () => {
  it("映射 4 套纸张预设的主背景/文字色与辅色令牌", () => {
    expect(getReaderPaperTokens("kinari-washi")).toMatchObject({
      bg: "#F4EFE6",
      text: "#27231E",
      isLight: true,
    });
    expect(getReaderPaperTokens("warm-ink")).toMatchObject({
      bg: "#181716",
      text: "#EAE3D6",
      isLight: false,
    });
    expect(getReaderPaperTokens("matcha-mist")).toMatchObject({
      bg: "#131A16",
      text: "#DCE5DC",
      isLight: false,
    });
    expect(getReaderPaperTokens("oled-noir")).toMatchObject({
      bg: "#050505",
      text: "#D6D1C8",
      isLight: false,
    });

    for (const preset of ["kinari-washi", "warm-ink", "matcha-mist", "oled-noir"] as const) {
      const tokens = getReaderPaperTokens(preset);
      expect(tokens.muted).toBeTruthy();
      expect(tokens.border).toBeTruthy();
      expect(tokens.accent).toBeTruthy();
      expect(tokens.hairline).toBeTruthy();
    }
  });

  it("clampReaderPreferences 严格钳制排版边界并回退非法值", () => {
    expect(
      clampReaderPreferences({
        fontSizePx: 8,
        lineHeight: 0.9,
        maxMeasureCh: 20,
        paragraphSpacingEm: 0.1,
      }),
    ).toMatchObject({
      fontSizePx: 15,
      lineHeight: 1.6,
      maxMeasureCh: 52,
      paragraphSpacingEm: 0.6,
    });

    expect(
      clampReaderPreferences({
        fontSizePx: 42,
        lineHeight: 3.1,
        maxMeasureCh: 120,
        paragraphSpacingEm: 2.5,
      }),
    ).toMatchObject({
      fontSizePx: 28,
      lineHeight: 2.2,
      maxMeasureCh: 80,
      paragraphSpacingEm: 1.4,
    });

    expect(
      clampReaderPreferences({
        paper: "unknown" as never,
        fontFamily: "comic" as never,
        layoutMode: "grid" as never,
        fontSizePx: Number.NaN,
        lineHeight: Number.POSITIVE_INFINITY,
        firstLineIndent: "yes" as never,
        autoHideChrome: 1 as never,
      }),
    ).toEqual(DEFAULT_READER_PREFERENCES);
  });

  it("readReaderPreferences / saveReaderPreferences 支持增量合并持久化与损坏回退", () => {
    expect(readReaderPreferences()).toEqual(DEFAULT_READER_PREFERENCES);

    const saved = saveReaderPreferences({
      paper: "kinari-washi",
      fontSizePx: 22,
      layoutMode: "paged-two-column",
    });
    expect(saved.paper).toBe("kinari-washi");
    expect(saved.fontSizePx).toBe(22);
    expect(saved.layoutMode).toBe("paged-two-column");
    expect(saved.lineHeight).toBe(DEFAULT_READER_PREFERENCES.lineHeight);
    expect(readReaderPreferences()).toEqual(saved);

    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    localStorage.setItem(READER_PREFERENCES_KEY, "{broken json");
    expect(readReaderPreferences()).toEqual(DEFAULT_READER_PREFERENCES);
    expect(warn).toHaveBeenCalled();
  });
});
