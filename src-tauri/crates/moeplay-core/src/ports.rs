//! Host-facing port traits and lightweight test doubles for `moeplay-core`.

use serde_json::Value;
use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;

/// Platform-agnostic error returned by core port implementations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreError {
    Secret(String),
    Io(String),
    Validation(String),
    Other(String),
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Secret(msg) => write!(f, "secret error: {msg}"),
            Self::Io(msg) => write!(f, "io error: {msg}"),
            Self::Validation(msg) => write!(f, "validation error: {msg}"),
            Self::Other(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for CoreError {}

/// Credential storage boundary implemented by platform adapters (e.g. OS keyring).
pub trait SecretStorePort: Send + Sync {
    fn get_secret(&self, service: &str, account: &str) -> Result<Option<String>, CoreError>;
    fn set_secret(&self, service: &str, account: &str, secret: &str) -> Result<(), CoreError>;
}

/// Progress/event emission boundary implemented by UI hosts (e.g. Tauri `AppHandle`).
pub trait ProgressSinkPort: Send + Sync {
    fn emit_event(&self, topic: &str, payload: Value);
}

/// No-op event sink for headless runs and unit tests.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopProgressSink;

impl ProgressSinkPort for NoopProgressSink {
    fn emit_event(&self, _topic: &str, _payload: Value) {}
}

/// Mutex-backed in-memory secret store for standalone unit tests.
#[derive(Debug, Default)]
pub struct InMemorySecretStore {
    entries: Mutex<HashMap<(String, String), String>>,
}

impl InMemorySecretStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SecretStorePort for InMemorySecretStore {
    fn get_secret(&self, service: &str, account: &str) -> Result<Option<String>, CoreError> {
        let guard = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        Ok(guard
            .get(&(service.to_owned(), account.to_owned()))
            .cloned())
    }

    fn set_secret(&self, service: &str, account: &str, secret: &str) -> Result<(), CoreError> {
        let mut guard = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.insert((service.to_owned(), account.to_owned()), secret.to_owned());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn in_memory_secret_store_roundtrips_and_overwrites() {
        let store = InMemorySecretStore::new();
        assert_eq!(store.get_secret("svc", "acct").unwrap(), None);

        store.set_secret("svc", "acct", "first").unwrap();
        assert_eq!(
            store.get_secret("svc", "acct").unwrap(),
            Some("first".to_owned())
        );

        store.set_secret("svc", "acct", "second").unwrap();
        assert_eq!(
            store.get_secret("svc", "acct").unwrap(),
            Some("second".to_owned())
        );
        assert_eq!(store.get_secret("svc", "other").unwrap(), None);
        assert_eq!(store.get_secret("other", "acct").unwrap(), None);
    }

    #[test]
    fn noop_progress_sink_and_core_error_display() {
        let sink = NoopProgressSink;
        sink.emit_event("migration://progress", json!({ "percent": 50 }));

        assert_eq!(
            CoreError::Secret("denied".into()).to_string(),
            "secret error: denied"
        );
        assert_eq!(CoreError::Io("eof".into()).to_string(), "io error: eof");
        assert_eq!(
            CoreError::Validation("bad".into()).to_string(),
            "validation error: bad"
        );
        assert_eq!(CoreError::Other("misc".into()).to_string(), "misc");
    }
}
