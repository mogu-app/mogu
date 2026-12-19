//! Validate both identity and storage before allowing the calendar to load.
use super::credentials::{Key, StorageError, Vault};
use mogu_core::LoadError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    OAuth(mogu_oauth::Error),
    Credentials(StorageError),
    Linear(LoadError),
}

impl From<StorageError> for Failure {
    fn from(error: StorageError) -> Self {
        Self::Credentials(error)
    }
}

pub async fn connect<T, V: Vault>(
    vault: &V,
    entered: Option<Key>,
    identify: impl AsyncFnOnce(Key) -> Result<T, LoadError>,
) -> Result<Option<T>, Failure> {
    let persist = entered.is_some();
    let key = match entered {
        Some(key) => key,
        None => match vault.read().await? {
            Some(saved) => saved,
            None => return Ok(None),
        },
    };
    let verified = identify(key.clone()).await.map_err(Failure::Linear)?;
    if persist {
        vault.save(&key).await?;
    }
    Ok(Some(verified))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credentials::parse_key;
    use futures::executor::block_on;
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    struct FakeVault {
        item: RefCell<Option<Key>>,
        fail: Cell<Option<StorageError>>,
        writes: Cell<usize>,
    }

    impl FakeVault {
        fn require(&self, action: StorageError) -> Result<(), StorageError> {
            if self.fail.get() == Some(action) {
                return Err(action);
            }
            Ok(())
        }
    }

    impl Vault for FakeVault {
        async fn read(&self) -> Result<Option<Key>, StorageError> {
            self.require(StorageError::Read)?;
            Ok(self.item.borrow().clone())
        }

        async fn save(&self, key: &Key) -> Result<(), StorageError> {
            self.require(StorageError::Save)?;
            self.item.replace(Some(key.clone()));
            self.writes.set(self.writes.get() + 1);
            Ok(())
        }
    }
    impl FakeVault {
        async fn erase(&self) -> Result<(), StorageError> {
            self.require(StorageError::Delete)?;
            self.item.replace(None);
            Ok(())
        }
    }

    async fn verify(key: Key) -> Result<u32, LoadError> {
        if key.as_str() == "synthetic" {
            Ok(42)
        } else {
            Err(LoadError::Unauthorized)
        }
    }

    #[test]
    fn only_save_after_verification_and_reuse_until_disconnect() {
        block_on(async {
            let vault = FakeVault::default();
            assert_eq!(connect(&vault, None, verify).await, Ok(None));
            assert_eq!(
                connect(&vault, parse_key("rejected"), verify).await,
                Err(Failure::Linear(LoadError::Unauthorized))
            );
            assert_eq!(vault.writes.get(), 0);
            assert_eq!(
                connect(&vault, parse_key("synthetic"), verify).await,
                Ok(Some(42))
            );
            assert_eq!(connect(&vault, None, verify).await, Ok(Some(42)));
            assert_eq!(vault.writes.get(), 1);
            vault.erase().await.unwrap();
            assert_eq!(connect(&vault, None, verify).await, Ok(None));
        });
    }

    #[test]
    fn failures_neither_expose_a_session_nor_change_the_saved_entry() {
        block_on(async {
            let vault = FakeVault::default();
            vault.fail.set(Some(StorageError::Read));
            assert_eq!(
                connect(&vault, None, verify).await,
                Err(Failure::Credentials(StorageError::Read))
            );
            vault.fail.set(Some(StorageError::Save));
            assert_eq!(
                connect(&vault, parse_key("synthetic"), verify).await,
                Err(Failure::Credentials(StorageError::Save))
            );
            assert!(vault.item.borrow().is_none());
            vault.fail.set(Some(StorageError::Delete));
            connect(&vault, parse_key("synthetic"), verify)
                .await
                .unwrap();
            assert_eq!(vault.erase().await, Err(StorageError::Delete));
            assert_eq!(
                connect(&vault, None, async |_| Err::<u32, _>(LoadError::Network)).await,
                Err(Failure::Linear(LoadError::Network))
            );
            assert_eq!(connect(&vault, None, verify).await, Ok(Some(42)));
        });
    }
}
