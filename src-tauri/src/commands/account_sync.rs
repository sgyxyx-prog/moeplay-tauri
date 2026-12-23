//! Tauri commands for Bangumi game & VNDB account status/rating synchronization.

use crate::account_sync::bangumi_game::BangumiGameClient;
use crate::account_sync::queue::{queue_db_path, SyncQueue};
use crate::account_sync::vndb_ulist::VndbUlistClient;
use crate::account_sync::{
    flush_queue_with_endpoints, normalize_bangumi_id, normalize_vndb_id, now_unix_secs,
    AccountProfileDto, AccountProvider, AccountPullReport, ProviderPullSummary, QueueFlushReport,
    SyncHttpError, SyncPlayStatus, DEFAULT_BANGUMI_BASE_URL, DEFAULT_VNDB_BASE_URL,
    VNDB_KEYRING_ACCOUNT, VNDB_KEYRING_SERVICE,
};
use crate::db::Database;
use crate::models::Game;
use crate::secret_store::{SecretKind, SecretStore};
use std::collections::HashMap;
use tauri::{AppHandle, Manager, State};

const MISSING_BANGUMI_TOKEN_MSG: &str =
    "未配置 Bangumi Access Token，请在上方 Bangumi 设置中保存凭证后再试";
const MISSING_VNDB_TOKEN_MSG: &str =
    "未配置 VNDB Token，请先通过凭据设置保存 VNDB Token（vndb_token）后再试";

fn open_sync_queue(app: &AppHandle) -> Result<SyncQueue, String> {
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("应用数据目录不可用: {e}"))?;
    SyncQueue::open(queue_db_path(&app_data_dir))
}

fn read_legacy_vndb_token() -> Result<Option<String>, String> {
    let entry = keyring::Entry::new(VNDB_KEYRING_SERVICE, VNDB_KEYRING_ACCOUNT)
        .map_err(|_| "VNDB 凭据存储不可用".to_string())?;
    match entry.get_password() {
        Ok(secret) if !secret.trim().is_empty() => Ok(Some(secret)),
        Ok(_) | Err(keyring::Error::NoEntry) => Ok(None),
        Err(_) => Err("读取 VNDB 凭据失败".to_string()),
    }
}

fn delete_legacy_vndb_token() {
    match keyring::Entry::new(VNDB_KEYRING_SERVICE, VNDB_KEYRING_ACCOUNT) {
        Ok(entry) => match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => {}
            Err(_) => {
                tracing::warn!("failed to remove legacy VNDB keyring entry after migration");
            }
        },
        Err(_) => {
            tracing::warn!("legacy VNDB keyring unavailable during cleanup");
        }
    }
}

fn read_vndb_token_with_migration<FReadLegacy, FDeleteLegacy>(
    store: &SecretStore,
    read_legacy: FReadLegacy,
    delete_legacy: FDeleteLegacy,
) -> Result<Option<String>, String>
where
    FReadLegacy: FnOnce() -> Result<Option<String>, String>,
    FDeleteLegacy: FnOnce(),
{
    if let Some(secret) = store
        .get(SecretKind::VndbToken, None)
        .map_err(|e| e.to_string())?
    {
        if !secret.trim().is_empty() {
            return Ok(Some(secret));
        }
    }
    let legacy = read_legacy()?;
    if let Some(secret) = legacy.filter(|s| !s.trim().is_empty()) {
        store
            .set(SecretKind::VndbToken, None, &secret)
            .map_err(|e| e.to_string())?;
        delete_legacy();
        return Ok(Some(secret));
    }
    Ok(None)
}

#[cfg_attr(not(test), allow(dead_code))]
fn write_vndb_token_with_cleanup<FDeleteLegacy>(
    store: &SecretStore,
    token: &str,
    delete_legacy: FDeleteLegacy,
) -> Result<(), String>
where
    FDeleteLegacy: FnOnce(),
{
    store
        .set(SecretKind::VndbToken, None, token)
        .map_err(|e| e.to_string())?;
    delete_legacy();
    Ok(())
}

#[cfg_attr(not(test), allow(dead_code))]
fn delete_vndb_token_with_cleanup<FDeleteLegacy>(
    store: &SecretStore,
    delete_legacy: FDeleteLegacy,
) -> Result<(), String>
where
    FDeleteLegacy: FnOnce(),
{
    store
        .delete(SecretKind::VndbToken, None)
        .map_err(|e| e.to_string())?;
    delete_legacy();
    Ok(())
}

async fn read_provider_token(
    app: &AppHandle,
    provider: AccountProvider,
) -> Result<Option<String>, String> {
    match provider {
        AccountProvider::Bangumi => {
            let store = app.state::<SecretStore>().inner().clone();
            tauri::async_runtime::spawn_blocking(move || {
                store
                    .get(SecretKind::BangumiToken, None)
                    .map_err(|e| e.to_string())
            })
            .await
            .map_err(|_| "读取 Bangumi 凭据任务失败".to_string())?
        }
        AccountProvider::Vndb => {
            let store = app.state::<SecretStore>().inner().clone();
            tauri::async_runtime::spawn_blocking(move || {
                read_vndb_token_with_migration(
                    &store,
                    read_legacy_vndb_token,
                    delete_legacy_vndb_token,
                )
            })
            .await
            .map_err(|_| "读取 VNDB 凭据任务失败".to_string())?
        }
    }
}

fn require_token_error(provider: AccountProvider) -> String {
    match provider {
        AccountProvider::Bangumi => MISSING_BANGUMI_TOKEN_MSG.to_string(),
        AccountProvider::Vndb => MISSING_VNDB_TOKEN_MSG.to_string(),
    }
}

fn rating_differs(local: Option<f64>, remote: Option<f64>) -> bool {
    match (local, remote) {
        (None, None) => false,
        (Some(a), Some(b)) => (a - b).abs() > 0.05,
        (Some(_), None) => false, // Do not erase local rating when remote entry is unrated.
        (None, Some(_)) => true,
    }
}

fn apply_remote_item(
    db: &Database,
    game: &Game,
    remote_status: SyncPlayStatus,
    remote_rating: Option<f64>,
) -> Result<bool, String> {
    let mut updated = false;
    let current_status =
        SyncPlayStatus::from_completion_status(&game.play_tracker.completion_status);
    if current_status != remote_status {
        db.update_completion_status(&game.id, remote_status.to_completion_status())?;
        updated = true;
    }
    let current_rating = game.play_tracker.user_rating.or(game.rating);
    if rating_differs(current_rating, remote_rating) {
        db.update_user_rating(&game.id, remote_rating)?;
        updated = true;
    }
    Ok(updated)
}

/// Verify credentials for `"bangumi"` or `"vndb"` and clear any HTTP 401 circuit breaker.
#[tauri::command]
pub async fn account_sync_verify_credentials(
    provider: String,
    app: AppHandle,
) -> Result<AccountProfileDto, String> {
    let provider = AccountProvider::parse(&provider)?;
    let token = read_provider_token(&app, provider)
        .await?
        .filter(|t| !t.trim().is_empty())
        .ok_or_else(|| require_token_error(provider))?;
    let sync_queue = open_sync_queue(&app)?;
    let now_ts = now_unix_secs();

    let (username, display_name) = match provider {
        AccountProvider::Bangumi => {
            let client = BangumiGameClient::new();
            match client.verify_credentials(&token).await {
                Ok(me) => (me.username, me.nickname),
                Err(SyncHttpError::Unauthorized { message, .. }) => {
                    let _ = sync_queue.mark_auth_invalid(provider, &message, now_ts);
                    return Err(message);
                }
                Err(err) => return Err(err.to_string()),
            }
        }
        AccountProvider::Vndb => {
            let client = VndbUlistClient::new();
            match client.verify_credentials(&token).await {
                Ok(info) => (info.username.clone(), Some(info.id)),
                Err(SyncHttpError::Unauthorized { message, .. }) => {
                    let _ = sync_queue.mark_auth_invalid(provider, &message, now_ts);
                    return Err(message);
                }
                Err(err) => return Err(err.to_string()),
            }
        }
    };

    sync_queue.clear_auth_invalid(provider, &username, now_ts)?;
    let statuses = sync_queue.provider_statuses()?;
    let pending_count = statuses
        .iter()
        .find(|s| s.provider == provider.as_str())
        .map(|s| s.pending_count)
        .unwrap_or(0);

    Ok(AccountProfileDto {
        provider: provider.as_str().to_string(),
        username,
        display_name,
        pending_count,
        auth_invalid: false,
    })
}

/// Pull remote statuses & ratings from configured providers and update matching local games.
#[tauri::command]
pub async fn account_sync_pull_statuses(
    db: State<'_, Database>,
    app: AppHandle,
) -> Result<AccountPullReport, String> {
    let sync_queue = open_sync_queue(&app)?;
    let games = db.get_games();
    let now_ts = now_unix_secs();

    let mut bgm_index: HashMap<String, Game> = HashMap::new();
    let mut vndb_index: HashMap<String, Game> = HashMap::new();
    for game in games {
        if let Some(id) = game
            .metadata
            .bangumi_id
            .as_deref()
            .or(game.bangumi_id.as_deref())
            .and_then(normalize_bangumi_id)
        {
            bgm_index.insert(id.to_string(), game.clone());
        }
        if let Some(id) = game
            .metadata
            .vndb_id
            .as_deref()
            .or(game.vndb_id.as_deref())
            .and_then(normalize_vndb_id)
        {
            vndb_index.insert(id, game);
        }
    }

    let mut summaries = Vec::with_capacity(AccountProvider::ALL.len());
    let mut total_updated = 0usize;

    for provider in AccountProvider::ALL {
        if sync_queue.is_auth_invalid(provider).unwrap_or(false) {
            summaries.push(ProviderPullSummary {
                provider: provider.as_str().to_string(),
                fetched: 0,
                matched: 0,
                updated: 0,
                skipped_no_token: false,
                auth_invalid: true,
                error: Some(format!(
                    "{} 凭证已失效，请重新验证凭证",
                    provider.display_name()
                )),
            });
            continue;
        }

        let token = match read_provider_token(&app, provider).await {
            Ok(Some(tok)) if !tok.trim().is_empty() => tok,
            Ok(_) => {
                summaries.push(ProviderPullSummary {
                    provider: provider.as_str().to_string(),
                    fetched: 0,
                    matched: 0,
                    updated: 0,
                    skipped_no_token: true,
                    auth_invalid: false,
                    error: Some(require_token_error(provider)),
                });
                continue;
            }
            Err(err) => {
                summaries.push(ProviderPullSummary {
                    provider: provider.as_str().to_string(),
                    fetched: 0,
                    matched: 0,
                    updated: 0,
                    skipped_no_token: true,
                    auth_invalid: false,
                    error: Some(err),
                });
                continue;
            }
        };

        let remote_result = match provider {
            AccountProvider::Bangumi => {
                let client = BangumiGameClient::new();
                match client.verify_credentials(&token).await {
                    Ok(me) => client.fetch_game_collections(&me.username, &token).await,
                    Err(err) => Err(err),
                }
            }
            AccountProvider::Vndb => {
                let client = VndbUlistClient::new();
                match client.verify_credentials(&token).await {
                    Ok(info) => client.fetch_ulist(&info.id, &token).await,
                    Err(err) => Err(err),
                }
            }
        };

        let items = match remote_result {
            Ok(items) => items,
            Err(SyncHttpError::Unauthorized { message, .. }) => {
                let _ = sync_queue.mark_auth_invalid(provider, &message, now_ts);
                summaries.push(ProviderPullSummary {
                    provider: provider.as_str().to_string(),
                    fetched: 0,
                    matched: 0,
                    updated: 0,
                    skipped_no_token: false,
                    auth_invalid: true,
                    error: Some(message),
                });
                continue;
            }
            Err(err) => {
                summaries.push(ProviderPullSummary {
                    provider: provider.as_str().to_string(),
                    fetched: 0,
                    matched: 0,
                    updated: 0,
                    skipped_no_token: false,
                    auth_invalid: false,
                    error: Some(err.to_string()),
                });
                continue;
            }
        };

        let index = match provider {
            AccountProvider::Bangumi => &bgm_index,
            AccountProvider::Vndb => &vndb_index,
        };
        let fetched = items.len();
        let mut matched = 0usize;
        let mut updated = 0usize;
        let mut first_error = None;

        for item in items {
            let Some(game) = index.get(&item.external_id) else {
                continue;
            };
            matched += 1;
            match apply_remote_item(db.inner(), game, item.status, item.rating) {
                Ok(true) => updated += 1,
                Ok(false) => {}
                Err(err) => {
                    if first_error.is_none() {
                        first_error = Some(err);
                    }
                }
            }
        }

        total_updated += updated;
        summaries.push(ProviderPullSummary {
            provider: provider.as_str().to_string(),
            fetched,
            matched,
            updated,
            skipped_no_token: false,
            auth_invalid: false,
            error: first_error,
        });
    }

    Ok(AccountPullReport {
        total_updated,
        providers: summaries,
    })
}

/// Enqueue and immediately attempt to push one local game's status & rating.
#[tauri::command]
pub async fn account_sync_push_game(
    game_id: String,
    db: State<'_, Database>,
    app: AppHandle,
) -> Result<QueueFlushReport, String> {
    let game = db.get_game(&game_id)?;
    let sync_queue = open_sync_queue(&app)?;
    let now_ts = now_unix_secs();
    let enqueued = sync_queue.enqueue_game(&game, now_ts)?;
    if enqueued == 0 {
        return Err("该游戏尚未绑定有效的 Bangumi ID 或 VNDB ID".to_string());
    }
    let app_handle = app.clone();
    flush_queue_with_endpoints(
        &sync_queue,
        DEFAULT_BANGUMI_BASE_URL,
        DEFAULT_VNDB_BASE_URL,
        Some(&game_id),
        now_ts,
        move |provider| {
            let app_inner = app_handle.clone();
            async move { read_provider_token(&app_inner, provider).await }
        },
    )
    .await
}

/// Flush all due items from the persistent sync queue.
#[tauri::command]
pub async fn account_sync_flush_queue(app: AppHandle) -> Result<QueueFlushReport, String> {
    let sync_queue = open_sync_queue(&app)?;
    let now_ts = now_unix_secs();
    let app_handle = app.clone();
    flush_queue_with_endpoints(
        &sync_queue,
        DEFAULT_BANGUMI_BASE_URL,
        DEFAULT_VNDB_BASE_URL,
        None,
        now_ts,
        move |provider| {
            let app_inner = app_handle.clone();
            async move { read_provider_token(&app_inner, provider).await }
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secret_store::{BackendError, SecretBackend};
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct MemoryBackend {
        values: Mutex<HashMap<(String, String), String>>,
    }

    impl SecretBackend for MemoryBackend {
        fn set(&self, service: &str, account: &str, secret: &str) -> Result<(), BackendError> {
            self.values.lock().unwrap().insert(
                (service.to_string(), account.to_string()),
                secret.to_string(),
            );
            Ok(())
        }

        fn get(&self, service: &str, account: &str) -> Result<String, BackendError> {
            self.values
                .lock()
                .unwrap()
                .get(&(service.to_string(), account.to_string()))
                .cloned()
                .ok_or(BackendError::Missing)
        }

        fn delete(&self, service: &str, account: &str) -> Result<(), BackendError> {
            self.values
                .lock()
                .unwrap()
                .remove(&(service.to_string(), account.to_string()))
                .map(|_| ())
                .ok_or(BackendError::Missing)
        }
    }

    #[test]
    fn vndb_token_migrates_from_legacy_keyring_and_clears_legacy() {
        let store = SecretStore::with_backend(Arc::new(MemoryBackend::default()));
        let mut legacy_deleted = false;

        let migrated = read_vndb_token_with_migration(
            &store,
            || Ok(Some("legacy-vndb-token".to_string())),
            || legacy_deleted = true,
        )
        .unwrap();
        assert_eq!(migrated.as_deref(), Some("legacy-vndb-token"));
        assert!(legacy_deleted);
        assert_eq!(
            store.get(SecretKind::VndbToken, None).unwrap().as_deref(),
            Some("legacy-vndb-token")
        );

        let mut legacy_checked = false;
        let cached = read_vndb_token_with_migration(
            &store,
            || {
                legacy_checked = true;
                Ok(Some("stale-legacy".to_string()))
            },
            || panic!("legacy should not be deleted when SecretStore already has value"),
        )
        .unwrap();
        assert_eq!(cached.as_deref(), Some("legacy-vndb-token"));
        assert!(!legacy_checked);
    }

    #[test]
    fn vndb_token_write_and_delete_clear_legacy_leftover() {
        let store = SecretStore::with_backend(Arc::new(MemoryBackend::default()));
        let mut write_cleaned = false;
        write_vndb_token_with_cleanup(&store, "new-token", || write_cleaned = true).unwrap();
        assert!(write_cleaned);
        assert_eq!(
            store.get(SecretKind::VndbToken, None).unwrap().as_deref(),
            Some("new-token")
        );

        let mut delete_cleaned = false;
        delete_vndb_token_with_cleanup(&store, || delete_cleaned = true).unwrap();
        assert!(delete_cleaned);
        assert_eq!(store.get(SecretKind::VndbToken, None).unwrap(), None);
    }
}
