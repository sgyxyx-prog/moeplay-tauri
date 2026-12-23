// 阅读器设置持久化 store（FR-11）
//
// 采用「全局默认 + 单漫画覆盖」两级 localStorage 存储：
//   - 全局默认：localStorage["reader:settings:global"]           → ReaderSettings
//   - 单漫画覆盖：localStorage["reader:settings:manga:{contentId}"] → Partial<ReaderSettings>
// 读取优先级：单漫画覆盖 > 全局默认 > 内置默认值。
//
// 轻量偏好走 localStorage，**不允许**写入 SQLite（避免阻塞），这是本任务的既定决策。

import { writable, type Writable } from "svelte/store";

export type PageMode = 'single' | 'dual';
export type ReadingDirection = 'ltr' | 'rtl';

export interface ReaderSettings {
  pageMode: PageMode;
  /** 默认 'rtl'（日漫从右往左） */
  direction: ReadingDirection;
  /** 窗口 <800px 时用户选择"仍要双页" */
  forceNarrowDual: boolean;
}

export const DEFAULT_SETTINGS: ReaderSettings = {
  pageMode: 'single',
  direction: 'rtl',
  forceNarrowDual: false,
};

export interface ReaderSettingsLoadOptions {
  /** Android media readers start in dual-page mode unless a saved override exists. */
  android?: boolean;
}

export const GLOBAL_SETTINGS_KEY = 'reader:settings:global';

export function mangaSettingsKey(contentId: string): string {
  return `reader:settings:manga:${contentId}`;
}

function storage(): Storage | null {
  return typeof localStorage === 'undefined' ? null : localStorage;
}

function isPageMode(value: unknown): value is PageMode {
  return value === 'single' || value === 'dual';
}

function isReadingDirection(value: unknown): value is ReadingDirection {
  return value === 'ltr' || value === 'rtl';
}

/** 只保留合法字段，丢弃 JSON 中混入的脏数据。 */
function sanitize(patch: Partial<ReaderSettings>): Partial<ReaderSettings> {
  const clean: Partial<ReaderSettings> = {};
  if (isPageMode(patch.pageMode)) clean.pageMode = patch.pageMode;
  if (isReadingDirection(patch.direction)) clean.direction = patch.direction;
  if (typeof patch.forceNarrowDual === 'boolean') clean.forceNarrowDual = patch.forceNarrowDual;
  return clean;
}

function readParsed(key: string): Partial<ReaderSettings> | null {
  const store = storage();
  if (!store) return null;
  const raw = store.getItem(key);
  if (!raw) return null;
  try {
    const parsed = JSON.parse(raw) as Partial<ReaderSettings>;
    return parsed && typeof parsed === 'object' ? sanitize(parsed) : null;
  } catch (error) {
    // JSON 损坏：回退默认并 warn，不抛异常（U12）。
    console.warn(`[readerSettings] 设置 JSON 解析失败，回退默认（key=${key}）`, error);
    return null;
  }
}

/**
 * 读取设置：合并「默认 ← 全局 ← 单漫画覆盖」。
 * `contentId` 缺省时只读全局层。
 */
export function loadSettings(contentId?: string, options: ReaderSettingsLoadOptions = {}): ReaderSettings {
  const result: ReaderSettings = { ...DEFAULT_SETTINGS, ...(options.android ? { pageMode: 'dual' as const } : {}) };
  Object.assign(result, readParsed(GLOBAL_SETTINGS_KEY));
  if (contentId) Object.assign(result, readParsed(mangaSettingsKey(contentId)));
  return result;
}

/**
 * 保存设置。
 * - `contentId` 为 null → 写全局键（merge 语义）；
 * - `contentId` 给定 → 写 `reader:settings:manga:{contentId}` 键（Partial merge 语义，
 *   仅覆盖本次 patch 的字段，不把全局设置快照写死进单漫画键）。
 */
export function saveSettings(contentId: string | null, patch: Partial<ReaderSettings>): void {
  const store = storage();
  if (!store) return;
  const clean = sanitize(patch);
  if (contentId === null) {
    const next = { ...DEFAULT_SETTINGS, ...readParsed(GLOBAL_SETTINGS_KEY), ...clean };
    store.setItem(GLOBAL_SETTINGS_KEY, JSON.stringify(next));
  } else {
    const next = { ...readParsed(mangaSettingsKey(contentId)), ...clean };
    store.setItem(mangaSettingsKey(contentId), JSON.stringify(next));
  }
}

/**
 * 创建绑定到指定漫画的 Svelte `writable<ReaderSettings>`，其 `set/update`
 * 自动调用 `saveSettings(contentId, …)` 实现持久化（U13）。
 */
export function createReaderSettingsStore(contentId: string, options: ReaderSettingsLoadOptions = {}): Writable<ReaderSettings> {
  let current = loadSettings(contentId, options);
  const { subscribe, set: rawSet } = writable<ReaderSettings>(current);
  return {
    subscribe,
    set(value: ReaderSettings) {
      current = value;
      saveSettings(contentId, value);
      rawSet(value);
    },
    update(fn: (value: ReaderSettings) => ReaderSettings) {
      const next = fn(current);
      current = next;
      saveSettings(contentId, next);
      rawSet(next);
    },
  };
}

// ---------------------------------------------------------------------------
// Bunkobon editorial reader preferences (paper preset, typography, layout)
// ---------------------------------------------------------------------------

export type ReaderPaperPreset = "kinari-washi" | "warm-ink" | "matcha-mist" | "oled-noir";
export type ReaderFontFamily = "serif-mincho" | "sans-clean" | "rounded-jp";
export type ReaderLayoutMode = "scroll-continuous" | "paged-two-column";

export interface ReaderPreferences {
  paper: ReaderPaperPreset;
  fontFamily: ReaderFontFamily;
  fontSizePx: number;         // clamped 15..28, default 18
  lineHeight: number;         // clamped 1.6..2.2, default 1.9
  maxMeasureCh: number;       // clamped 52..80, default 65
  paragraphSpacingEm: number; // clamped 0.6..1.4, default 0.95
  firstLineIndent: boolean;   // default true
  layoutMode: ReaderLayoutMode; // default "scroll-continuous"
  autoHideChrome: boolean;    // default true
}

export interface ReaderPaperTokens {
  paper: ReaderPaperPreset;
  label: string;
  bg: string;
  text: string;
  muted: string;
  surface: string;
  chromeBg: string;
  border: string;
  hairline: string;
  accent: string;
  accentSoft: string;
  grainOpacity: number;
  isLight: boolean;
}

export const READER_PREFERENCES_KEY = 'reader:preferences:global';

export const DEFAULT_READER_PREFERENCES: ReaderPreferences = {
  paper: "warm-ink",
  fontFamily: "serif-mincho",
  fontSizePx: 18,
  lineHeight: 1.9,
  maxMeasureCh: 65,
  paragraphSpacingEm: 0.95,
  firstLineIndent: true,
  layoutMode: "scroll-continuous",
  autoHideChrome: true,
};

const READER_PAPER_TOKENS: Record<ReaderPaperPreset, ReaderPaperTokens> = {
  "kinari-washi": {
    paper: "kinari-washi",
    label: "生成和纸",
    bg: "#F4EFE6",
    text: "#27231E",
    muted: "#6E6559",
    surface: "#EBE4D7",
    chromeBg: "rgba(244, 239, 230, 0.86)",
    border: "rgba(39, 35, 30, 0.14)",
    hairline: "rgba(39, 35, 30, 0.22)",
    accent: "#9B4A3C",
    accentSoft: "rgba(155, 74, 60, 0.12)",
    grainOpacity: 0.045,
    isLight: true,
  },
  "warm-ink": {
    paper: "warm-ink",
    label: "暖墨",
    bg: "#181716",
    text: "#EAE3D6",
    muted: "#A89F91",
    surface: "#22201E",
    chromeBg: "rgba(24, 23, 22, 0.84)",
    border: "rgba(234, 227, 214, 0.12)",
    hairline: "rgba(234, 227, 214, 0.2)",
    accent: "#D48A6A",
    accentSoft: "rgba(212, 138, 106, 0.15)",
    grainOpacity: 0.032,
    isLight: false,
  },
  "matcha-mist": {
    paper: "matcha-mist",
    label: "抹茶雾",
    bg: "#131A16",
    text: "#DCE5DC",
    muted: "#92A396",
    surface: "#1A241E",
    chromeBg: "rgba(19, 26, 22, 0.84)",
    border: "rgba(220, 229, 220, 0.12)",
    hairline: "rgba(220, 229, 220, 0.2)",
    accent: "#8EB897",
    accentSoft: "rgba(142, 184, 151, 0.15)",
    grainOpacity: 0.03,
    isLight: false,
  },
  "oled-noir": {
    paper: "oled-noir",
    label: "纯黑夜读",
    bg: "#050505",
    text: "#D6D1C8",
    muted: "#8A847B",
    surface: "#111110",
    chromeBg: "rgba(5, 5, 5, 0.88)",
    border: "rgba(214, 209, 200, 0.12)",
    hairline: "rgba(214, 209, 200, 0.18)",
    accent: "#C8A882",
    accentSoft: "rgba(200, 168, 130, 0.14)",
    grainOpacity: 0.02,
    isLight: false,
  },
};

export const READER_PAPER_PRESETS: readonly ReaderPaperPreset[] = [
  "kinari-washi",
  "warm-ink",
  "matcha-mist",
  "oled-noir",
];

function isPaperPreset(value: unknown): value is ReaderPaperPreset {
  return value === "kinari-washi" || value === "warm-ink" || value === "matcha-mist" || value === "oled-noir";
}

function isFontFamily(value: unknown): value is ReaderFontFamily {
  return value === "serif-mincho" || value === "sans-clean" || value === "rounded-jp";
}

function isLayoutMode(value: unknown): value is ReaderLayoutMode {
  return value === "scroll-continuous" || value === "paged-two-column";
}

function clampNumeric(value: unknown, min: number, max: number, fallback: number, decimals = 0): number {
  if (typeof value !== "number" || !Number.isFinite(value)) return fallback;
  const clamped = Math.min(max, Math.max(min, value));
  if (decimals <= 0) return Math.round(clamped);
  const factor = 10 ** decimals;
  return Math.round(clamped * factor) / factor;
}

export function clampReaderPreferences(input?: Partial<ReaderPreferences> | null): ReaderPreferences {
  const source = input && typeof input === "object" ? input : {};
  return {
    paper: isPaperPreset(source.paper) ? source.paper : DEFAULT_READER_PREFERENCES.paper,
    fontFamily: isFontFamily(source.fontFamily) ? source.fontFamily : DEFAULT_READER_PREFERENCES.fontFamily,
    fontSizePx: clampNumeric(source.fontSizePx, 15, 28, DEFAULT_READER_PREFERENCES.fontSizePx, 0),
    lineHeight: clampNumeric(source.lineHeight, 1.6, 2.2, DEFAULT_READER_PREFERENCES.lineHeight, 2),
    maxMeasureCh: clampNumeric(source.maxMeasureCh, 52, 80, DEFAULT_READER_PREFERENCES.maxMeasureCh, 0),
    paragraphSpacingEm: clampNumeric(source.paragraphSpacingEm, 0.6, 1.4, DEFAULT_READER_PREFERENCES.paragraphSpacingEm, 2),
    firstLineIndent: typeof source.firstLineIndent === "boolean" ? source.firstLineIndent : DEFAULT_READER_PREFERENCES.firstLineIndent,
    layoutMode: isLayoutMode(source.layoutMode) ? source.layoutMode : DEFAULT_READER_PREFERENCES.layoutMode,
    autoHideChrome: typeof source.autoHideChrome === "boolean" ? source.autoHideChrome : DEFAULT_READER_PREFERENCES.autoHideChrome,
  };
}

export function readReaderPreferences(): ReaderPreferences {
  const store = storage();
  if (!store) return { ...DEFAULT_READER_PREFERENCES };
  const raw = store.getItem(READER_PREFERENCES_KEY);
  if (!raw) return { ...DEFAULT_READER_PREFERENCES };
  try {
    const parsed = JSON.parse(raw) as Partial<ReaderPreferences>;
    return clampReaderPreferences(parsed);
  } catch (error) {
    console.warn(`[readerSettings] 阅读排版偏好解析失败，回退默认（key=${READER_PREFERENCES_KEY}）`, error);
    return { ...DEFAULT_READER_PREFERENCES };
  }
}

export function saveReaderPreferences(patch: Partial<ReaderPreferences>): ReaderPreferences {
  const current = readReaderPreferences();
  const next = clampReaderPreferences({ ...current, ...patch });
  const store = storage();
  if (store) {
    store.setItem(READER_PREFERENCES_KEY, JSON.stringify(next));
  }
  return next;
}

export function getReaderPaperTokens(paper: ReaderPaperPreset): ReaderPaperTokens {
  return READER_PAPER_TOKENS[isPaperPreset(paper) ? paper : DEFAULT_READER_PREFERENCES.paper];
}

export function getReaderFontStack(fontFamily: ReaderFontFamily): string {
  switch (fontFamily) {
    case "sans-clean":
      return 'var(--v2-font-body, "Noto Sans SC", "Microsoft YaHei UI", ui-sans-serif, system-ui, sans-serif)';
    case "rounded-jp":
      return '"Zen Maru Gothic", "Hiragino Maru Gothic ProN", "Resource Han Rounded CN", "Noto Sans SC", "Microsoft YaHei UI", ui-sans-serif, sans-serif';
    case "serif-mincho":
    default:
      return 'var(--v2-font-serif-reading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif)';
  }
}
