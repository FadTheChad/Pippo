//! API keys in the OS keychain, one entry per provider id.

use crate::error::{AppError, AppResult};

pub trait SecretStore: Send + Sync {
    fn get(&self, account: &str) -> AppResult<Option<String>>;
    fn set(&self, account: &str, secret: &str) -> AppResult<()>;
    /// Removing a missing entry succeeds.
    fn delete(&self, account: &str) -> AppResult<()>;
}

/// Managed as Tauri state so tests can swap in [`Secrets::memory`].
pub struct Secrets(Box<dyn SecretStore>);

impl std::ops::Deref for Secrets {
    type Target = dyn SecretStore;

    fn deref(&self) -> &Self::Target {
        self.0.as_ref()
    }
}

impl Secrets {
    pub fn keychain(service: &str) -> Self {
        Self(Box::new(Keychain {
            service: service.to_owned(),
        }))
    }

    #[cfg(test)]
    pub fn memory() -> Self {
        Self(Box::new(Memory::default()))
    }
}

struct Keychain {
    service: String,
}

impl Keychain {
    fn entry(&self, account: &str) -> AppResult<keyring::Entry> {
        keyring::Entry::new(&self.service, account).map_err(keychain_error)
    }
}

impl SecretStore for Keychain {
    fn get(&self, account: &str) -> AppResult<Option<String>> {
        match self.entry(account)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(keychain_error(e)),
        }
    }

    fn set(&self, account: &str, secret: &str) -> AppResult<()> {
        self.entry(account)?
            .set_password(secret)
            .map_err(keychain_error)
    }

    fn delete(&self, account: &str) -> AppResult<()> {
        match self.entry(account)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(keychain_error(e)),
        }
    }
}

// The frontend matches error kinds exhaustively, so keychain failures reuse
// `Database`: like the database, the keychain is where settings persist.
fn keychain_error(err: keyring::Error) -> AppError {
    AppError::Database(format!("could not access the system keychain: {err}"))
}

#[cfg(test)]
#[derive(Default)]
struct Memory(std::sync::Mutex<std::collections::HashMap<String, String>>);

#[cfg(test)]
impl SecretStore for Memory {
    fn get(&self, account: &str) -> AppResult<Option<String>> {
        Ok(self.0.lock().unwrap().get(account).cloned())
    }

    fn set(&self, account: &str, secret: &str) -> AppResult<()> {
        self.0
            .lock()
            .unwrap()
            .insert(account.to_owned(), secret.to_owned());
        Ok(())
    }

    fn delete(&self, account: &str) -> AppResult<()> {
        self.0.lock().unwrap().remove(account);
        Ok(())
    }
}
