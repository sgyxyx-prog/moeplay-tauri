// Breeze 漫画本地书架与阅读器偏好（localStorage 持久化，无额外 Tauri 命令）。
import type { BreezeRecord } from "../../api/breeze";

export const BREEZE_FAVORITES_KEY = "moeplay:breeze-favorites-v1";
export const BREEZE_READER_PREFS_KEY = "moeplay:breeze-reader-prefs-v1";

export interface BreezeFavorite {
  key: string;
  uuid: string;
  pluginName: string;
  comicId: string;
  title: string;
  coverUrl: string;
  creator?: string;
  extern: BreezeRecord;
  savedAt: number;
}

export type BreezeReadMode = "webtoon" | "single" | "double";
export type BreezeReadDirection = "ltr" | "rtl";
export type BreezePaperTone = "cinema" | "dark" | "warm";

export interface BreezeReaderPrefs {
  mode: BreezeReadMode;
  direction: BreezeReadDirection;
  widthPct: number;
  paper: BreezePaperTone;
}

export const DEFAULT_BREEZE_READER_PREFS: Readonly<BreezeReaderPrefs> = Object.freeze({
  mode: "webtoon",
  direction: "rtl",
  widthPct: 86,
  paper: "cinema",
});

export function breezeFavoriteKey(uuid: string, comicId: string): string {
  return `${uuid}:${comicId}`;
}

export function clampWidthPct(value: number): number {
  if (!Number.isFinite(value)) return DEFAULT_BREEZE_READER_PREFS.widthPct;
  return Math.max(55, Math.min(100, Math.round(value)));
}

function getStorage(): Storage | null {
  try {
    return typeof localStorage === "undefined" ? null : localStorage;
  } catch {
    return null;
  }
}

export function loadBreezeFavorites(): BreezeFavorite[] {
  const storage = getStorage();
  if (!storage) return [];
  try {
    const raw = storage.getItem(BREEZE_FAVORITES_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter((entry): entry is BreezeFavorite => {
        return (
          Boolean(entry) &&
          typeof entry === "object" &&
          typeof entry.uuid === "string" &&
          typeof entry.comicId === "string" &&
          typeof entry.title === "string"
        );
      })
      .map((entry) => ({
        key: typeof entry.key === "string" && entry.key ? entry.key : breezeFavoriteKey(entry.uuid, entry.comicId),
        uuid: entry.uuid,
        pluginName: typeof entry.pluginName === "string" ? entry.pluginName : "",
        comicId: entry.comicId,
        title: entry.title,
        coverUrl: typeof entry.coverUrl === "string" ? entry.coverUrl : "",
        creator: typeof entry.creator === "string" ? entry.creator : undefined,
        extern: entry.extern && typeof entry.extern === "object" && !Array.isArray(entry.extern) ? entry.extern : {},
        savedAt: typeof entry.savedAt === "number" && Number.isFinite(entry.savedAt) ? entry.savedAt : 0,
      }))
      .sort((a, b) => b.savedAt - a.savedAt);
  } catch {
    return [];
  }
}

function saveBreezeFavorites(items: readonly BreezeFavorite[]): void {
  const storage = getStorage();
  if (!storage) return;
  try {
    storage.setItem(BREEZE_FAVORITES_KEY, JSON.stringify(items));
  } catch {
    // 忽略配额溢出或隐私模式禁用
  }
}

export function isBreezeFavorite(list: readonly BreezeFavorite[], uuid: string, comicId: string): boolean {
  const key = breezeFavoriteKey(uuid, comicId);
  return list.some((item) => item.key === key);
}

export function toggleBreezeFavorite(
  fav: Omit<BreezeFavorite, "key" | "savedAt"> & { key?: string; savedAt?: number },
): { items: BreezeFavorite[]; added: boolean } {
  const key = fav.key || breezeFavoriteKey(fav.uuid, fav.comicId);
  const current = loadBreezeFavorites();
  const exists = current.some((item) => item.key === key);
  let next: BreezeFavorite[];
  if (exists) {
    next = current.filter((item) => item.key !== key);
  } else {
    const entry: BreezeFavorite = {
      key,
      uuid: fav.uuid,
      pluginName: fav.pluginName,
      comicId: fav.comicId,
      title: fav.title,
      coverUrl: fav.coverUrl,
      creator: fav.creator,
      extern: fav.extern ?? {},
      savedAt: fav.savedAt ?? Date.now(),
    };
    next = [entry, ...current];
  }
  saveBreezeFavorites(next);
  return { items: next, added: !exists };
}

export function loadBreezeReaderPrefs(): BreezeReaderPrefs {
  const storage = getStorage();
  if (!storage) return { ...DEFAULT_BREEZE_READER_PREFS };
  try {
    const raw = storage.getItem(BREEZE_READER_PREFS_KEY);
    if (!raw) return { ...DEFAULT_BREEZE_READER_PREFS };
    const parsed = JSON.parse(raw) as Partial<BreezeReaderPrefs> | null;
    if (!parsed || typeof parsed !== "object") return { ...DEFAULT_BREEZE_READER_PREFS };
    const mode: BreezeReadMode =
      parsed.mode === "single" || parsed.mode === "double" || parsed.mode === "webtoon"
        ? parsed.mode
        : DEFAULT_BREEZE_READER_PREFS.mode;
    const direction: BreezeReadDirection =
      parsed.direction === "ltr" || parsed.direction === "rtl"
        ? parsed.direction
        : DEFAULT_BREEZE_READER_PREFS.direction;
    const paper: BreezePaperTone =
      parsed.paper === "cinema" || parsed.paper === "dark" || parsed.paper === "warm"
        ? parsed.paper
        : DEFAULT_BREEZE_READER_PREFS.paper;
    return {
      mode,
      direction,
      widthPct: clampWidthPct(typeof parsed.widthPct === "number" ? parsed.widthPct : DEFAULT_BREEZE_READER_PREFS.widthPct),
      paper,
    };
  } catch {
    return { ...DEFAULT_BREEZE_READER_PREFS };
  }
}

export function saveBreezeReaderPrefs(prefs: BreezeReaderPrefs): BreezeReaderPrefs {
  const normalized: BreezeReaderPrefs = {
    mode: prefs.mode === "single" || prefs.mode === "double" ? prefs.mode : "webtoon",
    direction: prefs.direction === "ltr" ? "ltr" : "rtl",
    widthPct: clampWidthPct(prefs.widthPct),
    paper: prefs.paper === "dark" || prefs.paper === "warm" ? prefs.paper : "cinema",
  };
  const storage = getStorage();
  if (storage) {
    try {
      storage.setItem(BREEZE_READER_PREFS_KEY, JSON.stringify(normalized));
    } catch {
      // 忽略存储限制
    }
  }
  return normalized;
}

/**
 * 构建双页跨屏序列：
 * - total <= 0 -> []
 * - total <= 2 -> [[0, 1]] (或 [[0]])
 * - total > 2 -> 封面独占 [0]，随后两两配对 [1, 2], [3, 4], ...
 */
export function buildBreezeDoublePages(total: number): number[][] {
  const count = Math.max(0, Math.floor(total));
  if (count === 0) return [];
  if (count === 1) return [[0]];
  if (count === 2) return [[0, 1]];
  const spreads: number[][] = [[0]];
  for (let i = 1; i < count; i += 2) {
    if (i + 1 < count) spreads.push([i, i + 1]);
    else spreads.push([i]);
  }
  return spreads;
}
