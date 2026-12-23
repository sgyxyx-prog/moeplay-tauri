// 一次性只读导出旧版阅读历史（IndexedDB + localStorage）至 SQLite history v2。
//
// 严格遵循只读原则：绝不删除或修改 `moeplay-reading-history` IndexedDB 与
// `moeplay-novel-history-v1` / `picacg-history` localStorage；仅在成功导入后
// 写入幂等标记 `moeplay:history-v2-idb-drained`。

import {
  migrateLegacy,
  validPosition,
  type ReadingPosition,
} from "../features/reading-history/repository";
import { batchImportHistory, buildHistoryId, type HistoryImportReport } from "./historyApi";
import type { ContentType, HistoryItem } from "./types";

export const IDB_LEGACY_DRAIN_FLAG = "moeplay:history-v2-idb-drained";
export const LEGACY_READING_DB_NAME = "moeplay-reading-history";
const LEGACY_NOVEL_STORAGE_KEY = "moeplay-novel-history-v1";
const LEGACY_COMIC_STORAGE_KEY = "picacg-history";

function clamp01(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.min(1, Math.max(0, value));
}

function readCover(pos: ReadingPosition): string | null {
  const meta = pos.metadata;
  const book = meta?.book as Record<string, unknown> | undefined;
  if (typeof book?.coverUrl === "string" && book.coverUrl.trim()) return book.coverUrl;
  const legacy = meta?.legacy as Record<string, unknown> | undefined;
  if (typeof legacy?.cover === "string" && legacy.cover.trim()) return legacy.cover;
  if (typeof meta?.cover === "string" && meta.cover.trim()) return meta.cover;
  return null;
}

/** 将旧版 ReadingPosition 映射为 v2 HistoryItem（小说 scrollPct 维持 0~1）。 */
export function mapReadingPositionToHistoryItem(pos: ReadingPosition): HistoryItem {
  const contentType: ContentType = pos.kind === "comic" ? "manga" : "novel";
  const pageIndex = contentType === "manga" ? Math.max(0, Math.trunc(pos.pageIndex ?? 0)) : 0;
  const scrollPct = contentType === "novel" ? clamp01(pos.progress ?? 0) : 0;
  return {
    id: buildHistoryId(pos.contentId, pos.source, pos.chapterId),
    contentId: pos.contentId,
    contentType,
    title: pos.title,
    cover: readCover(pos),
    sourceId: pos.source,
    chapterId: pos.chapterId || null,
    chapterTitle: pos.chapterTitle || null,
    pageIndex,
    positionSec: 0,
    scrollPct,
    progress: contentType === "manga" ? pageIndex : scrollPct,
    updatedAt: Math.trunc(pos.updatedAt),
    deviceId: "",
    deleted: false,
  };
}

function safeGetFlag(): boolean {
  if (typeof localStorage === "undefined") return false;
  try {
    return localStorage.getItem(IDB_LEGACY_DRAIN_FLAG) === "1";
  } catch {
    return false;
  }
}

function safeSetFlag(): void {
  if (typeof localStorage === "undefined") return;
  try {
    localStorage.setItem(IDB_LEGACY_DRAIN_FLAG, "1");
  } catch {
    // 隐私模式/配额满时忽略写入失败，不影响主流程。
  }
}

function readLegacyLocalStoragePositions(): ReadingPosition[] {
  if (typeof localStorage === "undefined") return [];
  const readJson = (key: string): unknown => {
    try {
      const raw = localStorage.getItem(key);
      return raw ? JSON.parse(raw) : [];
    } catch {
      return [];
    }
  };
  return migrateLegacy(readJson(LEGACY_NOVEL_STORAGE_KEY), readJson(LEGACY_COMIC_STORAGE_KEY));
}

async function readLegacyIndexedDbPositions(): Promise<{ positions: ReadingPosition[]; failed: boolean }> {
  if (typeof indexedDB === "undefined") {
    return { positions: [], failed: false };
  }
  return new Promise((resolve) => {
    let abortedMissing = false;
    let req: IDBOpenDBRequest;
    try {
      req = indexedDB.open(LEGACY_READING_DB_NAME);
    } catch {
      resolve({ positions: [], failed: true });
      return;
    }

    req.onupgradeneeded = () => {
      // 数据库不存在时中止建库事务，确保只读探测不创建空库。
      abortedMissing = true;
      try {
        req.transaction?.abort();
      } catch {
        // ignore abort error
      }
    };

    req.onblocked = () => {
      resolve({ positions: [], failed: true });
    };

    req.onerror = () => {
      if (abortedMissing) {
        resolve({ positions: [], failed: false });
      } else {
        resolve({ positions: [], failed: true });
      }
    };

    req.onsuccess = () => {
      const db = req.result;
      const storeNames = ["chapters", "books"].filter((name) => db.objectStoreNames.contains(name));
      if (storeNames.length === 0) {
        db.close();
        resolve({ positions: [], failed: false });
        return;
      }

      try {
        const tx = db.transaction(storeNames, "readonly");
        const collected: ReadingPosition[] = [];
        let settled = false;
        const finish = (failed: boolean) => {
          if (settled) return;
          settled = true;
          try {
            db.close();
          } catch {
            // ignore close error
          }
          resolve({ positions: collected, failed });
        };

        tx.oncomplete = () => finish(false);
        tx.onerror = () => finish(true);
        tx.onabort = () => finish(true);

        for (const name of storeNames) {
          const getAllReq = tx.objectStore(name).getAll();
          getAllReq.onsuccess = () => {
            if (!Array.isArray(getAllReq.result)) return;
            for (const row of getAllReq.result) {
              if (validPosition(row)) collected.push(row);
            }
          };
        }
      } catch {
        db.close();
        resolve({ positions: [], failed: true });
      }
    };
  });
}

function dedupeByMergeKey(positions: ReadingPosition[]): ReadingPosition[] {
  const byKey = new Map<string, ReadingPosition>();
  for (const pos of positions) {
    if (!validPosition(pos)) continue;
    const key = `${pos.contentId}\0${pos.source}`;
    const existing = byKey.get(key);
    if (!existing || pos.updatedAt > existing.updatedAt) {
      byKey.set(key, pos);
    }
  }
  return [...byKey.values()];
}

/**
 * 幂等读取旧版 IndexedDB / localStorage 漫画与小说阅读历史并批量导入 SQLite。
 * - 若已写入完成标记则直接返回 `null`；
 * - 若无记录且读取未出错则写入标记并返回空报告；
 * - 若存在记录则仅在 `batchImportHistory` 成功后写入标记。
 */
export async function drainLegacyReadingHistory(): Promise<HistoryImportReport | null> {
  if (typeof localStorage === "undefined" && typeof indexedDB === "undefined") {
    return null;
  }
  if (safeGetFlag()) {
    return null;
  }

  const [{ positions: idbPositions, failed: idbFailed }, localPositions] = await Promise.all([
    readLegacyIndexedDbPositions(),
    Promise.resolve(readLegacyLocalStoragePositions()),
  ]);

  const deduped = dedupeByMergeKey([...idbPositions, ...localPositions]);
  if (deduped.length === 0) {
    if (!idbFailed) {
      safeSetFlag();
    }
    return { imported: 0, skipped: 0, total: 0 };
  }

  const items = deduped.map(mapReadingPositionToHistoryItem);
  const report = await batchImportHistory(items);
  if (!idbFailed) {
    safeSetFlag();
  }
  return report;
}
