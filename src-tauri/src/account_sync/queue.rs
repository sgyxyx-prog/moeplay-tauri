//! Transactional SQLite retry queue stored in `<app_data_dir>/account_sync.db`.

use crate::account_sync::{
    game_external_ids, AccountProvider, ProviderQueueStatus, SyncPlayStatus,
};
use crate::models::Game;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const QUEUE_FILE_NAME: &str = "account_sync.db";
const BASE_BACKOFF_SECS: i64 = 30;
const MAX_BACKOFF_SECS: i64 = 3600;
const FATAL_SENTINEL_NEXT_RETRY: i64 = i64::MAX / 2;

const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS sync_queue (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    game_id TEXT NOT NULL,
    provider TEXT NOT NULL,
    external_id TEXT NOT NULL,
    status TEXT NOT NULL,
    rating REAL,
    attempts INTEGER NOT NULL DEFAULT 0,
    next_retry_at INTEGER NOT NULL DEFAULT 0,
    last_error TEXT,
    auth_invalid INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE(game_id, provider)
);

CREATE TABLE IF NOT EXISTS provider_state (
    provider TEXT PRIMARY KEY,
    auth_invalid INTEGER NOT NULL DEFAULT 0,
    last_error TEXT,
    last_verified_at INTEGER,
    username TEXT,
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_sync_queue_due
    ON sync_queue(provider, auth_invalid, next_retry_at);
"#;

/// Canonical DB path inside the application's data directory.
pub fn queue_db_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(QUEUE_FILE_NAME)
}

/// Exponential retry backoff in seconds (`30, 60, 120, ..., 3600`).
pub fn compute_backoff_secs(attempts: u32) -> i64 {
    let shift = attempts.saturating_sub(1).min(8);
    let secs = BASE_BACKOFF_SECS.saturating_mul(1_i64 << shift);
    secs.min(MAX_BACKOFF_SECS)
}

#[derive(Debug, Clone, PartialEq)]
pub struct SyncQueueItem {
    pub id: i64,
    pub game_id: String,
    pub provider: AccountProvider,
    pub external_id: String,
    pub status: SyncPlayStatus,
    pub rating: Option<f64>,
    pub attempts: u32,
    pub next_retry_at: i64,
    pub last_error: Option<String>,
    pub auth_invalid: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone)]
pub struct SyncQueue {
    conn: Arc<Mutex<Connection>>,
}

impl SyncQueue {
    /// Open or create the persistent queue database at `path`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, String> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建同步队列目录失败: {e}"))?;
        }
        let conn = Connection::open(path).map_err(|e| format!("打开同步队列数据库失败: {e}"))?;
        conn.busy_timeout(std::time::Duration::from_secs(5))
            .map_err(|e| format!("配置同步队列 busy_timeout 失败: {e}"))?;
        let _ = conn.pragma_update(None, "journal_mode", "WAL");
        conn.execute_batch(SCHEMA_SQL)
            .map_err(|e| format!("初始化同步队列 schema 失败: {e}"))?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Create an isolated in-memory queue database for unit tests.
    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self, String> {
        let conn =
            Connection::open_in_memory().map_err(|e| format!("创建内存同步队列失败: {e}"))?;
        conn.execute_batch(SCHEMA_SQL)
            .map_err(|e| format!("初始化内存同步队列 schema 失败: {e}"))?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    fn lock_conn(&self) -> Result<std::sync::MutexGuard<'_, Connection>, String> {
        self.conn
            .lock()
            .map_err(|_| "同步队列数据库连接锁已损坏".to_string())
    }

    /// Coalescing upsert keyed by `(game_id, provider)`.
    pub fn enqueue(
        &self,
        game_id: &str,
        provider: AccountProvider,
        external_id: &str,
        status: SyncPlayStatus,
        rating: Option<f64>,
        now_ts: i64,
    ) -> Result<(), String> {
        let conn = self.lock_conn()?;
        conn.execute(
            r#"
            INSERT INTO sync_queue (
                game_id, provider, external_id, status, rating,
                attempts, next_retry_at, last_error, auth_invalid, created_at, updated_at
            )
            VALUES (
                ?1, ?2, ?3, ?4, ?5,
                0, ?6, NULL,
                COALESCE((SELECT auth_invalid FROM provider_state WHERE provider = ?2), 0),
                ?6, ?6
            )
            ON CONFLICT(game_id, provider) DO UPDATE SET
                external_id = excluded.external_id,
                status = excluded.status,
                rating = excluded.rating,
                attempts = 0,
                next_retry_at = excluded.next_retry_at,
                last_error = NULL,
                auth_invalid = COALESCE((SELECT auth_invalid FROM provider_state WHERE provider = excluded.provider), 0),
                updated_at = excluded.updated_at
            "#,
            params![
                game_id,
                provider.as_str(),
                external_id,
                status.as_str(),
                rating,
                now_ts
            ],
        )
        .map_err(|e| format!("写入同步队列失败: {e}"))?;
        Ok(())
    }

    /// Enqueue updates for every valid external ID present on `game`.
    pub fn enqueue_game(&self, game: &Game, now_ts: i64) -> Result<usize, String> {
        let ids = game_external_ids(game);
        let status = SyncPlayStatus::from_completion_status(&game.play_tracker.completion_status);
        let rating = game.play_tracker.user_rating.or(game.rating);
        for (provider, external_id) in &ids {
            self.enqueue(&game.id, *provider, external_id, status, rating, now_ts)?;
        }
        Ok(ids.len())
    }

    /// Return all queued items ordered by `updated_at ASC`.
    pub fn list_all(&self) -> Result<Vec<SyncQueueItem>, String> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                r#"
                SELECT id, game_id, provider, external_id, status, rating,
                       attempts, next_retry_at, last_error, auth_invalid,
                       created_at, updated_at
                FROM sync_queue
                ORDER BY updated_at ASC, id ASC
                "#,
            )
            .map_err(|e| format!("查询同步队列失败: {e}"))?;
        let rows = stmt
            .query_map([], map_queue_row)
            .map_err(|e| format!("读取同步队列失败: {e}"))?;
        let mut items = Vec::new();
        for row in rows {
            if let Some(item) = row.map_err(|e| format!("解析同步队列行失败: {e}"))? {
                items.push(item);
            }
        }
        Ok(items)
    }

    /// List queue items eligible to push right now.
    /// Items belonging to providers with `auth_invalid = 1` are always skipped.
    pub fn list_due(
        &self,
        now_ts: i64,
        game_id_filter: Option<&str>,
    ) -> Result<Vec<SyncQueueItem>, String> {
        let conn = self.lock_conn()?;
        let mut items = Vec::new();
        if let Some(game_id) = game_id_filter {
            let mut stmt = conn
                .prepare(
                    r#"
                    SELECT q.id, q.game_id, q.provider, q.external_id, q.status, q.rating,
                           q.attempts, q.next_retry_at, q.last_error, q.auth_invalid,
                           q.created_at, q.updated_at
                    FROM sync_queue q
                    LEFT JOIN provider_state p ON p.provider = q.provider
                    WHERE q.game_id = ?1
                      AND q.auth_invalid = 0
                      AND COALESCE(p.auth_invalid, 0) = 0
                    ORDER BY q.updated_at ASC, q.id ASC
                    "#,
                )
                .map_err(|e| format!("查询待推送队列失败: {e}"))?;
            let rows = stmt
                .query_map(params![game_id], map_queue_row)
                .map_err(|e| format!("读取待推送队列失败: {e}"))?;
            for row in rows {
                if let Some(item) = row.map_err(|e| format!("解析同步队列行失败: {e}"))? {
                    items.push(item);
                }
            }
        } else {
            let mut stmt = conn
                .prepare(
                    r#"
                    SELECT q.id, q.game_id, q.provider, q.external_id, q.status, q.rating,
                           q.attempts, q.next_retry_at, q.last_error, q.auth_invalid,
                           q.created_at, q.updated_at
                    FROM sync_queue q
                    LEFT JOIN provider_state p ON p.provider = q.provider
                    WHERE q.auth_invalid = 0
                      AND COALESCE(p.auth_invalid, 0) = 0
                      AND q.next_retry_at <= ?1
                    ORDER BY q.updated_at ASC, q.id ASC
                    "#,
                )
                .map_err(|e| format!("查询到期同步队列失败: {e}"))?;
            let rows = stmt
                .query_map(params![now_ts], map_queue_row)
                .map_err(|e| format!("读取到期同步队列失败: {e}"))?;
            for row in rows {
                if let Some(item) = row.map_err(|e| format!("解析同步队列行失败: {e}"))? {
                    items.push(item);
                }
            }
        }
        Ok(items)
    }

    /// Delete a successfully synced queue item.
    pub fn mark_done(&self, id: i64) -> Result<(), String> {
        let conn = self.lock_conn()?;
        conn.execute("DELETE FROM sync_queue WHERE id = ?1", params![id])
            .map_err(|e| format!("移除已完成同步任务失败: {e}"))?;
        Ok(())
    }

    /// Record a retryable error, increment `attempts`, and schedule exponential backoff.
    pub fn record_retry(&self, id: i64, error: &str, now_ts: i64) -> Result<i64, String> {
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction()
            .map_err(|e| format!("开启同步队列事务失败: {e}"))?;
        let current_attempts: u32 = tx
            .query_row(
                "SELECT attempts FROM sync_queue WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("读取任务重试次数失败: {e}"))?
            .unwrap_or(0);
        let next_attempts = current_attempts.saturating_add(1);
        let next_retry_at = now_ts.saturating_add(compute_backoff_secs(next_attempts));
        tx.execute(
            r#"
            UPDATE sync_queue
            SET attempts = ?2, next_retry_at = ?3, last_error = ?4, updated_at = ?5
            WHERE id = ?1
            "#,
            params![id, next_attempts, next_retry_at, error, now_ts],
        )
        .map_err(|e| format!("更新同步重试状态失败: {e}"))?;
        tx.commit()
            .map_err(|e| format!("提交同步重试事务失败: {e}"))?;
        Ok(next_retry_at)
    }

    /// Record a non-retryable 4xx failure without deleting diagnostic error context.
    pub fn record_fatal(&self, id: i64, error: &str, now_ts: i64) -> Result<(), String> {
        let conn = self.lock_conn()?;
        conn.execute(
            r#"
            UPDATE sync_queue
            SET attempts = attempts + 1, next_retry_at = ?2, last_error = ?3, updated_at = ?4
            WHERE id = ?1
            "#,
            params![id, FATAL_SENTINEL_NEXT_RETRY, error, now_ts],
        )
        .map_err(|e| format!("记录同步致命错误失败: {e}"))?;
        Ok(())
    }

    /// Trip the HTTP 401 circuit breaker for `provider` across queue items and provider state.
    pub fn mark_auth_invalid(
        &self,
        provider: AccountProvider,
        error: &str,
        now_ts: i64,
    ) -> Result<(), String> {
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction()
            .map_err(|e| format!("开启认证失效事务失败: {e}"))?;
        tx.execute(
            r#"
            INSERT INTO provider_state (provider, auth_invalid, last_error, updated_at)
            VALUES (?1, 1, ?2, ?3)
            ON CONFLICT(provider) DO UPDATE SET
                auth_invalid = 1,
                last_error = excluded.last_error,
                updated_at = excluded.updated_at
            "#,
            params![provider.as_str(), error, now_ts],
        )
        .map_err(|e| format!("更新服务商认证失效状态失败: {e}"))?;
        tx.execute(
            r#"
            UPDATE sync_queue
            SET auth_invalid = 1, last_error = ?2, updated_at = ?3
            WHERE provider = ?1
            "#,
            params![provider.as_str(), error, now_ts],
        )
        .map_err(|e| format!("标记同步队列认证失效失败: {e}"))?;
        tx.commit()
            .map_err(|e| format!("提交认证失效事务失败: {e}"))?;
        Ok(())
    }

    /// Clear the circuit breaker after successful credential verification and unlock queued rows.
    pub fn clear_auth_invalid(
        &self,
        provider: AccountProvider,
        username: &str,
        now_ts: i64,
    ) -> Result<(), String> {
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction()
            .map_err(|e| format!("开启认证恢复事务失败: {e}"))?;
        tx.execute(
            r#"
            INSERT INTO provider_state (provider, auth_invalid, last_error, last_verified_at, username, updated_at)
            VALUES (?1, 0, NULL, ?2, ?3, ?2)
            ON CONFLICT(provider) DO UPDATE SET
                auth_invalid = 0,
                last_error = NULL,
                last_verified_at = excluded.last_verified_at,
                username = excluded.username,
                updated_at = excluded.updated_at
            "#,
            params![provider.as_str(), now_ts, username],
        )
        .map_err(|e| format!("更新服务商已验证状态失败: {e}"))?;
        tx.execute(
            r#"
            UPDATE sync_queue
            SET auth_invalid = 0, next_retry_at = ?2, last_error = NULL, updated_at = ?2
            WHERE provider = ?1 AND auth_invalid = 1
            "#,
            params![provider.as_str(), now_ts],
        )
        .map_err(|e| format!("恢复同步队列状态失败: {e}"))?;
        tx.commit()
            .map_err(|e| format!("提交认证恢复事务失败: {e}"))?;
        Ok(())
    }

    pub fn is_auth_invalid(&self, provider: AccountProvider) -> Result<bool, String> {
        let conn = self.lock_conn()?;
        let flag: Option<i64> = conn
            .query_row(
                "SELECT auth_invalid FROM provider_state WHERE provider = ?1",
                params![provider.as_str()],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("读取服务商认证状态失败: {e}"))?;
        Ok(flag.unwrap_or(0) != 0)
    }

    pub fn provider_statuses(&self) -> Result<Vec<ProviderQueueStatus>, String> {
        let conn = self.lock_conn()?;
        let mut statuses = Vec::with_capacity(AccountProvider::ALL.len());
        for provider in AccountProvider::ALL {
            let pending_count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sync_queue WHERE provider = ?1",
                    params![provider.as_str()],
                    |row| row.get(0),
                )
                .map_err(|e| format!("统计待同步数量失败: {e}"))?;
            type ProviderStateRow = (i64, Option<String>, Option<i64>, Option<String>);
            let state: Option<ProviderStateRow> = conn
                .query_row(
                    r#"
                    SELECT auth_invalid, last_error, last_verified_at, username
                    FROM provider_state
                    WHERE provider = ?1
                    "#,
                    params![provider.as_str()],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .optional()
                .map_err(|e| format!("读取服务商状态失败: {e}"))?;
            let (auth_invalid, last_error, last_verified_at, username) =
                state.unwrap_or((0, None, None, None));
            statuses.push(ProviderQueueStatus {
                provider: provider.as_str().to_string(),
                pending_count: pending_count.max(0) as usize,
                auth_invalid: auth_invalid != 0,
                last_error,
                last_verified_at,
                username,
            });
        }
        Ok(statuses)
    }
}

fn map_queue_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Option<SyncQueueItem>> {
    let provider_raw: String = row.get(2)?;
    let status_raw: String = row.get(4)?;
    let Ok(provider) = AccountProvider::parse(&provider_raw) else {
        return Ok(None);
    };
    let Some(status) = SyncPlayStatus::parse(&status_raw) else {
        return Ok(None);
    };
    let auth_invalid_int: i64 = row.get(9)?;
    Ok(Some(SyncQueueItem {
        id: row.get(0)?,
        game_id: row.get(1)?,
        provider,
        external_id: row.get(3)?,
        status,
        rating: row.get(5)?,
        attempts: row.get::<_, i64>(6)?.max(0) as u32,
        next_retry_at: row.get(7)?,
        last_error: row.get(8)?,
        auth_invalid: auth_invalid_int != 0,
        created_at: row.get(10)?,
        updated_at: row.get(11)?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesces_edits_and_persists_across_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = queue_db_path(dir.path());

        let q1 = SyncQueue::open(&path).unwrap();
        q1.enqueue(
            "game-1",
            AccountProvider::Bangumi,
            "100",
            SyncPlayStatus::Playing,
            Some(7.0),
            10,
        )
        .unwrap();
        q1.enqueue(
            "game-1",
            AccountProvider::Bangumi,
            "100",
            SyncPlayStatus::Completed,
            Some(9.5),
            20,
        )
        .unwrap();
        drop(q1);

        let q2 = SyncQueue::open(&path).unwrap();
        let items = q2.list_all().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].status, SyncPlayStatus::Completed);
        assert_eq!(items[0].rating, Some(9.5));
        assert_eq!(items[0].updated_at, 20);
    }

    #[test]
    fn retry_backoff_and_auth_circuit_breaker() {
        let queue = SyncQueue::open_in_memory().unwrap();
        queue
            .enqueue(
                "g1",
                AccountProvider::Vndb,
                "v17",
                SyncPlayStatus::Playing,
                Some(8.0),
                100,
            )
            .unwrap();
        let id = queue.list_all().unwrap()[0].id;

        let next1 = queue.record_retry(id, "HTTP 503", 100).unwrap();
        assert_eq!(next1, 130);
        let next2 = queue.record_retry(id, "HTTP 429", 130).unwrap();
        assert_eq!(next2, 190);
        assert!(queue.list_due(150, None).unwrap().is_empty());
        assert_eq!(queue.list_due(190, None).unwrap().len(), 1);

        queue
            .mark_auth_invalid(AccountProvider::Vndb, "HTTP 401", 200)
            .unwrap();
        assert!(queue.is_auth_invalid(AccountProvider::Vndb).unwrap());
        assert!(queue.list_due(9999, None).unwrap().is_empty());
        assert!(queue.list_due(9999, Some("g1")).unwrap().is_empty());

        // New enqueue while provider auth_invalid is set stays blocked.
        queue
            .enqueue(
                "g2",
                AccountProvider::Vndb,
                "v20",
                SyncPlayStatus::Dropped,
                None,
                210,
            )
            .unwrap();
        assert!(queue.list_due(9999, None).unwrap().is_empty());

        // Re-verification unlocks both rows immediately.
        queue
            .clear_auth_invalid(AccountProvider::Vndb, "reader", 300)
            .unwrap();
        assert!(!queue.is_auth_invalid(AccountProvider::Vndb).unwrap());
        let due = queue.list_due(300, None).unwrap();
        assert_eq!(due.len(), 2);
        let statuses = queue.provider_statuses().unwrap();
        let vndb_status = statuses.iter().find(|s| s.provider == "vndb").unwrap();
        assert_eq!(vndb_status.username.as_deref(), Some("reader"));
        assert_eq!(vndb_status.last_verified_at, Some(300));
        assert!(!vndb_status.auth_invalid);
    }
}
