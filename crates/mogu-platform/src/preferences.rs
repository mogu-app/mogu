use mogu_core::{Filters, Identity};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

const VERSION: u64 = 1;
const LANGUAGES: &[&str] = &["ko", "en"];
const MODES: &[&str] = &["system", "light", "dark"];
const ACCENTS: &[&str] = &[
    "butter-yellow",
    "tangerine-orange",
    "coral-pink",
    "lime",
    "lavender",
    "monochrome",
];

fn choice<'a>(value: Option<&'a str>, options: &'a [&str]) -> &'a str {
    value.filter(|v| options.contains(v)).unwrap_or(options[0])
}

#[derive(Clone)]
pub struct Preferences {
    oauth_client_id: Option<String>,
    pub language: String,
    pub mode: String,
    pub accent: String,
    // workspace ID -> viewer ID -> selections. Never store display names.
    accounts: BTreeMap<String, BTreeMap<String, Filters>>,
    last: Option<(String, String)>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            oauth_client_id: None,
            language: LANGUAGES[0].into(),
            mode: MODES[0].into(),
            accent: ACCENTS[0].into(),
            accounts: BTreeMap::new(),
            last: None,
        }
    }
}

fn path() -> io::Result<PathBuf> {
    dirs::data_local_dir()
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("Mogu").join("preferences.json"))
        .ok_or_else(|| io::Error::other("Local data directory unavailable"))
}

/// An empty file gates automatic sign-in across interrupted credential removal.
/// Kept separate from the asynchronously replaced preferences snapshot.
pub struct DisconnectMarker(PathBuf);

impl DisconnectMarker {
    pub fn local() -> io::Result<Self> {
        let prefs = path()?;
        Ok(Self::in_directory(
            prefs.parent().ok_or(ErrorKind::InvalidInput)?,
        ))
    }

    pub fn in_directory(dir: &Path) -> Self {
        Self(dir.join("disconnect.pending"))
    }

    pub fn pending(&self) -> io::Result<bool> {
        match self.0.symlink_metadata() {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    pub fn begin(&self) -> io::Result<()> {
        std::fs::create_dir_all(self.0.parent().ok_or(ErrorKind::InvalidInput)?)?;
        match std::fs::File::create_new(&self.0) {
            Ok(_) => Ok(()),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(()),
            Err(e) => Err(e),
        }
    }

    pub fn finish(self) -> io::Result<()> {
        match std::fs::remove_file(self.0) {
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn valid_filters(filters: &Filters) -> bool {
    filters
        .teams
        .iter()
        .chain(&filters.assignees)
        .chain(&filters.projects)
        .all(|id| valid_id(id))
}

impl Preferences {
    /// Keep short IDs from existing installations and accept full hexadecimal IDs.
    /// This checks format only. Never supply credentials in place of a public ID.
    pub fn public_client_id(id: &str) -> bool {
        match id.len() {
            1..=24 => {
                id.bytes().all(|b| b.is_ascii_alphanumeric())
                    && !id.to_ascii_lowercase().contains("secret")
            }
            32 => id.bytes().all(|b| b.is_ascii_hexdigit()),
            _ => false,
        }
    }

    pub fn oauth_client_id(&self) -> Option<&str> {
        self.oauth_client_id.as_deref()
    }

    pub fn set_oauth_client_id(&mut self, id: &str) -> bool {
        if !Self::public_client_id(id) {
            return false;
        }
        self.oauth_client_id = Some(id.to_owned());
        true
    }

    /// Call off the UI thread. Only an absent file means first launch.
    pub fn load() -> io::Result<Self> {
        Self::load_from(&path()?)
    }

    fn load_from(path: &Path) -> io::Result<Self> {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.kind().into()),
        };
        let doc: Value = serde_json::from_slice(&bytes).map_err(|_| ErrorKind::InvalidData)?;
        if doc["version"] != VERSION {
            return Err(ErrorKind::InvalidData.into());
        }
        let mut prefs = Self {
            oauth_client_id: doc["oauth_client_id"]
                .as_str()
                .filter(|id| Self::public_client_id(id))
                .map(str::to_owned),
            language: choice(doc["language"].as_str(), LANGUAGES).into(),
            mode: choice(doc["mode"].as_str(), MODES).into(),
            accent: choice(doc["accent"].as_str(), ACCENTS).into(),
            accounts: BTreeMap::new(),
            last: None,
        };
        let Some(accounts) = doc["accounts"].as_object() else {
            return Ok(prefs);
        };
        for (workspace, viewers) in accounts {
            let Some(viewers) = viewers.as_object().filter(|_| valid_id(workspace)) else {
                continue;
            };
            for (viewer, record) in viewers {
                // Reject the whole selection if any dimension is missing or corrupt.
                if valid_id(viewer)
                    && record.is_object()
                    && let Ok(filters) = Filters::deserialize(record)
                    && valid_filters(&filters)
                {
                    prefs
                        .accounts
                        .entry(workspace.clone())
                        .or_default()
                        .insert(viewer.clone(), filters);
                }
            }
        }
        prefs.last =
            <(String, String)>::deserialize(&doc["last"])
                .ok()
                .filter(|(workspace, viewer)| {
                    prefs
                        .accounts
                        .get(workspace)
                        .is_some_and(|accounts| accounts.contains_key(viewer))
                });
        Ok(prefs)
    }

    /// Serialize calls from the background worker to preserve edit order.
    pub fn save(&self) -> io::Result<()> {
        self.save_to(&path()?)
    }

    fn save_to(&self, path: &Path) -> io::Result<()> {
        let doc = json!({
            "version": VERSION,
            "oauth_client_id": self.oauth_client_id,
            "language": choice(Some(&self.language), LANGUAGES),
            "mode": choice(Some(&self.mode), MODES),
            "accent": choice(Some(&self.accent), ACCENTS),
            "accounts": self.accounts,
            "last": self.last,
        });
        replace(path, |file| file.write_all(doc.to_string().as_bytes()))
            .map_err(|e| e.kind().into())
    }

    /// None starts with the viewer alone. Some(empty) explicitly selects all.
    pub fn filters(&self, who: &Identity) -> Option<Filters> {
        self.accounts
            .get(&who.workspace.id)?
            .get(&who.viewer.id)
            .cloned()
    }

    pub fn set_filters(&mut self, who: &Identity, filters: Filters) {
        if valid_id(&who.workspace.id) && valid_id(&who.viewer.id) && valid_filters(&filters) {
            self.accounts
                .entry(who.workspace.id.clone())
                .or_default()
                .insert(who.viewer.id.clone(), filters);
            self.select_account(who);
        } else {
            self.clear_filters(who);
        }
    }

    /// Remember only which saved filter to erase if the key expires offline.
    pub fn select_account(&mut self, who: &Identity) -> bool {
        let next = self
            .accounts
            .get(&who.workspace.id)
            .filter(|viewers| viewers.contains_key(&who.viewer.id))
            .map(|_| (who.workspace.id.clone(), who.viewer.id.clone()));
        let changed = self.last != next;
        self.last = next;
        changed
    }

    pub fn clear_last_filters(&mut self) {
        if let Some((workspace, viewer)) = self.last.take() {
            self.remove(&workspace, &viewer);
        }
    }

    pub fn clear_filters(&mut self, who: &Identity) {
        self.remove(&who.workspace.id, &who.viewer.id);
    }

    fn remove(&mut self, workspace: &str, viewer: &str) {
        if self
            .last
            .as_ref()
            .is_some_and(|(w, v)| w == workspace && v == viewer)
        {
            self.last = None;
        }
        if let Some(viewers) = self.accounts.get_mut(workspace) {
            viewers.remove(viewer);
            if viewers.is_empty() {
                self.accounts.remove(workspace);
            }
        }
    }
}

fn replace(
    path: &Path,
    write: impl FnOnce(&mut std::fs::File) -> io::Result<()>,
) -> io::Result<()> {
    let dir = path.parent().ok_or(ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(dir)?;
    let mut tmp = NamedTempFile::new_in(dir)?;
    write(tmp.as_file_mut())?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests;
