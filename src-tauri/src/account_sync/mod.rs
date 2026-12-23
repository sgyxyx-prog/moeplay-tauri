//! Bidirectional account status & rating sync for Bangumi (games, subject_type=4)
//! and VNDB (Kana ulist API v2).
//!
//! Credentials are never persisted in `account_sync.db` or logged. Bangumi reads
//! `SecretKind::BangumiToken` from [`crate::secret_store::SecretStore`], and VNDB
//! reads its scoped OS keyring entry without modifying `secret_store.rs`.

pub mod bangumi_game;
pub mod queue;
pub mod vndb_ulist;

use crate::models::Game;
pub use moeplay_core::account_sync_map::{
    bangumi_rate_to_local, local_rating_to_bangumi, local_rating_to_vndb, normalize_bangumi_id,
    normalize_vndb_id, redact_secret, vndb_vote_to_local, AccountProvider, RemoteCollectionItem,
    SyncPlayStatus, BANGUMI_GAME_SUBJECT_TYPE,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::future::Future;
use thiserror::Error;

pub const DEFAULT_BANGUMI_BASE_URL: &str = "https://api.bgm.tv";
pub const DEFAULT_VNDB_BASE_URL: &str = "https://api.vndb.org";

/// Scoped OS keyring location for VNDB personal access tokens.
pub const VNDB_KEYRING_SERVICE: &str = "com.moeplay.app.account-sync.v1";
pub const VNDB_KEYRING_ACCOUNT: &str = "v1:vndb_token:global";

/// Extract normalized external tracking IDs from a `Game`.
pub fn game_external_ids(game: &Game) -> Vec<(AccountProvider, String)> {
    let mut out = Vec::new();
    if let Some(raw_bgm) = game
        .metadata
        .bangumi_id
        .as_deref()
        .or(game.bangumi_id.as_deref())
    {
        if let Some(id) = normalize_bangumi_id(raw_bgm) {
            out.push((AccountProvider::Bangumi, id.to_string()));
        }
    }
    if let Some(raw_vndb) = game.metadata.vndb_id.as_deref().or(game.vndb_id.as_deref()) {
        if let Some(id) = normalize_vndb_id(raw_vndb) {
            out.push((AccountProvider::Vndb, id));
        }
    }
    out
}

/// Classified HTTP error for account sync providers.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SyncHttpError {
    #[error("凭证未授权 (HTTP {status}): {message}")]
    Unauthorized { status: u16, message: String },
    #[error("可重试错误: {message}")]
    Retryable {
        status: Option<u16>,
        message: String,
    },
    #[error("请求失败 (HTTP {status}): {message}")]
    Fatal { status: u16, message: String },
}

pub(crate) fn classify_http_status(
    status: reqwest::StatusCode,
    context: &str,
    token: &str,
) -> SyncHttpError {
    let code = status.as_u16();
    let msg = redact_secret(&format!("{context} (HTTP {code})"), token);
    if status == reqwest::StatusCode::UNAUTHORIZED {
        SyncHttpError::Unauthorized {
            status: code,
            message: msg,
        }
    } else if status == reqwest::StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
        SyncHttpError::Retryable {
            status: Some(code),
            message: msg,
        }
    } else {
        SyncHttpError::Fatal {
            status: code,
            message: msg,
        }
    }
}

pub(crate) fn classify_reqwest_error(
    error: reqwest::Error,
    context: &str,
    token: &str,
) -> SyncHttpError {
    let kind = if error.is_timeout() {
        "请求超时"
    } else if error.is_connect() {
        "连接失败"
    } else {
        "网络请求失败"
    };
    let msg = redact_secret(&format!("{context}：{kind}: {error}"), token);
    SyncHttpError::Retryable {
        status: error.status().map(|s| s.as_u16()),
        message: msg,
    }
}

/// Returned by `account_sync_verify_credentials`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountProfileDto {
    pub provider: String,
    pub username: String,
    pub display_name: Option<String>,
    pub pending_count: usize,
    pub auth_invalid: bool,
}

/// Per-provider queue & circuit-breaker snapshot returned to UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderQueueStatus {
    pub provider: String,
    pub pending_count: usize,
    pub auth_invalid: bool,
    pub last_error: Option<String>,
    pub last_verified_at: Option<i64>,
    pub username: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderPullSummary {
    pub provider: String,
    pub fetched: usize,
    pub matched: usize,
    pub updated: usize,
    pub skipped_no_token: bool,
    pub auth_invalid: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountPullReport {
    pub total_updated: usize,
    pub providers: Vec<ProviderPullSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueFlushReport {
    pub attempted: usize,
    pub succeeded: usize,
    pub retried: usize,
    pub skipped_auth_invalid: usize,
    pub skipped_no_token: usize,
    pub failed: usize,
    pub errors: Vec<String>,
    pub provider_statuses: Vec<ProviderQueueStatus>,
}

/// Current Unix timestamp in seconds.
pub fn now_unix_secs() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Best-effort non-blocking enqueue triggered after local completion status or rating updates.
/// Never fails the caller or blocks on network I/O.
pub fn enqueue_game_update_best_effort(app: &tauri::AppHandle, game: &Game) {
    let external_ids = game_external_ids(game);
    if external_ids.is_empty() {
        return;
    }
    let game_snapshot = game.clone();
    let app_handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        let Ok(app_data_dir) = app_handle.path().app_data_dir() else {
            return;
        };
        let queue_path = queue::queue_db_path(&app_data_dir);
        let Ok(sync_queue) = queue::SyncQueue::open(&queue_path) else {
            tracing::debug!("account_sync: failed to open sync queue DB");
            return;
        };
        if let Err(err) = sync_queue.enqueue_game(&game_snapshot, now_unix_secs()) {
            tracing::debug!(error = %err, "account_sync: best-effort enqueue failed");
        }
    });
}

/// Flush due queue items against injectable provider base URLs and token lookup.
pub async fn flush_queue_with_endpoints<F, Fut>(
    sync_queue: &queue::SyncQueue,
    bangumi_base_url: &str,
    vndb_base_url: &str,
    game_id_filter: Option<&str>,
    now_ts: i64,
    mut resolve_token: F,
) -> Result<QueueFlushReport, String>
where
    F: FnMut(AccountProvider) -> Fut,
    Fut: Future<Output = Result<Option<String>, String>>,
{
    let all_items = sync_queue.list_all()?;
    let due_items = sync_queue.list_due(now_ts, game_id_filter)?;

    let mut report = QueueFlushReport {
        attempted: 0,
        succeeded: 0,
        retried: 0,
        skipped_auth_invalid: 0,
        skipped_no_token: 0,
        failed: 0,
        errors: Vec::new(),
        provider_statuses: Vec::new(),
    };

    for item in &all_items {
        if let Some(filter) = game_id_filter {
            if item.game_id != filter {
                continue;
            }
        }
        if item.auth_invalid {
            report.skipped_auth_invalid += 1;
        }
    }

    let bgm_client = bangumi_game::BangumiGameClient::with_base_url(bangumi_base_url);
    let vndb_client = vndb_ulist::VndbUlistClient::with_base_url(vndb_base_url);
    let mut token_cache: HashMap<AccountProvider, Option<String>> = HashMap::new();
    let mut tripped_providers: HashMap<AccountProvider, bool> = HashMap::new();

    for item in due_items {
        if tripped_providers
            .get(&item.provider)
            .copied()
            .unwrap_or(false)
        {
            report.skipped_auth_invalid += 1;
            continue;
        }

        let token = if let Some(cached) = token_cache.get(&item.provider) {
            cached.clone()
        } else {
            match resolve_token(item.provider).await {
                Ok(tok) => {
                    let clean = tok.filter(|t| !t.trim().is_empty());
                    token_cache.insert(item.provider, clean.clone());
                    clean
                }
                Err(err) => {
                    report.errors.push(format!(
                        "{} 凭据读取失败: {err}",
                        item.provider.display_name()
                    ));
                    report.skipped_no_token += 1;
                    continue;
                }
            }
        };

        let Some(token) = token else {
            report.skipped_no_token += 1;
            continue;
        };

        report.attempted += 1;

        let push_result = match item.provider {
            AccountProvider::Bangumi => match normalize_bangumi_id(&item.external_id) {
                Some(subject_id) => {
                    bgm_client
                        .push_game_collection(subject_id, item.status, item.rating, &token)
                        .await
                }
                None => Err(SyncHttpError::Fatal {
                    status: 400,
                    message: format!("无效的 Bangumi subject_id: {}", item.external_id),
                }),
            },
            AccountProvider::Vndb => match normalize_vndb_id(&item.external_id) {
                Some(vn_id) => {
                    vndb_client
                        .patch_ulist_entry(&vn_id, item.status, item.rating, &token)
                        .await
                }
                None => Err(SyncHttpError::Fatal {
                    status: 400,
                    message: format!("无效的 VNDB ID: {}", item.external_id),
                }),
            },
        };

        match push_result {
            Ok(()) => {
                sync_queue.mark_done(item.id)?;
                report.succeeded += 1;
            }
            Err(SyncHttpError::Unauthorized { message, .. }) => {
                sync_queue.mark_auth_invalid(item.provider, &message, now_ts)?;
                tripped_providers.insert(item.provider, true);
                report.skipped_auth_invalid += 1;
                report.errors.push(message);
            }
            Err(SyncHttpError::Retryable { message, .. }) => {
                sync_queue.record_retry(item.id, &message, now_ts)?;
                report.retried += 1;
                report.errors.push(message);
            }
            Err(SyncHttpError::Fatal { message, .. }) => {
                sync_queue.record_fatal(item.id, &message, now_ts)?;
                report.failed += 1;
                report.errors.push(message);
            }
        }
    }

    report.provider_statuses = sync_queue.provider_statuses()?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::CompletionStatus;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[test]
    fn status_mapping_round_trips_core_states() {
        let cases = [
            (
                CompletionStatus::NotStarted,
                SyncPlayStatus::Unplayed,
                1u8,
                "queued",
                5i64,
            ),
            (
                CompletionStatus::Playing,
                SyncPlayStatus::Playing,
                3u8,
                "playing",
                1i64,
            ),
            (
                CompletionStatus::Completed,
                SyncPlayStatus::Completed,
                2u8,
                "finished",
                2i64,
            ),
            (
                CompletionStatus::OnHold,
                SyncPlayStatus::Shelved,
                4u8,
                "stalled",
                3i64,
            ),
            (
                CompletionStatus::Dropped,
                SyncPlayStatus::Dropped,
                5u8,
                "dropped",
                4i64,
            ),
        ];

        for (local, canonical, bgm_type, vndb_str, vndb_label) in cases {
            assert_eq!(SyncPlayStatus::from_completion_status(&local), canonical);
            assert_eq!(canonical.to_completion_status(), local);
            assert_eq!(canonical.to_bangumi_type(), bgm_type);
            assert_eq!(SyncPlayStatus::from_bangumi_type(bgm_type), Some(canonical));
            assert_eq!(canonical.to_vndb_status(), vndb_str);
            assert_eq!(SyncPlayStatus::from_vndb_status(vndb_str), Some(canonical));
            assert_eq!(canonical.to_vndb_label_id(), vndb_label);
            assert_eq!(
                SyncPlayStatus::from_vndb_label_id(vndb_label),
                Some(canonical)
            );
        }

        // Secondary MoePlay states fold cleanly into canonical sync states.
        assert_eq!(
            SyncPlayStatus::from_completion_status(&CompletionStatus::PlanToPlay),
            SyncPlayStatus::Unplayed
        );
        assert_eq!(
            SyncPlayStatus::from_completion_status(&CompletionStatus::Replaying),
            SyncPlayStatus::Playing
        );
    }

    #[test]
    fn rating_mapping_normalizes_bangumi_and_vndb_scales() {
        for r in 1..=10 {
            let bgm = local_rating_to_bangumi(Some(r as f64)).unwrap();
            assert_eq!(bgm, r as u8);
            assert_eq!(bangumi_rate_to_local(bgm), Some(r as f64));
        }
        assert_eq!(local_rating_to_bangumi(Some(8.6)), Some(9));
        assert_eq!(local_rating_to_bangumi(Some(0.0)), None);
        assert_eq!(local_rating_to_bangumi(None), None);
        assert_eq!(bangumi_rate_to_local(0), None);
        assert_eq!(bangumi_rate_to_local(11), None);

        assert_eq!(local_rating_to_vndb(Some(1.0)), Some(10));
        assert_eq!(local_rating_to_vndb(Some(8.5)), Some(85));
        assert_eq!(local_rating_to_vndb(Some(10.0)), Some(100));
        assert_eq!(local_rating_to_vndb(Some(12.0)), Some(100));
        assert_eq!(local_rating_to_vndb(Some(0.0)), None);
        assert_eq!(local_rating_to_vndb(None), None);
        assert_eq!(vndb_vote_to_local(Some(85)), Some(8.5));
        assert_eq!(vndb_vote_to_local(Some(100)), Some(10.0));
        assert_eq!(vndb_vote_to_local(Some(9)), None);
        assert_eq!(vndb_vote_to_local(None), None);
    }

    #[test]
    fn external_id_normalization_and_secret_redaction() {
        assert_eq!(normalize_bangumi_id(" 12345 "), Some(12345));
        assert_eq!(normalize_bangumi_id("0"), None);
        assert_eq!(normalize_bangumi_id("abc"), None);

        assert_eq!(normalize_vndb_id("V17"), Some("v17".to_string()));
        assert_eq!(normalize_vndb_id("v2002"), Some("v2002".to_string()));
        assert_eq!(normalize_vndb_id("42"), Some("v42".to_string()));
        assert_eq!(normalize_vndb_id("v0"), None);
        assert_eq!(normalize_vndb_id("bad"), None);

        assert_eq!(
            redact_secret("failed with super-secret-tok in header", "super-secret-tok"),
            "failed with [REDACTED] in header"
        );
    }

    #[tokio::test]
    async fn flush_trips_circuit_breaker_on_401_and_retries_on_503() {
        let bgm_server = MockServer::start().await;
        let vndb_server = MockServer::start().await;

        Mock::given(method("POST"))
            .and(path("/v0/users/-/collections/101"))
            .and(header("authorization", "Bearer dead-token"))
            .respond_with(ResponseTemplate::new(401))
            .expect(1)
            .mount(&bgm_server)
            .await;

        Mock::given(method("PATCH"))
            .and(path("/kana/ulist/v17"))
            .and(header("authorization", "Token valid-vndb"))
            .respond_with(ResponseTemplate::new(503))
            .up_to_n_times(1)
            .expect(1)
            .mount(&vndb_server)
            .await;

        let queue = queue::SyncQueue::open_in_memory().unwrap();
        queue
            .enqueue(
                "g1",
                AccountProvider::Bangumi,
                "101",
                SyncPlayStatus::Playing,
                Some(8.0),
                1_000,
            )
            .unwrap();
        queue
            .enqueue(
                "g2",
                AccountProvider::Bangumi,
                "102",
                SyncPlayStatus::Completed,
                Some(9.0),
                1_000,
            )
            .unwrap();
        queue
            .enqueue(
                "g3",
                AccountProvider::Vndb,
                "v17",
                SyncPlayStatus::Shelved,
                Some(7.5),
                1_000,
            )
            .unwrap();

        let report = flush_queue_with_endpoints(
            &queue,
            &bgm_server.uri(),
            &vndb_server.uri(),
            None,
            1_000,
            |provider| async move {
                Ok(match provider {
                    AccountProvider::Bangumi => Some("dead-token".to_string()),
                    AccountProvider::Vndb => Some("valid-vndb".to_string()),
                })
            },
        )
        .await
        .unwrap();

        assert_eq!(report.attempted, 2); // g1 (401) + g3 (503); g2 stopped by circuit breaker!
        assert_eq!(report.retried, 1);
        assert!(report.skipped_auth_invalid >= 1);
        assert!(queue.is_auth_invalid(AccountProvider::Bangumi).unwrap());
        assert!(!queue.is_auth_invalid(AccountProvider::Vndb).unwrap());

        let all = queue.list_all().unwrap();
        let bgm_items: Vec<_> = all
            .iter()
            .filter(|i| i.provider == AccountProvider::Bangumi)
            .collect();
        assert_eq!(bgm_items.len(), 2);
        assert!(bgm_items.iter().all(|i| i.auth_invalid));

        let vndb_item = all
            .iter()
            .find(|i| i.provider == AccountProvider::Vndb)
            .unwrap();
        assert_eq!(vndb_item.attempts, 1);
        assert!(vndb_item.next_retry_at > 1_000);

        // Second flush while Bangumi auth_invalid is set must NOT hit Bangumi again!
        let report2 = flush_queue_with_endpoints(
            &queue,
            &bgm_server.uri(),
            &vndb_server.uri(),
            None,
            1_001,
            |provider| async move {
                Ok(match provider {
                    AccountProvider::Bangumi => Some("dead-token".to_string()),
                    AccountProvider::Vndb => Some("valid-vndb".to_string()),
                })
            },
        )
        .await
        .unwrap();
        assert_eq!(report2.attempted, 0);
        assert_eq!(report2.skipped_auth_invalid, 2);

        // Verify clearing auth_invalid restores Bangumi rows for flushing.
        queue
            .clear_auth_invalid(AccountProvider::Bangumi, "alice", 2_000)
            .unwrap();
        Mock::given(method("POST"))
            .and(path("/v0/users/-/collections/101"))
            .and(header("authorization", "Bearer fresh-token"))
            .respond_with(ResponseTemplate::new(204))
            .mount(&bgm_server)
            .await;
        Mock::given(method("POST"))
            .and(path("/v0/users/-/collections/102"))
            .and(header("authorization", "Bearer fresh-token"))
            .respond_with(ResponseTemplate::new(204))
            .mount(&bgm_server)
            .await;
        Mock::given(method("PATCH"))
            .and(path("/kana/ulist/v17"))
            .and(header("authorization", "Token valid-vndb"))
            .respond_with(ResponseTemplate::new(204))
            .mount(&vndb_server)
            .await;

        let report3 = flush_queue_with_endpoints(
            &queue,
            &bgm_server.uri(),
            &vndb_server.uri(),
            None,
            2_000,
            |provider| async move {
                Ok(match provider {
                    AccountProvider::Bangumi => Some("fresh-token".to_string()),
                    AccountProvider::Vndb => Some("valid-vndb".to_string()),
                })
            },
        )
        .await
        .unwrap();
        assert_eq!(report3.succeeded, 3);
        assert!(queue.list_all().unwrap().is_empty());
    }
}
