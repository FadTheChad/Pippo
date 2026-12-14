//! API keys in the OS credential store, one entry per provider id.

use crate::error::{AppError, AppResult};
use keyring_core::Entry;

#[derive(Clone)]
pub struct Secrets {
    service: String,
    #[cfg(test)]
    test_store: Option<std::sync::Arc<keyring_core::CredentialStore>>,
}

impl Secrets {
    pub async fn blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Secrets) -> AppResult<T> + Send + 'static,
    ) -> AppResult<T> {
        let store = self.clone();
        tokio::task::spawn_blocking(move || work(&store))
            .await
            .map_err(|e| AppError::Keychain(e.to_string()))?
    }
    /// Called once, during Tauri setup, before any IPC commands are registered.
    pub fn keychain(service: &str) -> AppResult<Self> {
        #[cfg(windows)]
        let store = windows_native_keyring_store::Store::new();
        #[cfg(target_os = "macos")]
        let store = apple_native_keyring_store::keychain::Store::new();
        #[cfg(all(unix, not(target_os = "macos")))]
        let store = zbus_secret_service_keyring_store::Store::new();
        keyring_core::set_default_store(store.map_err(keychain_error)?);
        Ok(Self {
            service: service.into(),
            #[cfg(test)]
            test_store: None,
        })
    }

    #[cfg(test)]
    pub fn memory() -> Self {
        Self {
            service: "pippo-test".into(),
            test_store: Some(keyring_core::mock::Store::new().unwrap()),
        }
    }

    fn entry(&self, account: &str) -> AppResult<Entry> {
        #[cfg(test)]
        if let Some(store) = &self.test_store {
            return Entry::new_in_store(store, &self.service, account).map_err(keychain_error);
        }
        Entry::new(&self.service, account).map_err(keychain_error)
    }

    pub fn get(&self, account: &str) -> AppResult<Option<String>> {
        match self.entry(account)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(e) => Err(keychain_error(e)),
        }
    }

    pub fn set(&self, account: &str, secret: &str) -> AppResult<()> {
        self.entry(account)?
            .set_password(secret)
            .map_err(keychain_error)
    }

    pub fn delete(&self, account: &str) -> AppResult<()> {
        match self.entry(account)?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(e) => Err(keychain_error(e)),
        }
    }
}

fn keychain_error(err: keyring_core::Error) -> AppError {
    AppError::Keychain(err.to_string())
}
