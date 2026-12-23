//! Adapters binding `moeplay-core` port traits to concrete OS/Tauri services.

use moeplay_core::ports::{CoreError, ProgressSinkPort, SecretStorePort};
use serde_json::Value;
use tauri::Emitter;

/// OS keyring implementation of [`SecretStorePort`].
///
/// Android default-store initialization remains in
/// [`crate::secret_store::SecretStore::new`]. Error strings intentionally omit
/// keyring internals, service names, account names, and secret material.
#[derive(Debug, Default, Clone, Copy)]
pub struct KeyringSecretStoreAdapter;

impl KeyringSecretStoreAdapter {
    pub fn new() -> Self {
        Self
    }
}

impl SecretStorePort for KeyringSecretStoreAdapter {
    fn get_secret(&self, service: &str, account: &str) -> Result<Option<String>, CoreError> {
        let entry = keyring::Entry::new(service, account)
            .map_err(|_| CoreError::Secret("credential store operation failed".into()))?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(keyring::Error::NoDefaultStore | keyring::Error::NoStorageAccess(_)) => {
                Err(CoreError::Secret("credential store is unavailable".into()))
            }
            Err(_) => Err(CoreError::Secret(
                "credential store operation failed".into(),
            )),
        }
    }

    fn set_secret(&self, service: &str, account: &str, secret: &str) -> Result<(), CoreError> {
        let entry = keyring::Entry::new(service, account)
            .map_err(|_| CoreError::Secret("credential store operation failed".into()))?;
        entry.set_password(secret).map_err(|error| match error {
            keyring::Error::NoDefaultStore | keyring::Error::NoStorageAccess(_) => {
                CoreError::Secret("credential store is unavailable".into())
            }
            _ => CoreError::Secret("credential store operation failed".into()),
        })
    }
}

/// Tauri [`tauri::AppHandle`] implementation of [`ProgressSinkPort`].
#[derive(Clone)]
pub struct TauriAppEventSink {
    app: tauri::AppHandle,
}

impl TauriAppEventSink {
    pub fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

impl ProgressSinkPort for TauriAppEventSink {
    fn emit_event(&self, topic: &str, payload: Value) {
        let _ = self.app.emit(topic, payload);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_secret_port<T: SecretStorePort>() {}
    fn assert_progress_port<T: ProgressSinkPort>() {}

    #[test]
    fn adapters_implement_core_ports() {
        assert_secret_port::<KeyringSecretStoreAdapter>();
        assert_progress_port::<TauriAppEventSink>();
    }
}
