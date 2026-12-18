//! One machine-local entry. This identifier must not overlap a browser login.
use gpui_kit::AsyncApp;
use zeroize::Zeroizing;

pub type Key = Zeroizing<String>;
const ACCOUNT: &str = "personal-key";
const TARGET: &str = "app.mogu.linear.personal-key.v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageError {
    Read,
    Save,
    Delete,
}

pub trait Vault {
    async fn read(&self) -> Result<Option<Key>, StorageError>;
    async fn save(&self, key: &Key) -> Result<(), StorageError>;
    async fn erase(&self) -> Result<(), StorageError>;
}

pub struct SystemVault<'a> {
    app: &'a AsyncApp,
    target: &'a str,
}

impl<'a> SystemVault<'a> {
    pub fn new(app: &'a AsyncApp) -> Self {
        Self {
            app,
            target: TARGET,
        }
    }
}

pub fn parse_key(text: &str) -> Option<Key> {
    let key = text.trim();
    (!key.is_empty() && key.bytes().all(|byte| byte.is_ascii_graphic()))
        .then(|| Zeroizing::new(key.to_owned()))
}

fn decode((account, bytes): (String, Vec<u8>)) -> Result<Key, StorageError> {
    let secret = Zeroizing::new(bytes);
    if account != ACCOUNT {
        return Err(StorageError::Read);
    }
    std::str::from_utf8(&secret)
        .ok()
        .and_then(parse_key)
        .ok_or(StorageError::Read)
}

impl Vault for SystemVault<'_> {
    async fn read(&self) -> Result<Option<Key>, StorageError> {
        self.app
            .update(|cx| cx.read_credentials(self.target))
            .await
            .map_err(|_| StorageError::Read)?
            .map(decode)
            .transpose()
    }

    async fn save(&self, key: &Key) -> Result<(), StorageError> {
        self.app
            .update(|cx| cx.write_credentials(self.target, ACCOUNT, key.as_bytes()))
            .await
            .map_err(|_| StorageError::Save)
    }

    async fn erase(&self) -> Result<(), StorageError> {
        // A missing item is an error on Windows. In all cases check that the
        // store can actually confirm removal before reporting success.
        let _ = self
            .app
            .update(|cx| cx.delete_credentials(self.target))
            .await;
        match self.read().await {
            Ok(None) => Ok(()),
            _ => Err(StorageError::Delete),
        }
    }
}

/// Used by the debug CI launcher only. No real user entry is opened.
#[cfg(debug_assertions)]
pub async fn probe(app: &AsyncApp) -> bool {
    let Ok(now) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) else {
        return false;
    };
    let target = format!("app.mogu.test.{}.{}", std::process::id(), now.as_nanos());
    let temporary = SystemVault {
        app,
        target: &target,
    };
    if !matches!(temporary.read().await, Ok(None)) {
        return false;
    }
    let sample = Zeroizing::new(String::from("synthetic-credential"));
    let passed = temporary.save(&sample).await.is_ok()
        && matches!(temporary.read().await, Ok(Some(value)) if value == sample);
    temporary.erase().await.is_ok() && passed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discard_foreign_and_invalid_entries_without_echoing_their_contents() {
        assert!(decode(("other".into(), b"sample".to_vec())).is_err());
        assert!(decode((ACCOUNT.into(), vec![0xff])).is_err());
        assert!(decode((ACCOUNT.into(), vec![])).is_err());
        assert!(parse_key("a\r\nb").is_none());
        assert!(parse_key("a b").is_none());
        assert!(parse_key("  \t\n").is_none());
        let key = decode((ACCOUNT.into(), b"  synthetic-credential\n".to_vec())).unwrap();
        assert!(key.as_str() == "synthetic-credential");
    }
}
