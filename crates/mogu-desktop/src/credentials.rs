//! One machine-local entry. This identifier must not overlap a browser login.
use futures::FutureExt;
use gpui_kit::{App, AsyncApp, Task};
use zeroize::Zeroizing;

pub type Key = Zeroizing<String>;
const ACCOUNT: &str = "personal-key";
#[cfg(not(test))]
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
}

pub struct SystemVault<'a> {
    app: &'a AsyncApp,
    target: &'a str,
}

#[cfg(not(test))]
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
}

// Dispatch before the click handler returns. Closing the last window must
// not cancel the OS operation or require another UI turn to start it.
fn finish_on_quit<T: 'static>(cx: &App, task: Task<T>) -> impl Future<Output = ()> + use<T> {
    let done = task.map(|_| ()).shared();
    let shutdown = done.clone();
    cx.on_app_quit(move |_| shutdown.clone()).detach();
    done
}

fn remove(cx: &App, target: &str) -> Task<Result<(), StorageError>> {
    let pending = finish_on_quit(cx, cx.delete_credentials(target));
    let target = target.to_owned();
    cx.spawn(async move |app| {
        pending.await;
        // Windows reports a missing entry as an error. Require a successful
        // read-back confirming absence before leaving the disconnect screen.
        let vault = SystemVault {
            app,
            target: &target,
        };
        match vault.read().await {
            Ok(None) => Ok(()),
            _ => Err(StorageError::Delete),
        }
    })
}

#[cfg(not(test))]
pub fn remove_key(cx: &App) -> Task<Result<(), StorageError>> {
    remove(cx, TARGET)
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
    app.update(|cx| remove(cx, &target)).await.is_ok() && passed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui_kit::test]
    fn shutdown_keeps_an_already_requested_removal_alive(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::AppContext;
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };
        let completed = Arc::new(AtomicBool::new(false));
        let result = completed.clone();
        cx.update(|cx| {
            let pending = cx.background_spawn(async move {
                result.store(true, Ordering::SeqCst);
            });
            drop(finish_on_quit(cx, pending));
        });
        cx.quit();
        assert!(completed.load(Ordering::SeqCst));
    }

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
