// historyApi.ts 单测（spec §6.1 U14~U15，mock Tauri invoke）
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { IDBFactory } from "fake-indexeddb";
import { get } from "svelte/store";
import { clearMockInvokeHandler, setMockInvokeHandler } from "../api/core";
import {
  batchImportHistory,
  clearHistoryByType,
  deleteHistory,
  historyCache,
  queryHistory,
  upsertHistory,
} from "./historyApi";
import {
  IDB_LEGACY_DRAIN_FLAG,
  LEGACY_READING_DB_NAME,
  drainLegacyReadingHistory,
} from "./idbLegacyDrain";
import type { HistoryItem } from "./types";

function makeItem(id: string, overrides: Partial<HistoryItem> = {}): HistoryItem {
  return {
    id,
    contentId: `content-${id}`,
    contentType: "manga",
    title: `标题 ${id}`,
    cover: null,
    sourceId: "src-a",
    chapterId: null,
    chapterTitle: null,
    pageIndex: 0,
    positionSec: 0,
    scrollPct: 0,
    progress: 0,
    updatedAt: Date.now(),
    deviceId: "dev",
    deleted: false,
    ...overrides,
  };
}

beforeEach(() => {
  setMockInvokeHandler(() => {
    throw new Error("unexpected invoke in this test");
  });
});

afterEach(() => {
  clearMockInvokeHandler();
  historyCache.set(null);
  vi.restoreAllMocks();
});

describe("queryHistory", () => {
  it("U14：透传筛选参数并返回分页结构，同时写入缓存", async () => {
    const item = makeItem("1", { contentType: "novel" });
    const listHandler = vi.fn(() => [item]);
    setMockInvokeHandler(listHandler);

    const page = await queryHistory({ contentType: "novel", keyword: "标题" });

    expect(listHandler).toHaveBeenCalledWith("history_list", {
      contentType: "novel",
      keyword: "标题",
      limit: 100000,
      offset: 0,
    });
    expect(page.items).toEqual([item]);
    expect(page.total).toBe(1);
    expect(get(historyCache)).toEqual([item]);
  });

  it("U14：keyword 为空 / contentType 缺省时传 null（适配子任务 4 签名）", async () => {
    const listHandler = vi.fn(() => []);
    setMockInvokeHandler(listHandler);
    await queryHistory({});
    expect(listHandler).toHaveBeenCalledWith("history_list", {
      contentType: null,
      keyword: null,
      limit: 100000,
      offset: 0,
    });
  });

  it("U14：invoke 抛错时转为中文语境 Error", async () => {
    setMockInvokeHandler(() => {
      throw new Error("backend boom");
    });
    await expect(queryHistory()).rejects.toThrow("历史记录读取失败");
  });
});

describe("deleteHistory", () => {
  it("U15：删除后缓存中对应条目被剔除", async () => {
    const item1 = makeItem("1");
    const item2 = makeItem("2");
    setMockInvokeHandler((command, args) => {
      if (command === "history_list") return [item1, item2];
      if (command === "history_delete") {
        expect(args).toHaveProperty("id");
        return undefined;
      }
      throw new Error(`unexpected command ${command}`);
    });

    await queryHistory({});
    expect(get(historyCache)).toHaveLength(2);

    await deleteHistory([item1.id]);
    expect(get(historyCache)).toEqual([item2]);

    await deleteHistory(["missing-id"]);
    expect(get(historyCache)).toEqual([item2]);
  });

  it("U15：invoke 抛错时转为中文语境 Error 且不修改缓存", async () => {
    const item = makeItem("1");
    setMockInvokeHandler((command) => {
      if (command === "history_list") return [item];
      throw new Error("db locked");
    });
    await queryHistory({});
    await expect(deleteHistory([item.id])).rejects.toThrow("删除历史记录失败");
    expect(get(historyCache)).toHaveLength(1);
  });
});

describe("upsertHistory / clearHistoryByType / batchImportHistory", () => {
  it("upsertHistory 通过 invokeCmd 调用 history_upsert 并返回落库记录", async () => {
    const incoming = makeItem("new-id", { contentId: "c1", pageIndex: 8 });
    const persisted = { ...incoming, id: "existing-id" };
    const handler = vi.fn(() => persisted);
    setMockInvokeHandler(handler);

    const result = await upsertHistory(incoming);

    expect(handler).toHaveBeenCalledWith("history_upsert", { item: incoming });
    expect(result).toEqual(persisted);
  });

  it("upsertHistory 异常包装为中文 Error", async () => {
    setMockInvokeHandler(() => {
      throw new Error("write fail");
    });
    await expect(upsertHistory(makeItem("1"))).rejects.toThrow("历史记录保存失败");
  });

  it("clearHistoryByType 通过 invokeCmd 调用 history_clear_by_type 并剔除对应缓存", async () => {
    const manga = makeItem("m1", { contentType: "manga" });
    const novel = makeItem("n1", { contentType: "novel" });
    const handler = vi.fn((command: string) => {
      if (command === "history_list") return [manga, novel];
      if (command === "history_clear_by_type") return 1;
      throw new Error(`unexpected command ${command}`);
    });
    setMockInvokeHandler(handler);

    await queryHistory({});
    const affected = await clearHistoryByType("manga");

    expect(affected).toBe(1);
    expect(handler).toHaveBeenCalledWith("history_clear_by_type", { contentType: "manga" });
    expect(get(historyCache)).toEqual([novel]);
  });

  it("clearHistoryByType 异常不修改缓存", async () => {
    const manga = makeItem("m1", { contentType: "manga" });
    setMockInvokeHandler((command) => {
      if (command === "history_list") return [manga];
      throw new Error("busy");
    });
    await queryHistory({});
    await expect(clearHistoryByType("manga")).rejects.toThrow("清空历史记录失败");
    expect(get(historyCache)).toEqual([manga]);
  });

  it("batchImportHistory 通过 invokeCmd 调用 history_batch_import 并返回报告", async () => {
    const items = [makeItem("1"), makeItem("2")];
    const report = { imported: 2, skipped: 0, total: 2 };
    const handler = vi.fn(() => report);
    setMockInvokeHandler(handler);

    const result = await batchImportHistory(items);

    expect(handler).toHaveBeenCalledWith("history_batch_import", { items });
    expect(result).toEqual(report);
  });

  it("batchImportHistory 异常包装为中文 Error", async () => {
    setMockInvokeHandler(() => {
      throw new Error("tx fail");
    });
    await expect(batchImportHistory([makeItem("1")])).rejects.toThrow("批量导入历史记录失败");
  });
});

describe("drainLegacyReadingHistory", () => {
  afterEach(() => {
    localStorage.clear();
    vi.unstubAllGlobals();
  });

  async function seedLegacyIdb(positions: Record<string, unknown>[]) {
    const factory = new IDBFactory();
    vi.stubGlobal("indexedDB", factory);
    await new Promise<void>((resolve, reject) => {
      const req = factory.open(LEGACY_READING_DB_NAME, 2);
      req.onupgradeneeded = () => {
        for (const store of ["books", "chapters", "meta"]) {
          if (!req.result.objectStoreNames.contains(store)) {
            req.result.createObjectStore(store);
          }
        }
      };
      req.onerror = () => reject(req.error);
      req.onsuccess = () => {
        const db = req.result;
        const tx = db.transaction(["chapters", "books"], "readwrite");
        for (const pos of positions) {
          tx.objectStore("chapters").put(pos, `${pos.contentId}-${pos.chapterId}`);
        }
        tx.oncomplete = () => {
          db.close();
          resolve();
        };
        tx.onerror = () => reject(tx.error);
      };
    });
    return factory;
  }

  it("只读导入 IndexedDB 与 localStorage 并去重，完成后幂等跳过", async () => {
    const comicOlder = {
      kind: "comic",
      source: "mangadex",
      contentId: "m-1",
      chapterId: "ch-1",
      chapterTitle: "第 1 话",
      title: "漫画甲",
      updatedAt: 1_000,
      pageIndex: 2,
      metadata: { legacy: { cover: "https://example.com/c.jpg" } },
    };
    const comicNewer = {
      ...comicOlder,
      chapterId: "ch-2",
      chapterTitle: "第 2 话",
      updatedAt: 2_000,
      pageIndex: 9,
    };
    await seedLegacyIdb([comicOlder, comicNewer]);
    const rawNovel = JSON.stringify([
      {
        book: { id: "n-1", source: "biquge", title: "小说乙", coverUrl: "https://example.com/n.jpg" },
        chapterId: "c-5",
        chapterTitle: "第五章",
        progress: 0.42,
        updatedAt: 3_000,
      },
    ]);
    localStorage.setItem("moeplay-novel-history-v1", rawNovel);

    const importedBatches: HistoryItem[][] = [];
    setMockInvokeHandler((command, args) => {
      expect(command).toBe("history_batch_import");
      const batch = (args?.items ?? []) as HistoryItem[];
      importedBatches.push(batch);
      return { imported: batch.length, skipped: 0, total: batch.length };
    });

    const first = await drainLegacyReadingHistory();
    expect(first).toEqual({ imported: 2, skipped: 0, total: 2 });
    expect(importedBatches).toHaveLength(1);
    const manga = importedBatches[0].find((item) => item.contentType === "manga");
    const novel = importedBatches[0].find((item) => item.contentType === "novel");
    expect(manga?.pageIndex).toBe(9);
    expect(manga?.chapterId).toBe("ch-2");
    expect(manga?.cover).toBe("https://example.com/c.jpg");
    expect(novel?.scrollPct).toBeCloseTo(0.42);
    expect(novel?.sourceId).toBe("biquge");
    expect(localStorage.getItem(IDB_LEGACY_DRAIN_FLAG)).toBe("1");
    // 旧存储必须保持原样（只读）。
    expect(localStorage.getItem("moeplay-novel-history-v1")).toBe(rawNovel);

    // 再次调用直接跳过。
    const second = await drainLegacyReadingHistory();
    expect(second).toBeNull();
    expect(importedBatches).toHaveLength(1);
  });

  it("导入失败时不写入幂等标记，允许下次重试", async () => {
    localStorage.setItem(
      "picacg-history",
      JSON.stringify([
        {
          id: "baozi:abc",
          title: "漫画丙",
          last_order: 3,
          last_title: "第 3 话",
          ts: 4_000,
        },
      ]),
    );
    vi.stubGlobal("indexedDB", undefined);
    setMockInvokeHandler(() => {
      throw new Error("MIGRATION_PENDING");
    });

    await expect(drainLegacyReadingHistory()).rejects.toThrow("批量导入历史记录失败");
    expect(localStorage.getItem(IDB_LEGACY_DRAIN_FLAG)).toBeNull();
  });

  it("空存储且无 indexedDB 时安全返回且不调用 batchImport", async () => {
    vi.stubGlobal("indexedDB", undefined);
    const handler = vi.fn();
    setMockInvokeHandler(handler);

    const report = await drainLegacyReadingHistory();
    expect(report).toEqual({ imported: 0, skipped: 0, total: 0 });
    expect(handler).not.toHaveBeenCalled();
    expect(localStorage.getItem(IDB_LEGACY_DRAIN_FLAG)).toBe("1");
  });
});
