//! GitHub's release list includes our alphas. Match the complete filename:
//! the updater's stock GitHubSource also matches .dmg.sha256 and .dmg.minisig.
use gpui_updater::{
    Asset, EngineConfig, Error, InstallOptions, MsiUi, Release, Result, UpdateSource, Verification,
    Version, VersionBinding,
};
use serde::Deserialize;
use std::time::Duration;

const API: &str = "https://api.github.com/repos/mogu-app/mogu/releases?per_page=100";
const RELEASES: &str = "https://github.com/mogu-app/mogu/releases";
const MAX_INSTALLER_BYTES: u64 = 256 * 1024 * 1024;

pub(super) struct MoguSource {
    current: Version,
    suffix: &'static str,
}

pub(super) fn configured() -> Option<(MoguSource, EngineConfig)> {
    let suffix = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "macos-arm64.dmg",
        ("windows", "x86_64") => "windows-x64.msi",
        _ => return None,
    };
    let config = policy(option_env!("MOGU_UPDATE_PUBLIC_KEY")?)?;
    let source = MoguSource {
        current: config.current_version.clone(),
        suffix,
    };
    Some((source, config))
}

fn policy(key: &str) -> Option<EngineConfig> {
    // One base64 minisign public key (42 bytes starting with "Ed").
    // Signature validation itself is always done by the updater.
    if key.len() != 56
        || !matches!(key.as_bytes(), [b'R', b'W', b'Q'..=b'T', ..])
        || !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/'))
    {
        return None;
    }
    Some(
        EngineConfig::new(Version::parse(env!("CARGO_PKG_VERSION")).ok()?)
            .minisign_public_key(key)
            .verification(Verification::Strict)
            .version_binding(VersionBinding::Required)
            .max_download_size(MAX_INSTALLER_BYTES)
            // Mogu installs per machine, so permit Windows Installer prompts.
            .install_options(InstallOptions::new().msi_ui(MsiUi::Basic)),
    )
}

impl UpdateSource for MoguSource {
    // gpui-updater calls this on a background executor, outside the Linear client.
    fn fetch_latest(&self) -> Result<Release> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(true)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(20)))
            .user_agent("Mogu")
            .build()
            .into();
        let mut response = agent
            .get(API)
            .header("accept", "application/vnd.github+json")
            .header("x-github-api-version", "2022-11-28")
            .call()
            .map_err(|_| Error::Http("release list".into()))?;
        if response.status().as_u16() != 200 {
            return Err(Error::Http("release list".into()));
        }
        let bytes = response
            .body_mut()
            .with_config()
            .limit(8 * 1024 * 1024)
            .read_to_vec()
            .map_err(|_| Error::Http("release body".into()))?;
        let builds =
            serde_json::from_slice(&bytes).map_err(|_| Error::Parse("release list".into()))?;
        self.select(builds)
    }
}

#[derive(Deserialize)]
struct Build {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Upload>,
}

#[derive(Deserialize)]
struct Upload {
    name: String,
    browser_download_url: String,
    size: u64,
    state: String,
    digest: Option<String>,
}

fn alpha(version: &Version) -> bool {
    version.major == 0 && version.minor == 0
}

impl MoguSource {
    fn select(&self, builds: Vec<Build>) -> Result<Release> {
        let (version, build) = builds
            .into_iter()
            .filter(|build| !build.draft)
            .filter_map(|build| {
                let version = Version::parse(build.tag_name.strip_prefix('v')?).ok()?;
                if !version.pre.is_empty()
                    || !version.build.is_empty()
                    || (!alpha(&self.current) && (build.prerelease || alpha(&version)))
                {
                    return None;
                }
                Some((version, build))
            })
            .max_by(|(a, _), (b, _)| a.cmp(b))
            .ok_or_else(|| Error::Parse("no matching Mogu release".into()))?;

        // Only validate the highest eligible version. Do not silently fall
        // back to an older installer if an upload is incomplete.
        let name = format!("Mogu-{version}-{}", self.suffix);
        let installer = build.asset(&name, MAX_INSTALLER_BYTES)?;
        let asset = Asset::new(&name, &installer.browser_download_url, installer.size);
        let release = Release::new(version, asset)
            .with_release_url(format!("{RELEASES}/tag/{}", build.tag_name));
        if release.version <= self.current {
            // Existing v0.0.4 and earlier packages have no .minisig.
            return Ok(release);
        }

        let signature = build
            .asset(&format!("{name}.minisig"), 16 * 1024)
            .map_err(|_| Error::VerificationRequired("installer signature".into()))?;
        let checksum = installer
            .digest
            .as_deref()
            .and_then(|value| value.strip_prefix("sha256:"))
            .filter(|hex| hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or_else(|| Error::VerificationRequired("installer digest".into()))?;
        Ok(release
            .with_sha256(checksum)
            .with_minisign_signature_url(&signature.browser_download_url))
    }
}

impl Build {
    fn asset(&self, name: &str, limit: u64) -> Result<&Upload> {
        let mut matches = self.assets.iter().filter(|asset| asset.name == name);
        matches
            .next()
            .filter(|asset| {
                matches.next().is_none()
                    && asset.state == "uploaded"
                    && (1..=limit).contains(&asset.size)
                    && asset.browser_download_url
                        == format!("{RELEASES}/download/{}/{name}", self.tag_name)
            })
            .ok_or_else(|| Error::Parse("missing or invalid Mogu asset".into()))
    }
}

#[cfg(test)]
mod tests;
