// 小说本地书架与阅读排版辅助（localStorage 持久化，无额外 Tauri 命令）。
import type { NovelBook } from "./types";

export const NOVEL_SHELF_KEY = "moeplay-novel-shelf-v1";

export type NovelFontFamily = "serif" | "sans";
export type NovelMeasure = "narrow" | "normal" | "wide";
export type NovelTheme = "dark" | "ink" | "paper" | "sepia";

export interface NovelShelfEntry {
  key: string;
  book: NovelBook;
  savedAt: number;
}

export function novelShelfKey(book: Pick<NovelBook, "source" | "id">): string {
  return `${book.source}:${book.id}`;
}

function getStorage(): Storage | null {
  try {
    return typeof localStorage === "undefined" ? null : localStorage;
  } catch {
    return null;
  }
}

export function loadNovelShelf(): NovelShelfEntry[] {
  const storage = getStorage();
  if (!storage) return [];
  try {
    const raw = storage.getItem(NOVEL_SHELF_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter((entry): entry is NovelShelfEntry => {
        return (
          Boolean(entry) &&
          typeof entry === "object" &&
          Boolean(entry.book) &&
          typeof entry.book.source === "string" &&
          typeof entry.book.id === "string" &&
          typeof entry.book.title === "string"
        );
      })
      .map((entry) => ({
        key: typeof entry.key === "string" && entry.key ? entry.key : novelShelfKey(entry.book),
        book: entry.book,
        savedAt: typeof entry.savedAt === "number" && Number.isFinite(entry.savedAt) ? entry.savedAt : 0,
      }))
      .sort((a, b) => b.savedAt - a.savedAt);
  } catch {
    return [];
  }
}

function saveNovelShelf(items: readonly NovelShelfEntry[]): void {
  const storage = getStorage();
  if (!storage) return;
  try {
    storage.setItem(NOVEL_SHELF_KEY, JSON.stringify(items));
  } catch {
    // 忽略配额溢出或隐私模式禁用
  }
}

export function isInNovelShelf(
  list: readonly NovelShelfEntry[],
  book: Pick<NovelBook, "source" | "id">,
): boolean {
  const key = novelShelfKey(book);
  return list.some((item) => item.key === key);
}

export function toggleNovelShelf(book: NovelBook, now = Date.now()): {
  items: NovelShelfEntry[];
  added: boolean;
} {
  const key = novelShelfKey(book);
  const current = loadNovelShelf();
  const exists = current.some((item) => item.key === key);
  const next = exists
    ? current.filter((item) => item.key !== key)
    : [{ key, book: JSON.parse(JSON.stringify(book)) as NovelBook, savedAt: now }, ...current];
  saveNovelShelf(next);
  return { items: next, added: !exists };
}

export function splitNovelParagraphs(content: string): string[] {
  if (!content) return [];
  return content
    .split(/\r?\n+/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0);
}

export function estimateNovelReading(content: string): { chars: number; minutes: number } {
  if (!content) return { chars: 0, minutes: 0 };
  const chars = content.replace(/\s+/g, "").length;
  if (chars === 0) return { chars: 0, minutes: 0 };
  return { chars, minutes: Math.max(1, Math.round(chars / 450)) };
}
