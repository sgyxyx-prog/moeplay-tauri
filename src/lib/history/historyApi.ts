// 历史记录 API 封装层（FR-10 / spec §4 步骤 1）
//
// 统一封装 Tauri command 调用：
//   - `queryHistory`       → `history_list`（分页 + 类型筛选 + 关键词，`updated_at DESC`）
//   - `upsertHistory`      → `history_upsert`（按 `content_id + source_id` + LWW upsert）
//   - `deleteHistory`      → `history_delete`（单条墓碑软删除，按 id 逐条调用）
//   - `clearHistoryByType` → `history_clear_by_type`（按类型墓碑软删除）
//   - `batchImportHistory` → `history_batch_import`（事务化批量 LWW upsert）

import { writable, type Writable } from "svelte/store";
import { invokeCmd } from "../api/core";
import type { ContentType, HistoryItem, HistoryPage, HistoryQuery } from "./types";

/** 历史记录批量导入结果统计（与 Rust `HistoryImportReport` camelCase 对齐）。 */
export interface HistoryImportReport {
  imported: number;
  skipped: number;
  total: number;
}

/** 本地 IPC 下全量拉取的页大小上限（spec §4 步骤 4：1 万条级可接受）。 */
export const FULL_LIST_LIMIT = 100000;

/**
 * 为阅读器位置上报构造一条历史的 `id`。
 *
 * `history_upsert` 按 `content_id + source_id` 匹配记录，
 * `id` 仅作主键 uuid，前端每次生成新值即可；Rust 侧命中已有记录时保留原 id。
 * 测试/旧环境无 `crypto.randomUUID` 时退化为临时随机串（客户端本地 id）。
 */
export function buildHistoryId(
  contentId: string,
  sourceId: string,
  chapterId: string | null,
): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  return `manual-${Date.now()}-${Math.random().toString(16).slice(2)}-${contentId}-${sourceId}-${chapterId ?? ""}`;
}

/**
 * 内存缓存（Svelte store）：查询成功后写入；删除/清空后同步剔除缓存项，
 * 避免二次拉取。值为 null 表示尚未加载。
 */
export const historyCache: Writable<HistoryItem[] | null> = writable(null);

function describeError(error: unknown): string {
  if (error instanceof Error) return error.message;
  return String(error);
}

/** 读取历史列表（类型筛选 + `updated_at DESC`，默认过滤墓碑）。 */
export async function queryHistory(query: HistoryQuery = {}): Promise<HistoryPage> {
  try {
    const items = await invokeCmd<HistoryItem[]>("history_list", {
      contentType: query.contentType ?? null,
      keyword: query.keyword?.trim() || null,
      limit: query.limit ?? FULL_LIST_LIMIT,
      offset: query.offset ?? 0,
    });
    const page: HistoryPage = { items, total: items.length };
    historyCache.set(items);
    return page;
  } catch (error) {
    throw new Error(`历史记录读取失败：${describeError(error)}`);
  }
}

/** 保存/更新一条历史（按 `content_id + source_id` + LWW 语义 upsert，返回胜出记录）。 */
export async function upsertHistory(item: HistoryItem): Promise<HistoryItem> {
  try {
    return await invokeCmd<HistoryItem>("history_upsert", { item });
  } catch (error) {
    throw new Error(`历史记录保存失败：${describeError(error)}`);
  }
}

/** 软删除多条历史（墓碑：置 deleted=1 并刷新 updated_at）。 */
export async function deleteHistory(ids: string[]): Promise<void> {
  try {
    await Promise.all(ids.map((id) => invokeCmd<void>("history_delete", { id })));
    historyCache.update((items) => (items ? items.filter((item) => !ids.includes(item.id)) : items));
  } catch (error) {
    throw new Error(`删除历史记录失败：${describeError(error)}`);
  }
}

/** 按类型软删除（墓碑：置 deleted=1 并刷新 updated_at，返回受影响条数）。 */
export async function clearHistoryByType(contentType: ContentType): Promise<number> {
  try {
    const affected = await invokeCmd<number>("history_clear_by_type", { contentType });
    historyCache.update((items) =>
      items ? items.filter((item) => item.contentType !== contentType) : items,
    );
    return affected;
  } catch (error) {
    throw new Error(`清空历史记录失败：${describeError(error)}`);
  }
}

/** 事务化批量导入历史记录（按 `content_id + source_id` + LWW 语义合并）。 */
export async function batchImportHistory(items: HistoryItem[]): Promise<HistoryImportReport> {
  try {
    return await invokeCmd<HistoryImportReport>("history_batch_import", { items });
  } catch (error) {
    throw new Error(`批量导入历史记录失败：${describeError(error)}`);
  }
}
