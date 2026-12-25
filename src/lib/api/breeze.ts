// Breeze 漫画插件：命令封装 + 契约归一化。
//
// Breeze 插件的返回值由社区约定（SearchResultContract / ComicDetailContract /
// ReadSnapshot），不同插件偶尔会在 data 外包一层，这里统一整理成前端稳定的结构。

import { invokeCmd } from "./core";

export type BreezeRecord = Record<string, unknown>;

export interface BreezePlugin {
  uuid: string;
  name: string;
  version: string;
  latestVersion?: string;
  hasUpdate?: boolean;
  description: string;
  creator: string;
  iconUrl: string;
  home: string;
  repo: string;
  updateUrl: string;
  installed: boolean;
  hasScript: boolean;
  raw: BreezeRecord;
}

export interface BreezeComic {
  id: string;
  title: string;
  subtitle: string;
  coverUrl: string;
  extern: BreezeRecord;
  metadata: BreezeMeta[];
  raw: BreezeRecord;
}

export interface BreezeMeta {
  name: string;
  type: string;
  values: string[];
}

export interface BreezePaging {
  page: number;
  pages: number;
  total: number;
  hasReachedMax: boolean;
}

export interface BreezeSearchResult {
  items: BreezeComic[];
  paging: BreezePaging;
}

export interface BreezeChapter {
  /** 传给 getReadSnapshot 的 requestId */
  id: string;
  name: string;
  order: number;
  extern: BreezeRecord;
  raw: BreezeRecord;
}

export interface BreezeDetail {
  id: string;
  title: string;
  description: string;
  coverUrl: string;
  creator: string;
  extern: BreezeRecord;
  metadata: BreezeMeta[];
  chapters: BreezeChapter[];
  raw: BreezeRecord;
}

export interface BreezePage {
  id: string;
  name: string;
  url: string;
  extern: BreezeRecord;
}

export interface BreezeReadResult {
  pages: BreezePage[];
  comicTitle: string;
  raw: BreezeRecord;
}

function asRecord(value: unknown): BreezeRecord {
  return value && typeof value === "object" && !Array.isArray(value) ? value as BreezeRecord : {};
}

function asArray(value: unknown): unknown[] {
  return Array.isArray(value) ? value : [];
}

function text(value: unknown): string {
  if (typeof value === "string") return value;
  if (typeof value === "number" || typeof value === "boolean") return String(value);
  return "";
}

function num(value: unknown): number | undefined {
  if (typeof value === "number" && Number.isFinite(value)) return value;
  if (typeof value === "string" && value.trim() && Number.isFinite(Number(value))) return Number(value);
  return undefined;
}

function externalUrl(value: unknown, baseUrl = ""): string {
  const s = text(value).trim();
  if (!s) return "";
  if (/^https?:\/\//i.test(s) || /^data:image\//i.test(s)) return s;
  if (s.startsWith("//")) {
    const scheme = /^http:\/\//i.test(baseUrl) ? "http:" : "https:";
    return `${scheme}${s}`;
  }
  if (baseUrl && /^https?:\/\//i.test(baseUrl)) {
    try {
      return new URL(s, baseUrl).toString();
    } catch {
      return "";
    }
  }
  return "";
}

function coverUrlOf(value: unknown, baseUrl = ""): string {
  if (typeof value === "string") return externalUrl(value, baseUrl);
  const cover = asRecord(value);
  return externalUrl(cover.url ?? cover.src ?? cover.href, baseUrl);
}

function metadataOf(value: unknown): BreezeMeta[] {
  return asArray(value).flatMap((entry) => {
    const group = asRecord(entry);
    const values = asArray(group.value).map((item) => {
      if (typeof item === "string") return item;
      const record = asRecord(item);
      return text(record.name ?? record.title ?? record.label ?? record.value);
    }).map((item) => item.trim()).filter(Boolean);
    const name = text(group.name ?? group.type).trim();
    if (!name || values.length === 0) return [];
    return [{ name, type: text(group.type), values }];
  });
}

function normalizePlugin(input: unknown, fallbackInstalled = false): BreezePlugin | null {
  const entry = asRecord(input);
  const manifest = entry.manifest ? asRecord(entry.manifest) : entry;
  const uuid = text(manifest.uuid ?? entry.uuid).trim();
  if (!uuid) return null;
  return {
    uuid,
    name: text(manifest.name ?? manifest.title).trim() || "未命名源",
    version: text(manifest.version).trim(),
    description: text(manifest.describe ?? manifest.description).trim(),
    creator: text(manifest.creator ?? manifest.author).trim(),
    iconUrl: externalUrl(manifest.iconUrl ?? manifest.icon),
    home: externalUrl(manifest.home),
    repo: text(entry.repo).trim(),
    updateUrl: text(manifest.updateUrl).trim(),
    installed: Boolean(entry.installed ?? fallbackInstalled),
    hasScript: Boolean(entry.hasScript ?? entry.has_script ?? fallbackInstalled),
    raw: manifest,
  };
}

/** 官方索引（{repo, manifest}）=> UI 使用的插件记录。 */
export function normalizeBreezeCatalog(raw: unknown): BreezePlugin[] {
  const items = Array.isArray(raw) ? raw : asArray(asRecord(raw).items ?? asRecord(raw).plugins);
  return items.map((item) => normalizePlugin(item)).filter((item): item is BreezePlugin => item !== null);
}

/** breeze_installed 返回的 manifest 列表 => UI 使用的插件记录。 */
export function normalizeBreezeInstalled(raw: unknown): BreezePlugin[] {
  const items = Array.isArray(raw) ? raw : asArray(asRecord(raw).items);
  return items.map((item) => normalizePlugin(item, true)).filter((item): item is BreezePlugin => item !== null);
}

/** 把已安装记录合并到目录上，保留目录里的仓库/图标等元数据。 */
export function mergeBreezePlugins(catalog: BreezePlugin[], installed: BreezePlugin[]): BreezePlugin[] {
  const installedByUuid = new Map(installed.map((item) => [item.uuid, item]));
  const merged = catalog.map((item) => {
    const local = installedByUuid.get(item.uuid);
    if (!local) return item;
    // 本地 manifest 只保存运行必需字段，索引里的仓库、主页、图标和简介不要被空字符串覆盖。
    const latestVersion = item.version || local.version;
    const hasUpdate = Boolean(item.version && local.version && item.version !== local.version);
    return {
      ...item,
      ...local,
      name: local.name || item.name,
      version: local.version || item.version,
      latestVersion,
      hasUpdate,
      description: local.description || item.description,
      creator: local.creator || item.creator,
      iconUrl: local.iconUrl || item.iconUrl,
      home: local.home || item.home,
      repo: local.repo || item.repo,
      updateUrl: local.updateUrl || item.updateUrl,
      raw: local.raw,
      installed: true,
      hasScript: local.hasScript,
    };
  });
  const catalogUuids = new Set(catalog.map((item) => item.uuid));
  for (const local of installed) {
    if (!catalogUuids.has(local.uuid)) merged.push(local);
  }
  return merged;
}

export function normalizeBreezeSearch(raw: unknown, _source = "", baseUrl = ""): BreezeSearchResult {
  const root = asRecord(raw);
  const dataValue = root.data;
  const data = asRecord(dataValue);
  const rawItems = Array.isArray(dataValue)
    ? dataValue
    : asArray(data.items ?? root.items ?? data.results);
  const items: BreezeComic[] = rawItems.flatMap((value) => {
    const item = asRecord(value);
    const id = text(item.id ?? item.comicId ?? item.uuid).trim();
    if (!id) return [];
    return [{
      id,
      title: text(item.title ?? item.name).trim() || "未命名漫画",
      subtitle: text(item.subtitle ?? item.author ?? item.description).trim(),
      coverUrl: coverUrlOf(item.cover ?? item.coverUrl ?? item.thumb, baseUrl),
      extern: asRecord(item.extern),
      metadata: metadataOf(item.metadata),
      raw: item,
    }];
  });
  const pagingRaw = asRecord(data.paging ?? root.paging ?? data.pageInfo);
  const page = Math.max(1, num(pagingRaw.page) ?? 1);
  const pages = Math.max(0, num(pagingRaw.pages) ?? 0);
  const total = Math.max(items.length, num(pagingRaw.total) ?? items.length);
  const hasReachedMax = pagingRaw.hasReachedMax === true
    || (pages > 0 && page >= pages)
    || (pagingRaw.hasReachedMax === false ? false : items.length === 0);
  return { items, paging: { page, pages, total, hasReachedMax } };
}

function normalizeChapter(value: unknown, index: number): BreezeChapter | null {
  const chapter = asRecord(value);
  const id = text(
    chapter.requestId ?? chapter.request_id ?? chapter.id ?? chapter.storageChapterId ?? chapter.logicalKey,
  ).trim();
  if (!id) return null;
  return {
    id,
    name: text(chapter.name ?? chapter.title).trim() || `第 ${index + 1} 话`,
    order: num(chapter.order) ?? index + 1,
    extern: asRecord(chapter.extern),
    raw: chapter,
  };
}

export function normalizeBreezeDetail(raw: unknown, _source = "", baseUrl = ""): BreezeDetail {
  const root = asRecord(raw);
  const data = asRecord(root.data);
  const normal = asRecord(data.normal ?? data);
  const info = asRecord(normal.comicInfo ?? normal.info ?? normal.comic ?? normal);
  const rawChapters = asArray(normal.eps ?? data.eps ?? normal.chapters ?? info.eps);
  const chapters = rawChapters
    .map((item, index) => normalizeChapter(item, index))
    .filter((item): item is BreezeChapter => item !== null);
  const creatorValue = info.creator ?? info.author;
  const creator = typeof creatorValue === "string"
    ? creatorValue
    : text(asRecord(creatorValue).name ?? asRecord(creatorValue).title);
  return {
    id: text(info.id ?? data.comicId ?? root.comicId).trim(),
    title: text(info.title ?? info.name).trim() || "未命名漫画",
    description: text(info.description ?? info.desc ?? info.intro).trim(),
    coverUrl: coverUrlOf(info.cover ?? info.coverUrl, baseUrl),
    creator: creator.trim(),
    extern: asRecord(info.extern ?? normal.extern ?? data.extern ?? root.extern),
    metadata: metadataOf(info.metadata),
    chapters,
    raw: normal,
  };
}

export function normalizeBreezeRead(raw: unknown, baseUrl = ""): BreezeReadResult {
  const root = asRecord(raw);
  const data = asRecord(root.data);
  const chapter = asRecord(data.chapter ?? root.chapter);
  const rawPages = asArray(chapter.pages ?? data.pages ?? root.pages);
  const pages: BreezePage[] = rawPages.flatMap((value, index) => {
    const page = asRecord(value);
    const url = externalUrl(page.url ?? page.src ?? page.imageUrl, baseUrl);
    if (!url) return [];
    return [{
      id: text(page.id).trim() || `page-${index + 1}`,
      name: text(page.name ?? page.title).trim(),
      url,
      extern: asRecord(page.extern),
    }];
  });
  const comic = asRecord(data.comic ?? root.comic);
  return {
    pages,
    comicTitle: text(comic.title ?? comic.name ?? chapter.comicTitle).trim(),
    raw: data,
  };
}

export function breezeImageMime(base64: string): string {
  const head = base64.slice(0, 20);
  if (head.startsWith("iVBORw0KGgo")) return "image/png";
  if (head.startsWith("/9j/")) return "image/jpeg";
  if (head.startsWith("R0lGOD")) return "image/gif";
  if (head.startsWith("UklGR")) return "image/webp";
  if (head.startsWith("Qk")) return "image/bmp";
  return "image/jpeg";
}

export async function breezeCatalog(refresh = false): Promise<BreezePlugin[]> {
  return normalizeBreezeCatalog(await invokeCmd<unknown>("breeze_catalog", { refresh }));
}

export async function breezeInstalled(): Promise<BreezePlugin[]> {
  return normalizeBreezeInstalled(await invokeCmd<unknown>("breeze_installed"));
}

export async function breezeInstall(uuid: string): Promise<BreezePlugin | null> {
  const result = await invokeCmd<unknown>("breeze_install", { uuid });
  return normalizePlugin(result, true);
}

export async function breezeImportLocal(script: string, filename?: string): Promise<BreezePlugin | null> {
  const result = await invokeCmd<unknown>("breeze_import_local", { script, filename: filename ?? null });
  return normalizePlugin(result, true);
}

export async function breezeUninstall(uuid: string): Promise<void> {
  await invokeCmd<void>("breeze_uninstall", { uuid });
}

export async function breezeSearch(
  uuid: string,
  keyword: string,
  page = 1,
  extern?: BreezeRecord,
  baseUrl = "",
): Promise<BreezeSearchResult> {
  const raw = await invokeCmd<unknown>("breeze_search", {
    uuid,
    keyword,
    page,
    externData: extern ?? {},
  });
  return normalizeBreezeSearch(raw, uuid, baseUrl);
}

export async function breezeDetail(
  uuid: string,
  comicId: string,
  extern?: BreezeRecord,
  baseUrl = "",
): Promise<BreezeDetail> {
  const raw = await invokeCmd<unknown>("breeze_detail", {
    uuid,
    comicId,
    externData: extern ?? {},
  });
  return normalizeBreezeDetail(raw, uuid, baseUrl);
}

export async function breezeRead(
  uuid: string,
  comicId: string,
  chapterId: string,
  extern?: BreezeRecord,
  baseUrl = "",
): Promise<BreezeReadResult> {
  const raw = await invokeCmd<unknown>("breeze_read", {
    uuid,
    comicId,
    chapterId,
    externData: extern ?? {},
  });
  return normalizeBreezeRead(raw, baseUrl);
}

const IMAGE_CACHE_LIMIT = 120;
const IMAGE_CONCURRENCY = 4;
const imageCache = new Map<string, string>();
const inflightImages = new Map<string, Promise<string>>();
let activeImageLoads = 0;
const imageQueue: Array<() => void> = [];

function cacheGet(key: string): string | undefined {
  const hit = imageCache.get(key);
  if (hit === undefined) return undefined;
  imageCache.delete(key);
  imageCache.set(key, hit);
  return hit;
}

function cacheSet(key: string, value: string): void {
  if (imageCache.has(key)) imageCache.delete(key);
  imageCache.set(key, value);
  while (imageCache.size > IMAGE_CACHE_LIMIT) {
    const oldest = imageCache.keys().next().value;
    if (oldest === undefined) break;
    imageCache.delete(oldest);
  }
}

function acquireImageSlot(): Promise<void> {
  if (activeImageLoads < IMAGE_CONCURRENCY) {
    activeImageLoads += 1;
    return Promise.resolve();
  }
  return new Promise((resolve) => {
    imageQueue.push(() => {
      activeImageLoads += 1;
      resolve();
    });
  });
}

function releaseImageSlot(): void {
  activeImageLoads = Math.max(0, activeImageLoads - 1);
  const next = imageQueue.shift();
  if (next) next();
}

/** 清理会话内 Breeze 图片 LRU 缓存。 */
export function clearBreezeImageCache(): void {
  imageCache.clear();
  inflightImages.clear();
}

export async function breezeImage(uuid: string, url: string, extern?: BreezeRecord): Promise<string> {
  if (url.startsWith("data:image/")) return url;
  const key = `${uuid}::${url}`;
  const cached = cacheGet(key);
  if (cached) return cached;
  const pending = inflightImages.get(key);
  if (pending) return pending;

  const task = (async () => {
    await acquireImageSlot();
    try {
      const result = await invokeCmd<string>("breeze_image", {
        uuid,
        url,
        externData: extern ?? {},
      });
      const dataUrl = result.startsWith("data:") ? result : `data:${breezeImageMime(result)};base64,${result}`;
      cacheSet(key, dataUrl);
      return dataUrl;
    } finally {
      inflightImages.delete(key);
      releaseImageSlot();
    }
  })();
  inflightImages.set(key, task);
  return task;
}

/** 后台静默预取后续页面，失败不影响阅读。 */
export function prefetchBreezeImage(uuid: string, url: string, extern?: BreezeRecord): void {
  if (!url || url.startsWith("data:image/")) return;
  const key = `${uuid}::${url}`;
  if (imageCache.has(key) || inflightImages.has(key)) return;
  void breezeImage(uuid, url, extern).catch(() => {});
}

/** 把 Tauri invoke 的字符串 / Error / 对象错误统一成一句可展示的文字。 */
export function breezeErrorMessage(error: unknown): string {
  if (typeof error === "string") return error.trim() || "未知错误";
  if (error instanceof Error) return error.message.trim() || "未知错误";
  if (error && typeof error === "object") {
    const record = error as Record<string, unknown>;
    const message = record.message ?? record.error ?? record.msg;
    if (typeof message === "string" && message.trim()) return message.trim();
    try {
      return JSON.stringify(error);
    } catch {
      return "未知错误";
    }
  }
  return "未知错误";
}
