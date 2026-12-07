#[cfg(test)]
use std::collections::HashMap;
#[cfg(test)]
use std::sync::Mutex;

pub const KEYRING_SERVICE: &str = "io.github.shen-zhihao.RelayNest";

pub trait CredentialStore: Send + Sync {
    fn get(&self, reference: &str) -> Result<Option<String>, String>;
    fn put(&self, reference: &str, value: &str) -> Result<(), String>;
    fn delete(&self, reference: &str) -> Result<(), String>;
}

/// macOS Keychain, Windows Credential Manager and Linux Secret Service.
pub struct SystemCredentialStore;

impl CredentialStore for SystemCredentialStore {
    fn get(&self, reference: &str) -> Result<Option<String>, String> {
        let entry = keyring::Entry::new(KEYRING_SERVICE, reference)
            .map_err(|_| "无法访问系统凭据库，请检查续流的钥匙串权限。".to_string())?;
        match entry.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err("无法读取系统凭据，请检查钥匙串访问权限。".into()),
        }
    }

    fn put(&self, reference: &str, value: &str) -> Result<(), String> {
        let entry = keyring::Entry::new(KEYRING_SERVICE, reference)
            .map_err(|_| "无法访问系统凭据库，请检查续流的钥匙串权限。".to_string())?;
        entry
            .set_password(value)
            .map_err(|_| "无法保存到系统凭据库。".to_string())
    }

    fn delete(&self, reference: &str) -> Result<(), String> {
        let entry = keyring::Entry::new(KEYRING_SERVICE, reference)
            .map_err(|_| "无法访问系统凭据库，请检查续流的钥匙串权限。".to_string())?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err("无法从系统凭据库删除凭据。".into()),
        }
    }
}

#[cfg(test)]
#[derive(Default)]
pub struct MemoryCredentialStore {
    values: Mutex<HashMap<String, String>>,
}

#[cfg(test)]
impl MemoryCredentialStore {
    pub fn new(entries: impl IntoIterator<Item = (String, String)>) -> Self {
        Self {
            values: Mutex::new(entries.into_iter().collect()),
        }
    }
}

#[cfg(test)]
impl CredentialStore for MemoryCredentialStore {
    fn get(&self, reference: &str) -> Result<Option<String>, String> {
        Ok(self
            .values
            .lock()
            .map_err(|_| "无法读取凭据存储。".to_string())?
            .get(reference)
            .cloned())
    }

    fn put(&self, reference: &str, value: &str) -> Result<(), String> {
        self.values
            .lock()
            .map_err(|_| "无法写入凭据存储。".to_string())?
            .insert(reference.to_string(), value.to_string());
        Ok(())
    }

    fn delete(&self, reference: &str) -> Result<(), String> {
        self.values
            .lock()
            .map_err(|_| "无法删除凭据存储。".to_string())?
            .remove(reference);
        Ok(())
    }
}

/// A store that refuses access, for tests that exercise actionable errors.
#[cfg(test)]
pub struct DeniedCredentialStore;

#[cfg(test)]
impl CredentialStore for DeniedCredentialStore {
    fn get(&self, _: &str) -> Result<Option<String>, String> {
        Err("无法访问系统凭据库，请在钥匙串中允许续流后重试。".into())
    }

    fn put(&self, _: &str, _: &str) -> Result<(), String> {
        Err("无法访问系统凭据库，请在钥匙串中允许续流后重试。".into())
    }

    fn delete(&self, _: &str) -> Result<(), String> {
        Err("无法访问系统凭据库，请在钥匙串中允许续流后重试。".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_round_trips_and_removes_values() {
        let store = MemoryCredentialStore::default();
        assert_eq!(store.get("provider/openai").unwrap(), None);
        store.put("provider/openai", "secret").unwrap();
        assert_eq!(
            store.get("provider/openai").unwrap().as_deref(),
            Some("secret")
        );
        store.delete("provider/openai").unwrap();
        assert_eq!(store.get("provider/openai").unwrap(), None);
        store.delete("provider/openai").unwrap();
    }

    #[test]
    fn denied_store_reports_an_actionable_error() {
        let store = DeniedCredentialStore;
        assert!(store.get("provider/openai").unwrap_err().contains("钥匙串"));
        assert!(store.put("provider/openai", "x").is_err());
        assert!(store.delete("provider/openai").is_err());
    }
}
