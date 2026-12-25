import { beforeEach, describe, expect, it } from "vitest";
import {
  BREEZE_FAVORITES_KEY,
  BREEZE_READER_PREFS_KEY,
  buildBreezeDoublePages,
  clampWidthPct,
  isBreezeFavorite,
  loadBreezeFavorites,
  loadBreezeReaderPrefs,
  saveBreezeReaderPrefs,
  toggleBreezeFavorite,
} from "./breezeShelf";

beforeEach(() => {
  localStorage.clear();
});

describe("breezeShelf", () => {
  it("toggles favorites and persists them in localStorage", () => {
    const first = toggleBreezeFavorite({
      uuid: "md",
      pluginName: "MangaDex",
      comicId: "c1",
      title: "芙莉莲",
      coverUrl: "https://example.com/1.jpg",
      extern: {},
      savedAt: 100,
    });
    expect(first.added).toBe(true);
    expect(first.items).toHaveLength(1);
    expect(isBreezeFavorite(loadBreezeFavorites(), "md", "c1")).toBe(true);

    const removed = toggleBreezeFavorite({
      uuid: "md",
      pluginName: "MangaDex",
      comicId: "c1",
      title: "芙莉莲",
      coverUrl: "https://example.com/1.jpg",
      extern: {},
    });
    expect(removed.added).toBe(false);
    expect(removed.items).toHaveLength(0);
    expect(loadBreezeFavorites()).toEqual([]);
  });

  it("handles corrupted favorites JSON gracefully", () => {
    localStorage.setItem(BREEZE_FAVORITES_KEY, "{not-json");
    expect(loadBreezeFavorites()).toEqual([]);
  });

  it("persists and clamps reader preferences", () => {
    saveBreezeReaderPrefs({ mode: "double", direction: "ltr", widthPct: 140, paper: "warm" });
    expect(loadBreezeReaderPrefs()).toEqual({
      mode: "double",
      direction: "ltr",
      widthPct: 100,
      paper: "warm",
    });
    expect(clampWidthPct(10)).toBe(55);
    localStorage.setItem(BREEZE_READER_PREFS_KEY, "invalid");
    expect(loadBreezeReaderPrefs()).toEqual({
      mode: "webtoon",
      direction: "rtl",
      widthPct: 86,
      paper: "cinema",
    });
  });

  it("builds double-page spreads with cover solo when > 2 pages", () => {
    expect(buildBreezeDoublePages(0)).toEqual([]);
    expect(buildBreezeDoublePages(1)).toEqual([[0]]);
    expect(buildBreezeDoublePages(2)).toEqual([[0, 1]]);
    expect(buildBreezeDoublePages(5)).toEqual([[0], [1, 2], [3, 4]]);
    expect(buildBreezeDoublePages(6)).toEqual([[0], [1, 2], [3, 4], [5]]);
  });
});
