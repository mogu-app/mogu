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
    pub language: String,
    pub mode: String,
    pub accent: String,
    // workspace ID -> viewer ID -> selections. Never store display names.
    accounts: BTreeMap<String, BTreeMap<String, Filters>>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            language: LANGUAGES[0].into(),
            mode: MODES[0].into(),
            accent: ACCENTS[0].into(),
            accounts: BTreeMap::new(),
        }
    }
}

fn path() -> io::Result<PathBuf> {
    dirs::data_local_dir()
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("Mogu").join("preferences.json"))
        .ok_or_else(|| io::Error::other("Local data directory unavailable"))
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
            language: choice(doc["language"].as_str(), LANGUAGES).into(),
            mode: choice(doc["mode"].as_str(), MODES).into(),
            accent: choice(doc["accent"].as_str(), ACCENTS).into(),
            accounts: BTreeMap::new(),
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
        Ok(prefs)
    }

    /// Serialize calls from the background worker to preserve edit order.
    pub fn save(&self) -> io::Result<()> {
        self.save_to(&path()?)
    }

    fn save_to(&self, path: &Path) -> io::Result<()> {
        let doc = json!({
            "version": VERSION,
            "language": choice(Some(&self.language), LANGUAGES),
            "mode": choice(Some(&self.mode), MODES),
            "accent": choice(Some(&self.accent), ACCENTS),
            "accounts": self.accounts,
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
        } else {
            self.clear_filters(who);
        }
    }

    pub fn clear_filters(&mut self, who: &Identity) {
        if let Some(viewers) = self.accounts.get_mut(&who.workspace.id) {
            viewers.remove(&who.viewer.id);
            if viewers.is_empty() {
                self.accounts.remove(&who.workspace.id);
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
