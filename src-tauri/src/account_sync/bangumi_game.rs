//! Bangumi API v0 client for game collections (`subject_type = 4`).

use crate::account_sync::{
    bangumi_rate_to_local, classify_http_status, classify_reqwest_error, local_rating_to_bangumi,
    redact_secret, AccountProvider, RemoteCollectionItem, SyncHttpError, SyncPlayStatus,
    DEFAULT_BANGUMI_BASE_URL,
};
use crate::http_client;
use serde::{Deserialize, Serialize};

const PAGE_LIMIT: u32 = 50;
const MAX_PAGES: u32 = 40;

#[derive(Debug, Clone, Deserialize)]
pub struct BangumiMe {
    pub id: Option<u64>,
    pub username: String,
    pub nickname: Option<String>,
}

#[derive(Debug, Deserialize)]
struct BangumiCollectionsPage {
    #[serde(default)]
    data: Vec<BangumiCollectionItem>,
    #[serde(default)]
    total: u64,
}

#[derive(Debug, Deserialize)]
struct BangumiCollectionItem {
    subject_id: u64,
    #[serde(rename = "type")]
    collection_type: u8,
    #[serde(default)]
    rate: u8,
    #[serde(default)]
    updated_at: Option<String>,
}

#[derive(Debug, Serialize)]
struct BangumiCollectionPayload {
    #[serde(rename = "type")]
    collection_type: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    rate: Option<u8>,
}

#[derive(Clone)]
pub struct BangumiGameClient {
    client: reqwest::Client,
    base_url: String,
}

impl Default for BangumiGameClient {
    fn default() -> Self {
        Self::new()
    }
}

impl BangumiGameClient {
    pub fn new() -> Self {
        Self::with_base_url(DEFAULT_BANGUMI_BASE_URL)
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

    /// Verify token against `GET /v0/me`.
    pub async fn verify_credentials(&self, token: &str) -> Result<BangumiMe, SyncHttpError> {
        let url = format!("{}/v0/me", self.base_url);
        let resp = self
            .client
            .get(&url)
            .bearer_auth(token)
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| classify_reqwest_error(e, "Bangumi 凭据校验", token))?;

        if !resp.status().is_success() {
            return Err(classify_http_status(
                resp.status(),
                "Bangumi 凭据校验",
                token,
            ));
        }

        resp.json::<BangumiMe>()
            .await
            .map_err(|e| SyncHttpError::Fatal {
                status: 502,
                message: redact_secret(&format!("解析 Bangumi 用户信息失败: {e}"), token),
            })
    }

    /// Fetch game collections (`subject_type = 4`) via `GET /v0/users/{username}/collections`.
    pub async fn fetch_game_collections(
        &self,
        username: &str,
        token: &str,
    ) -> Result<Vec<RemoteCollectionItem>, SyncHttpError> {
        let mut items = Vec::new();
        let encoded_user = urlencoding::encode(username);

        for page in 0..MAX_PAGES {
            let offset = page * PAGE_LIMIT;
            let url = format!(
                "{}/v0/users/{}/collections?subject_type=4&limit={}&offset={}",
                self.base_url, encoded_user, PAGE_LIMIT, offset
            );
            let resp = self
                .client
                .get(&url)
                .bearer_auth(token)
                .header("Accept", "application/json")
                .send()
                .await
                .map_err(|e| classify_reqwest_error(e, "拉取 Bangumi 游戏收藏", token))?;

            if !resp.status().is_success() {
                return Err(classify_http_status(
                    resp.status(),
                    "拉取 Bangumi 游戏收藏",
                    token,
                ));
            }

            let body =
                resp.json::<BangumiCollectionsPage>()
                    .await
                    .map_err(|e| SyncHttpError::Fatal {
                        status: 502,
                        message: redact_secret(&format!("解析 Bangumi 游戏收藏失败: {e}"), token),
                    })?;

            let page_len = body.data.len();
            for entry in body.data {
                let Some(status) = SyncPlayStatus::from_bangumi_type(entry.collection_type) else {
                    continue;
                };
                items.push(RemoteCollectionItem {
                    provider: AccountProvider::Bangumi,
                    external_id: entry.subject_id.to_string(),
                    status,
                    rating: bangumi_rate_to_local(entry.rate),
                    updated_at: entry.updated_at,
                });
            }

            if page_len == 0 || (offset as u64 + page_len as u64) >= body.total {
                break;
            }
        }

        Ok(items)
    }

    /// Push game collection status and optional rating via `POST /v0/users/-/collections/{subject_id}`.
    pub async fn push_game_collection(
        &self,
        subject_id: u64,
        status: SyncPlayStatus,
        rating: Option<f64>,
        token: &str,
    ) -> Result<(), SyncHttpError> {
        let url = format!("{}/v0/users/-/collections/{}", self.base_url, subject_id);
        let payload = BangumiCollectionPayload {
            collection_type: status.to_bangumi_type(),
            rate: local_rating_to_bangumi(rating),
        };
        let resp = self
            .client
            .post(&url)
            .bearer_auth(token)
            .header("Accept", "application/json")
            .json(&payload)
            .send()
            .await
            .map_err(|e| classify_reqwest_error(e, "推送 Bangumi 游戏收藏", token))?;

        if !resp.status().is_success() {
            return Err(classify_http_status(
                resp.status(),
                "推送 Bangumi 游戏收藏",
                token,
            ));
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use wiremock::matchers::{body_json, header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn verifies_me_and_pushes_game_collection() {
        let server = MockServer::start().await;

        Mock::given(method("GET"))
            .and(path("/v0/me"))
            .and(header("authorization", "Bearer bgm-secret"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "id": 7,
                "username": "moe_user",
                "nickname": "Moe"
            })))
            .mount(&server)
            .await;

        Mock::given(method("POST"))
            .and(path("/v0/users/-/collections/253"))
            .and(header("authorization", "Bearer bgm-secret"))
            .and(body_json(json!({ "type": 2, "rate": 9 })))
            .respond_with(ResponseTemplate::new(204))
            .mount(&server)
            .await;

        let client = BangumiGameClient::with_base_url(&server.uri());
        let me = client.verify_credentials("bgm-secret").await.unwrap();
        assert_eq!(me.username, "moe_user");
        assert_eq!(me.nickname.as_deref(), Some("Moe"));

        client
            .push_game_collection(253, SyncPlayStatus::Completed, Some(9.2), "bgm-secret")
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn pulls_game_collections_with_subject_type_4() {
        let server = MockServer::start().await;

        Mock::given(method("GET"))
            .and(path("/v0/users/moe_user/collections"))
            .and(query_param("subject_type", "4"))
            .and(query_param("limit", "50"))
            .and(query_param("offset", "0"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [
                    {
                        "subject_id": 1234,
                        "type": 3,
                        "rate": 8,
                        "updated_at": "2026-12-01T00:00:00Z"
                    },
                    {
                        "subject_id": 5678,
                        "type": 4,
                        "rate": 0
                    }
                ],
                "total": 2
            })))
            .mount(&server)
            .await;

        let client = BangumiGameClient::with_base_url(&server.uri());
        let items = client
            .fetch_game_collections("moe_user", "bgm-secret")
            .await
            .unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].external_id, "1234");
        assert_eq!(items[0].status, SyncPlayStatus::Playing);
        assert_eq!(items[0].rating, Some(8.0));
        assert_eq!(items[1].external_id, "5678");
        assert_eq!(items[1].status, SyncPlayStatus::Shelved);
        assert_eq!(items[1].rating, None);
    }

    #[tokio::test]
    async fn classifies_http_errors_distinctly() {
        let server = MockServer::start().await;
        let client = BangumiGameClient::with_base_url(&server.uri());

        Mock::given(method("GET"))
            .and(path("/v0/me"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;
        assert!(matches!(
            client.verify_credentials("tok-401").await,
            Err(SyncHttpError::Unauthorized { status: 401, .. })
        ));

        Mock::given(method("POST"))
            .and(path("/v0/users/-/collections/1"))
            .respond_with(ResponseTemplate::new(429))
            .mount(&server)
            .await;
        assert!(matches!(
            client
                .push_game_collection(1, SyncPlayStatus::Playing, None, "tok")
                .await,
            Err(SyncHttpError::Retryable {
                status: Some(429),
                ..
            })
        ));

        Mock::given(method("POST"))
            .and(path("/v0/users/-/collections/2"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;
        assert!(matches!(
            client
                .push_game_collection(2, SyncPlayStatus::Playing, None, "tok")
                .await,
            Err(SyncHttpError::Fatal { status: 404, .. })
        ));
    }
}
