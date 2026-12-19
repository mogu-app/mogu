//! Blocking OS adapters. Use from a worker and share one Session across clients.
#[cfg(not(windows))]
use keyring::{Entry, Error::NoEntry};
#[cfg(windows)]
use keyring_core::{Entry, Error::NoEntry, api::CredentialStoreApi};
use mogu_oauth::{Error, Result, SecureStore, Session};
use std::{fs::File, sync::Arc};
use zeroize::Zeroizing;

/// Holds the credential lease until the last session reference is dropped.
pub fn open_oauth(client_id: &str) -> Result<Arc<Session>> {
    open_oauth_slot(client_id, 0)
}

/// Each slot owns one credential and its own process-wide lease.
/// Slot zero continues to address existing installations without migration.
pub fn open_oauth_slot(client_id: &str, slot: u64) -> Result<Arc<Session>> {
    if !(1..=8192).contains(&client_id.len()) || !client_id.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(Error::ClientId);
    }
    Session::open(client_id, native_store(slot)?).map(Arc::new)
}

/// Explicit recovery after a failed open. For live sessions use Session::disconnect.
pub fn remove_oauth() -> Result<()> {
    remove_oauth_slot(0)
}

/// Recover just the requested slot. An open session still holds its lease.
pub fn remove_oauth_slot(slot: u64) -> Result<()> {
    native_store(slot)?.delete()
}

pub fn open_authorization(url: &str) -> Result<()> {
    launch(url, |target| open::that(target))
}

fn launch(url: &str, open: impl FnOnce(&str) -> std::io::Result<()>) -> Result<()> {
    // Check the literal origin and path before any URL normalization.
    let query = url
        .strip_prefix("https://linear.app/oauth/authorize?")
        .ok_or(Error::InvalidResponse)?;
    if query.is_empty()
        || !query
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~*%+=&".contains(&b))
    {
        return Err(Error::InvalidResponse);
    }
    open(url).map_err(|_| Error::Network)
}

struct Store {
    entry: Entry,
    _lease: File,
}

#[cfg(any(target_os = "macos", windows, test))]
fn lease(dir: &std::path::Path, slot: u64) -> Result<File> {
    std::fs::create_dir_all(dir).map_err(|_| Error::Storage)?;
    let path = match slot {
        0 => dir.join("linear-oauth.lock"),
        _ => dir.join(format!("linear-oauth-{slot}.lock")),
    };
    // Never unlink the file. Recreating it could give a concurrent owner a
    // distinct inode while the first session is still rotating credentials.
    let file = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
        .map_err(|_| Error::Storage)?;
    file.try_lock().map_err(|_| Error::Storage)?;
    Ok(file)
}

#[cfg(any(target_os = "macos", windows, test))]
fn credential_account(slot: u64) -> String {
    let base = if cfg!(windows) {
        "session-local"
    } else {
        "session"
    };
    match slot {
        0 => base.to_owned(),
        _ => format!("{base}-{slot}"),
    }
}

#[cfg(target_os = "macos")]
fn native_entry(slot: u64) -> Result<Entry> {
    let credential = keyring::macos::MacCredential::new_with_target(
        None,
        "dev.f1v3.mogu.linear.oauth",
        &credential_account(slot),
    )
    .map_err(|_| Error::Storage)?;
    Ok(Entry::new_with_credential(Box::new(credential)))
}

#[cfg(windows)]
fn native_entry(slot: u64) -> Result<Entry> {
    // The lease only covers this device. Never open the former roaming
    // target, even if the same user profile supplies it on another machine.
    let options = std::collections::HashMap::from([("persistence", "Local")]);
    windows_native_keyring_store::Store::new()
        .and_then(|store| {
            store.build(
                "dev.f1v3.mogu.linear.oauth",
                &credential_account(slot),
                Some(&options),
            )
        })
        .map_err(|_| Error::Storage)
}

#[cfg(any(target_os = "macos", windows))]
fn native_store(slot: u64) -> Result<Store> {
    let dir = dirs::data_local_dir().ok_or(Error::Storage)?.join("Mogu");
    let lease = lease(&dir, slot)?;
    Ok(Store {
        entry: native_entry(slot)?,
        _lease: lease,
    })
}

#[cfg(not(any(target_os = "macos", windows)))]
fn native_store(_slot: u64) -> Result<Store> {
    Err(Error::Storage)
}

impl SecureStore for Store {
    fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>> {
        match self.entry.get_secret() {
            Ok(bytes) => Ok(Some(Zeroizing::new(bytes))),
            Err(NoEntry) => Ok(None),
            Err(_) => Err(Error::Storage),
        }
    }

    fn replace(&self, bytes: &[u8]) -> Result<()> {
        // A single binary item on both platforms. Do not split a rotating
        // token pair across entries or erase the old item before replacement.
        if bytes.is_empty() || (cfg!(windows) && bytes.len() > 5 * 512) {
            return Err(Error::Storage);
        }
        self.entry.set_secret(bytes).map_err(|_| Error::Storage)
    }

    fn delete(&self) -> Result<()> {
        match self.entry.delete_credential() {
            Err(NoEntry) => Ok(()),
            // The macOS backend discards the item's deletion status.
            Ok(()) if self.load()?.is_none() => Ok(()),
            _ => Err(Error::Storage),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn mock(dir: &Path, slot: u64) -> Result<Store> {
        Ok(Store {
            #[cfg(windows)]
            entry: keyring_core::mock::Store::new()
                .unwrap()
                .build("fixture", &credential_account(slot), None)
                .unwrap(),
            #[cfg(not(windows))]
            entry: Entry::new_with_credential(Box::<keyring::mock::MockCredential>::default()),
            _lease: lease(dir, slot)?,
        })
    }

    #[test]
    fn corrupt_entry_requires_explicit_removal() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(mock(dir.path(), 0).unwrap());
        store.replace(b"invalid").unwrap();
        struct Shared(Arc<Store>);
        impl SecureStore for Shared {
            fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>> {
                self.0.load()
            }
            fn replace(&self, bytes: &[u8]) -> Result<()> {
                self.0.replace(bytes)
            }
            fn delete(&self) -> Result<()> {
                self.0.delete()
            }
        }
        assert!(matches!(
            Session::open("client", Shared(store.clone())),
            Err(Error::Storage)
        ));
        assert!(store.load().unwrap().is_some());
        assert_eq!(store.replace(&[]), Err(Error::Storage));
        #[cfg(windows)]
        assert_eq!(store.replace(&[1; 2561]), Err(Error::Storage));
        assert!(store.load().unwrap().is_some());
        store.delete().unwrap();
        store.delete().unwrap();
        assert!(store.load().unwrap().is_none());
    }

    #[test]
    fn session_excludes_reopen_and_recovery_even_after_disconnect() {
        let _serial = crate::LOCK_REOPEN_TESTS.lock().unwrap();
        const CHILD: &str = "MOGU_TEST_OAUTH_LOCK_DIR";
        if let Some(path) = std::env::var_os(CHILD) {
            assert!(matches!(lease(Path::new(&path), 0), Err(Error::Storage)));
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let session = Session::open("client", mock(dir.path(), 0).unwrap()).unwrap();
        assert!(matches!(mock(dir.path(), 0), Err(Error::Storage)));
        session.disconnect().unwrap();
        assert!(matches!(mock(dir.path(), 0), Err(Error::Storage)));
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "oauth::tests::session_excludes_reopen_and_recovery_even_after_disconnect",
            ])
            .env(CHILD, dir.path())
            .status()
            .unwrap();
        assert!(child.success());
        drop(session);
        mock(dir.path(), 0).unwrap().delete().unwrap();
        assert_eq!(
            std::fs::metadata(dir.path().join("linear-oauth.lock"))
                .unwrap()
                .len(),
            0
        );
    }

    #[test]
    fn each_slot_exclusively_leases_a_distinct_credential() {
        let _serial = crate::LOCK_REOPEN_TESTS.lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let open = |slot| mock(dir.path(), slot);
        let legacy = open(0).unwrap();
        let first = open(1).unwrap();
        let second = open(2).unwrap();
        let base = if cfg!(windows) {
            "session-local"
        } else {
            "session"
        };
        assert_eq!(credential_account(0), base);
        assert_eq!(credential_account(1), format!("{base}-1"));
        assert_ne!(credential_account(2), credential_account(1));
        assert_ne!(credential_account(u64::MAX), credential_account(0));
        for slot in 0..=2 {
            assert!(matches!(open(slot), Err(Error::Storage)));
        }
        legacy.replace(b"legacy").unwrap();
        first.replace(b"first").unwrap();
        second.replace(b"second").unwrap();
        first.replace(b"rotated").unwrap();
        first.delete().unwrap();
        assert!(first.load().unwrap().is_none());
        assert_eq!(legacy.load().unwrap().unwrap().as_slice(), b"legacy");
        assert_eq!(second.load().unwrap().unwrap().as_slice(), b"second");
        drop(first);
        assert!(open(1).is_ok());
        assert!(matches!(open(0), Err(Error::Storage)));
        assert!(matches!(open(2), Err(Error::Storage)));
    }

    #[test]
    fn launch_only_the_authorization_endpoint() {
        for url in [
            "http://linear.app/oauth/authorize?x",
            "https://linear.app@other.example/oauth/authorize?x",
            "https://linear.app/other/../oauth/authorize?x",
            "https://linear.app/oauth/authorize?x#fragment",
            "https://linear.app/oauth/authorize?x\n",
        ] {
            assert_eq!(launch(url, |_| panic!()), Err(Error::InvalidResponse));
        }
        let url = "https://linear.app/oauth/authorize?client_id=test&scope=read%2Cissues%3Acreate";
        launch(url, |target| {
            assert_eq!(target, url);
            Ok(())
        })
        .unwrap();
    }
}
