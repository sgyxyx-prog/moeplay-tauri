import { beforeEach, describe, expect, it } from "vitest";
import {
  NOVEL_SHELF_KEY,
  estimateNovelReading,
  isInNovelShelf,
  loadNovelShelf,
  splitNovelParagraphs,
  toggleNovelShelf,
} from "./novelShelf";
import type { NovelBook } from "./types";

const sampleBook: NovelBook = {
  id: "book-1",
  source: "gutenberg",
  title: "Pride and Prejudice",
  author: "Jane Austen",
  summary: "Classic novel",
  coverUrl: "https://example.com/cover.jpg",
  sourceUrl: "https://example.com/book-1",
  publicDomain: true,
  subjects: ["Fiction"],
};

beforeEach(() => {
  localStorage.clear();
});

describe("novelShelf", () => {
  it("toggles bookshelf entries and persists them", () => {
    const added = toggleNovelShelf(sampleBook, 123);
    expect(added.added).toBe(true);
    expect(added.items).toHaveLength(1);
    expect(isInNovelShelf(loadNovelShelf(), sampleBook)).toBe(true);

    const removed = toggleNovelShelf(sampleBook, 456);
    expect(removed.added).toBe(false);
    expect(removed.items).toHaveLength(0);
    expect(loadNovelShelf()).toEqual([]);
  });

  it("handles corrupted JSON safely", () => {
    localStorage.setItem(NOVEL_SHELF_KEY, "{broken");
    expect(loadNovelShelf()).toEqual([]);
  });

  it("splits paragraphs and removes blanks", () => {
    expect(splitNovelParagraphs("第一段\n\n  第二段 \r\n\r\n第三段")).toEqual([
      "第一段",
      "第二段",
      "第三段",
    ]);
    expect(splitNovelParagraphs("")).toEqual([]);
  });

  it("estimates character count and reading minutes", () => {
    expect(estimateNovelReading("")).toEqual({ chars: 0, minutes: 0 });
    const text = "字".repeat(900);
    expect(estimateNovelReading(` ${text}\n `)).toEqual({ chars: 900, minutes: 2 });
  });
});
