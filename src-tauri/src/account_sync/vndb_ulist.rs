//! VNDB Kana API v2 client for personal visual novel list (`ulist`).

use crate::account_sync::{
    classify_http_status, classify_reqwest_error, local_rating_to_vndb, normalize_vndb_id,
    redact_secret, vndb_vote_to_local, AccountProvider, RemoteCollectionItem, SyncHttpError,
    SyncPlayStatus, DEFAULT_VNDB_BASE_URL,
};
use crate::http_client;
use serde::{Deserialize, Serialize};

const PAGE_RESULTS: u32 = 100;
const MAX_PAGES: u32 = 20;
const STATUS_LABEL_IDS: [i64; 5] = [1, 2, 3, 4, 5];

#[derive(Debug, Clone, Deserialize)]
pub struct VndbAuthInfo {
    pub id: String,
    pub username: String,
    #[serde(default)]
    pub permissions: Vec<String>,
}

#[derive(Debug, Serialize)]
struct VndbUlistQuery<'a> {
    user: &'a str,
    fields: &'static str,
    results: u32,
    page: u32,
}

#[derive(Debug, Deserialize)]
struct VndbUlistResponse {
    #[serde(default)]
    results: Vec<VndbUlistItem>,
    #[serde(default)]
    more: bool,
}

#[derive(Debug, Deserialize)]
struct VndbUlistItem {
    id: String,
    #[serde(default)]
    vote: Option<u16>,
    #[serde(default)]
    labels: Vec<VndbLabel>,
    #[serde(default)]
    lastmod: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct VndbLabel {
    id: i64,
    #[serde(default)]
    label: String,
}

#[derive(Debug, Serialize)]
struct VndbUlistPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    vote: Option<u8>,
    labels_set: Vec<i64>,
    labels_unset: Vec<i64>,
}

#[derive(Clone)]
pub struct VndbUlistClient {
    client: reqwest::Client,
    base_url: String,
}

impl Default for VndbUlistClient {
    fn default() -> Self {
        Self::new()
    }
}

impl VndbUlistClient {
    pub fn new() -> Self {
        Self::with_base_url(DEFAULT_VNDB_BASE_URL)
    }

    pub fn with_base_url(base_url: &str) -> Self {
        Self {
            client: http_client::build_reqwest_client(
                15,
                http_client::app_user_agent_with_context("account-sync"),
            ),
            base_url: base_url.trim_end_matches('/').to_string(),
        }
    }

    /// Verify token against `GET /kana/authinfo`.
    pub async fn verify_credentials(&self, token: &str) -> Result<VndbAuthInfo, SyncHttpError> {
        let url = format!("{}/kana/authinfo", self.base_url);
        let resp = self
            .client
            .get(&url)
            .header("Authorization", format!("Token {token}"))
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| classify_reqwest_error(e, "VNDB 凭据校验", token))?;

        if !resp.status().is_success() {
            return Err(classify_http_status(resp.status(), "VNDB 凭据校验", token));
        }

        resp.json::<VndbAuthInfo>()
            .await
            .map_err(|e| SyncHttpError::Fatal {
                status: 502,
                message: redact_secret(&format!("解析 VNDB authinfo 失败: {e}"), token),
            })
    }

    /// Pull a user's VNDB list via `POST /kana/ulist`.
    pub async fn fetch_ulist(
        &self,
        user_id: &str,
        token: &str,
    ) -> Result<Vec<RemoteCollectionItem>, SyncHttpError> {
        let url = format!("{}/kana/ulist", self.base_url);
        let mut items = Vec::new();

        for page in 1..=MAX_PAGES {
            let query = VndbUlistQuery {
                user: user_id,
                fields: "id, vote, labels{id, label}, lastmod",
                results: PAGE_RESULTS,
                page,
            };
            let resp = self
                .client
                .post(&url)
                .header("Authorization", format!("Token {token}"))
                .header("Accept", "application/json")
                .json(&query)
                .send()
                .await
                .map_err(|e| classify_reqwest_error(e, "拉取 VNDB 列表", token))?;

            if !resp.status().is_success() {
                return Err(classify_http_status(resp.status(), "拉取 VNDB 列表", token));
            }

            let body =
                resp.json::<VndbUlistResponse>()
                    .await
                    .map_err(|e| SyncHttpError::Fatal {
                        status: 502,
                        message: redact_secret(&format!("解析 VNDB 列表失败: {e}"), token),
                    })?;

            for entry in body.results {
                let Some(external_id) = normalize_vndb_id(&entry.id) else {
                    continue;
                };
                let status = entry
                    .labels
                    .iter()
                    .find_map(|l| {
                        SyncPlayStatus::from_vndb_label_id(l.id)
                            .or_else(|| SyncPlayStatus::from_vndb_status(&l.label))
                    })
                    .unwrap_or(SyncPlayStatus::Unplayed);
                items.push(RemoteCollectionItem {
                    provider: AccountProvider::Vndb,
                    external_id,
                    status,
                    rating: vndb_vote_to_local(entry.vote),
                    updated_at: entry.lastmod.map(|ts| ts.to_string()),
                });
            }

            if !body.more {
                break;
            }
        }

        Ok(items)
    }

    /// Update a single entry via `PATCH /kana/ulist/{id}` using built-in status label IDs.
    pub async fn patch_ulist_entry(
        &self,
        vn_id: &str,
        status: SyncPlayStatus,
        rating: Option<f64>,
        token: &str,
    ) -> Result<(), SyncHttpError> {
        let normalized_id = normalize_vndb_id(vn_id).ok_or_else(|| SyncHttpError::Fatal {
            status: 400,
            message: format!("无效的 VNDB ID: {vn_id}"),
        })?;
        let target_label = status.to_vndb_label_id();
        let labels_unset = STATUS_LABEL_IDS
            .into_iter()
            .filter(|&id| id != target_label)
            .collect();
        let payload = VndbUlistPatch {
            vote: local_rating_to_vndb(rating),
            labels_set: vec![target_label],
            labels_unset,
        };

        let url = format!("{}/kana/ulist/{}", self.base_url, normalized_id);
        let resp = self
            .client
            .patch(&url)
            .header("Authorization", format!("Token {token}"))
            .header("Accept", "application/json")
            .json(&payload)
            .send()
            .await
            .map_err(|e| classify_reqwest_error(e, "推送 VNDB 列表", token))?;

        if !resp.status().is_success() {
            return Err(classify_http_status(resp.status(), "推送 VNDB 列表", token));
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use wiremock::matchers::{body_json, header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn verifies_authinfo_and_patches_ulist() {
        let server = MockServer::start().await;

        Mock::given(method("GET"))
            .and(path("/kana/authinfo"))
            .and(header("authorization", "Token vndb-secret"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "id": "u42",
                "username": "vn_reader",
                "permissions": ["listread", "listwrite"]
            })))
            .mount(&server)
            .await;

        Mock::given(method("PATCH"))
            .and(path("/kana/ulist/v17"))
            .and(header("authorization", "Token vndb-secret"))
            .and(body_json(json!({
                "vote": 85,
                "labels_set": [1],
                "labels_unset": [2, 3, 4, 5]
            })))
            .respond_with(ResponseTemplate::new(204))
            .mount(&server)
            .await;

        let client = VndbUlistClient::with_base_url(&server.uri());
        let info = client.verify_credentials("vndb-secret").await.unwrap();
        assert_eq!(info.id, "u42");
        assert_eq!(info.username, "vn_reader");

        client
            .patch_ulist_entry("V17", SyncPlayStatus::Playing, Some(8.5), "vndb-secret")
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn fetches_ulist_and_maps_labels_and_votes() {
        let server = MockServer::start().await;

        Mock::given(method("POST"))
            .and(path("/kana/ulist"))
            .and(header("authorization", "Token vndb-secret"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "results": [
                    {
                        "id": "v17",
                        "vote": 90,
                        "labels": [{ "id": 2, "label": "Finished" }],
                        "lastmod": 1733000000
                    },
                    {
                        "id": "v2002",
                        "vote": null,
                        "labels": [{ "id": 3, "label": "Stalled" }]
                    }
                ],
                "more": false
            })))
            .mount(&server)
            .await;

        let client = VndbUlistClient::with_base_url(&server.uri());
        let items = client.fetch_ulist("u42", "vndb-secret").await.unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].external_id, "v17");
        assert_eq!(items[0].status, SyncPlayStatus::Completed);
        assert_eq!(items[0].rating, Some(9.0));
        assert_eq!(items[1].external_id, "v2002");
        assert_eq!(items[1].status, SyncPlayStatus::Shelved);
        assert_eq!(items[1].rating, None);
    }

    #[tokio::test]
    async fn classifies_401_and_5xx_errors() {
        let server = MockServer::start().await;
        let client = VndbUlistClient::with_base_url(&server.uri());

        Mock::given(method("GET"))
            .and(path("/kana/authinfo"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;
        assert!(matches!(
            client.verify_credentials("bad-tok").await,
            Err(SyncHttpError::Unauthorized { status: 401, .. })
        ));

        Mock::given(method("PATCH"))
            .and(path("/kana/ulist/v1"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;
        assert!(matches!(
            client
                .patch_ulist_entry("v1", SyncPlayStatus::Dropped, None, "bad-tok")
                .await,
            Err(SyncHttpError::Retryable {
                status: Some(503),
                ..
            })
        ));
    }
}
