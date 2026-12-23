// 萌游 MoeGame · Bangumi 游戏 / VNDB 账号状态与评分同步 API

import { invokeCmd } from "./core";

export type AccountSyncProvider = "bangumi" | "vndb";

export interface AccountProfileDto {
  provider: AccountSyncProvider;
  username: string;
  display_name: string | null;
  pending_count: number;
  auth_invalid: boolean;
}

export interface ProviderQueueStatus {
  provider: AccountSyncProvider;
  pending_count: number;
  auth_invalid: boolean;
  last_error: string | null;
  last_verified_at: number | null;
  username: string | null;
}

export interface ProviderPullSummary {
  provider: AccountSyncProvider;
  fetched: number;
  matched: number;
  updated: number;
  skipped_no_token: boolean;
  auth_invalid: boolean;
  error: string | null;
}

export interface AccountPullReport {
  total_updated: number;
  providers: ProviderPullSummary[];
}

export interface QueueFlushReport {
  attempted: number;
  succeeded: number;
  retried: number;
  skipped_auth_invalid: number;
  skipped_no_token: number;
  failed: number;
  errors: string[];
  provider_statuses: ProviderQueueStatus[];
}

export function verifyAccountSyncCredentials(
  provider: AccountSyncProvider,
): Promise<AccountProfileDto> {
  return invokeCmd<AccountProfileDto>("account_sync_verify_credentials", { provider });
}

export function pullAccountSyncStatuses(): Promise<AccountPullReport> {
  return invokeCmd<AccountPullReport>("account_sync_pull_statuses");
}

export function pushGameAccountSync(gameId: string): Promise<QueueFlushReport> {
  return invokeCmd<QueueFlushReport>("account_sync_push_game", { gameId });
}

export function flushAccountSyncQueue(): Promise<QueueFlushReport> {
  return invokeCmd<QueueFlushReport>("account_sync_flush_queue");
}
