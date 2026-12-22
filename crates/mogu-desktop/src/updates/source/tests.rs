use super::*;
use gpui_updater::{BundleVersion, CodeSigning, ErrorKind, UpdateEngine};

const DMG: &str = "macos-arm64.dmg";
const MSI: &str = "windows-x64.msi";

fn source(major: u64, minor: u64, patch: u64, suffix: &'static str) -> MoguSource {
    MoguSource {
        current: Version::new(major, minor, patch),
        suffix,
    }
}

fn build(version: &str) -> Build {
    let tag = format!("v{version}");
    let mut assets = Vec::new();
    for suffix in [DMG, MSI] {
        // Exact matching must work even when sidecars are listed first.
        for ext in [".sha256", ".minisig", ""] {
            let name = format!("Mogu-{version}-{suffix}{ext}");
            assets.push(Upload {
                browser_download_url: format!("{RELEASES}/download/{tag}/{name}"),
                name,
                size: 128,
                state: "uploaded".into(),
                digest: Some(format!("sha256:{}", "12".repeat(32))),
            });
        }
    }
    Build {
        tag_name: tag,
        draft: false,
        prerelease: true,
        assets,
    }
}

#[test]
fn selects_highest_numeric_version_and_pins_target_urls() {
    for suffix in [MSI, DMG] {
        let mut draft = build("0.0.11");
        draft.draft = true;
        let release = source(0, 0, 4, suffix)
            .select(vec![
                draft,
                build("0.0.4"),
                build("0.0.10"),
                build("0.0.9"),
                build("1.0.0-beta"),
                build("1.0.1+ci"),
                build("bad"),
            ])
            .unwrap();
        let expected = format!("Mogu-0.0.10-{suffix}");
        assert_eq!(release.version, Version::new(0, 0, 10));
        assert_eq!(release.asset.name, expected);
        assert_eq!(
            release.asset.url,
            format!("{RELEASES}/download/v0.0.10/{expected}")
        );
        assert_eq!(
            release.signature_url,
            Some(format!("{}.minisig", release.asset.url))
        );
        assert_eq!(release.sha256, Some("12".repeat(32)));
    }
}

#[test]
fn non_alpha_never_follows_prereleases() {
    let mut stable = build("1.0.1");
    stable.prerelease = false;
    let release = source(1, 0, 0, MSI)
        .select(vec![build("2.0.0"), stable])
        .unwrap();
    assert_eq!(release.version, Version::new(1, 0, 1));
    let mut mislabeled = build("0.0.9");
    mislabeled.prerelease = false;
    assert!(source(0, 1, 0, DMG).select(vec![mislabeled]).is_err());
}

#[test]
fn missing_or_invalid_verification_inputs_do_not_fall_back() {
    let source = source(0, 0, 4, MSI);
    for digest in [
        None,
        Some("sha1:bogus".into()),
        Some("sha256:00".into()),
        Some(format!("sha256:{}", "z".repeat(64))),
    ] {
        let mut invalid = build("0.0.7");
        invalid.assets[5].digest = digest;
        let err = source.select(vec![invalid, build("0.0.6")]).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::Verification);
    }
    let mut invalid = build("0.0.7");
    invalid.assets[4].browser_download_url.push_str("?other");
    let err = source.select(vec![invalid]).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Verification);
}

#[test]
fn mismatched_payloads_do_not_reach_downloader() {
    let source = source(0, 0, 4, DMG);
    for change in [
        |a: &mut Upload| a.name = "Mogu-0.0.5-macos-x64.dmg".into(),
        |a: &mut Upload| a.state = "starter".into(),
        |a: &mut Upload| a.size = 0,
        |a: &mut Upload| a.size = MAX_INSTALLER_BYTES + 1,
        |a: &mut Upload| {
            a.browser_download_url = a.browser_download_url.replace("v0.0.5", "v0.0.4")
        },
        |a: &mut Upload| {
            a.browser_download_url = a.browser_download_url.replace("github.com", "example.org")
        },
    ] {
        let mut invalid = build("0.0.5");
        change(&mut invalid.assets[2]);
        assert!(source.select(vec![invalid]).is_err());
    }
    let mut duplicate = build("0.0.5");
    duplicate.assets.append(&mut build("0.0.5").assets);
    assert!(source.select(vec![duplicate]).is_err());
}

#[test]
fn only_supported_targets_with_a_pinned_key_are_enabled() {
    let key = option_env!("MOGU_UPDATE_PUBLIC_KEY").and_then(policy);
    let target = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Some(DMG),
        ("windows", "x86_64") => Some(MSI),
        _ => None,
    };
    assert_eq!(
        configured().map(|(source, _)| source.suffix),
        target.filter(|_| key.is_some())
    );
}

struct Fixture(Release);
impl UpdateSource for Fixture {
    fn fetch_latest(&self) -> Result<Release> {
        Ok(self.0.clone())
    }
}

#[test]
fn engine_rejects_unsigned_upgrades_but_reports_old_builds_as_current() {
    assert!(policy("").is_none());
    assert!(policy("untrusted comment: key").is_none());
    let mut config = policy(&format!("RWQ{}", "A".repeat(53))).unwrap();
    config.current_version = Version::new(0, 0, 4);
    assert_eq!(config.verification, Verification::Strict);
    assert_eq!(config.version_binding, VersionBinding::Required);
    assert_eq!(config.code_signing, CodeSigning::MatchInstalled);
    assert_eq!(config.bundle_version, BundleVersion::MustMatch);
    assert_eq!(config.install_options.msi_ui, MsiUi::Basic);
    let mut unsigned = build("0.0.4");
    unsigned.assets.remove(1);
    let current = source(0, 0, 4, DMG);
    let mut release = current.select(vec![unsigned]).unwrap();
    let engine = UpdateEngine::new(Fixture(release.clone()), config.clone());
    assert!(engine.check().unwrap().is_none());
    release.version = Version::new(0, 0, 5);
    release.sha256 = Some("00".repeat(32));
    let engine = UpdateEngine::new(Fixture(release), config);
    assert_eq!(engine.check().unwrap_err().kind(), ErrorKind::Verification);
}
