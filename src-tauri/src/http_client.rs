// 萌游 MoeGame · HTTP 客户端统一构造
//
// 默认强制启用 TLS 证书校验，仅在显式设置 MOEGAME_INSECURE_TLS=1 时关闭。

use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::Duration;

static GLOBAL_PROXY: RwLock<Option<String>> = RwLock::new(None);
static PROXY_GENERATION: AtomicU64 = AtomicU64::new(1);
static WARNED_INVALID_PROXIES: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

fn validate_proxy_url(raw: &str) -> Result<(String, reqwest::Proxy), String> {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    let valid_scheme = lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("socks5://")
        || lower.starts_with("socks5h://");
    if !valid_scheme {
        return Err(format!(
            "不支持的代理协议（仅支持 http/https/socks5/socks5h）: {trimmed}"
        ));
    }
    let proxy =
        reqwest::Proxy::all(trimmed).map_err(|e| format!("无效的代理地址 `{trimmed}`: {e}"))?;
    Ok((trimmed.to_string(), proxy))
}

fn warn_invalid_proxy_once(raw: &str, err: &str) {
    let cache = WARNED_INVALID_PROXIES.get_or_init(|| Mutex::new(HashSet::new()));
    let mut warned = cache.lock().unwrap_or_else(|e| e.into_inner());
    if warned.insert(raw.to_string()) {
        tracing::warn!("[http_client] 代理配置无效，回退直连: {err}");
    }
}

/// 设置全局 HTTP 代理（传 `None` 或空串则清除代理）。
///
/// 校验协议必须为 `http://`、`https://`、`socks5://` 或 `socks5h://`，
/// 并通过 `reqwest::Proxy::all` 验证 URL 合法性。
pub fn set_global_proxy(proxy: Option<&str>) -> Result<(), String> {
    let next = match proxy.map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some(raw) => {
            let (normalized, _proxy) = validate_proxy_url(raw)?;
            Some(normalized)
        }
    };
    let mut guard = GLOBAL_PROXY.write().unwrap_or_else(|e| e.into_inner());
    *guard = next;
    PROXY_GENERATION.fetch_add(1, Ordering::AcqRel);
    Ok(())
}

/// 读取当前全局 HTTP 代理配置。
pub fn get_global_proxy() -> Option<String> {
    GLOBAL_PROXY
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// 返回全局代理配置的版本号（每次变更递增），供连接池客户端按需重建。
pub fn global_proxy_generation() -> u64 {
    PROXY_GENERATION.load(Ordering::Acquire)
}

/// 将全局代理（若已配置）与 TLS 策略应用到任意 `reqwest::ClientBuilder`。
pub fn apply_global_proxy(mut builder: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    builder = builder.danger_accept_invalid_certs(insecure_tls_enabled());
    if let Some(raw) = get_global_proxy() {
        match validate_proxy_url(&raw) {
            Ok((_normalized, proxy)) => {
                builder = builder.proxy(proxy);
            }
            Err(err) => {
                warn_invalid_proxy_once(&raw, &err);
            }
        }
    }
    builder
}

/// 代理感知的共享 `reqwest::Client` 缓存：代理未变化时复用连接池，代理变更后自动热重建。
pub struct ProxyAwareClient {
    inner: RwLock<Option<(u64, reqwest::Client)>>,
    factory: fn() -> reqwest::Client,
}

impl ProxyAwareClient {
    pub const fn new(factory: fn() -> reqwest::Client) -> Self {
        Self {
            inner: RwLock::new(None),
            factory,
        }
    }

    pub fn get(&self) -> reqwest::Client {
        let gen = global_proxy_generation();
        if let Some((cached_gen, client)) = self
            .inner
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            if *cached_gen == gen {
                return client.clone();
            }
        }
        let client = (self.factory)();
        let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
        *guard = Some((gen, client.clone()));
        client
    }
}

/// Canonical application User-Agent, derived from the package version.
pub fn app_user_agent() -> String {
    format!("MoePlay/{}", env!("CARGO_PKG_VERSION"))
}

/// Canonical application User-Agent with a stable feature label.
pub fn app_user_agent_with_context(context: &str) -> String {
    let context = context.trim();
    if context.is_empty() {
        app_user_agent()
    } else {
        format!("{} {context}", app_user_agent())
    }
}

/// Browser-compatible User-Agent for sources that reject non-browser clients.
pub fn browser_user_agent() -> String {
    format!(
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36 {}",
        app_user_agent()
    )
}

/// 判断是否通过环境变量禁用 TLS 证书校验。
///
/// 首次调用时会读取 `MOEGAME_INSECURE_TLS`，若值为 `1` 则启用不安全模式，
/// 并打印一次警告日志。
pub fn insecure_tls_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        let enabled = std::env::var("MOEGAME_INSECURE_TLS")
            .map(|v| v.trim() == "1")
            .unwrap_or(false);
        if enabled {
            tracing::warn!(
                "[security] MOEGAME_INSECURE_TLS=1：已禁用 TLS 证书校验（仅供调试使用）"
            );
        }
        enabled
    })
}

/// 构造一个默认启用 TLS 校验的 reqwest 客户端，并应用全局代理配置。
///
/// `timeout_secs` 为整体请求超时，`user_agent` 为 User-Agent 头。
/// 当 `MOEGAME_INSECURE_TLS=1` 时，会调用 `.danger_accept_invalid_certs(true)`。
pub fn build_reqwest_client(timeout_secs: u64, user_agent: impl AsRef<str>) -> reqwest::Client {
    let proxy = get_global_proxy();
    build_reqwest_client_with_proxy(timeout_secs, user_agent, proxy.as_deref())
}

/// 构造一个显式指定可选代理的 reqwest 客户端。
///
/// 若 `proxy_url` 无效则仅打印一次警告并回退为直连，不会返回错误或 panic。
pub fn build_reqwest_client_with_proxy(
    timeout_secs: u64,
    user_agent: impl AsRef<str>,
    proxy_url: Option<&str>,
) -> reqwest::Client {
    let mut builder = reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent(user_agent.as_ref())
        .danger_accept_invalid_certs(insecure_tls_enabled());
    if let Some(raw) = proxy_url.map(str::trim).filter(|s| !s.is_empty()) {
        match validate_proxy_url(raw) {
            Ok((_normalized, proxy)) => {
                builder = builder.proxy(proxy);
            }
            Err(err) => {
                warn_invalid_proxy_once(raw, &err);
            }
        }
    }
    builder.build().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn application_user_agents_follow_the_package_version() {
        let expected = format!("MoePlay/{}", env!("CARGO_PKG_VERSION"));
        assert_eq!(app_user_agent(), expected);
        assert_eq!(
            app_user_agent_with_context("manga"),
            format!("{expected} manga")
        );
        assert!(browser_user_agent().ends_with(&expected));
    }

    fn proxy_test_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn valid_http_and_socks5_proxies_succeed_and_clear() {
        let _guard = proxy_test_lock();
        set_global_proxy(Some("http://127.0.0.1:7890")).unwrap();
        assert_eq!(get_global_proxy().as_deref(), Some("http://127.0.0.1:7890"));
        let _ = build_reqwest_client(10, app_user_agent());

        set_global_proxy(Some("https://127.0.0.1:8443")).unwrap();
        assert_eq!(
            get_global_proxy().as_deref(),
            Some("https://127.0.0.1:8443")
        );

        set_global_proxy(Some("socks5://127.0.0.1:1080")).unwrap();
        assert_eq!(
            get_global_proxy().as_deref(),
            Some("socks5://127.0.0.1:1080")
        );
        let _ =
            build_reqwest_client_with_proxy(10, app_user_agent(), Some("socks5h://127.0.0.1:1080"));

        set_global_proxy(Some("   ")).unwrap();
        assert_eq!(get_global_proxy(), None);

        set_global_proxy(None).unwrap();
        assert_eq!(get_global_proxy(), None);
    }

    #[test]
    fn invalid_proxy_returns_err_without_overwriting_existing() {
        let _guard = proxy_test_lock();
        set_global_proxy(Some("http://127.0.0.1:7890")).unwrap();

        assert!(set_global_proxy(Some("ftp://127.0.0.1:21")).is_err());
        assert!(set_global_proxy(Some("127.0.0.1:7890")).is_err());
        assert!(set_global_proxy(Some("http://[::1")).is_err());
        assert_eq!(get_global_proxy().as_deref(), Some("http://127.0.0.1:7890"));

        // Direct fallback for invalid proxy URL does not panic.
        let _ = build_reqwest_client_with_proxy(5, app_user_agent(), Some("invalid://proxy"));

        set_global_proxy(None).unwrap();
    }
}
