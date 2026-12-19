use super::*;
use mogu_core::Named;
use std::fs;

fn fixture() -> (tempfile::TempDir, PathBuf) {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.scratch");
    fs::create_dir_all(&scratch).unwrap();
    let dir = tempfile::tempdir_in(scratch).unwrap();
    let path = dir.path().join("Mogu/preferences.json");
    (dir, path)
}

#[test]
fn unfinished_disconnect_survives_preferences_replacement_and_reopening() {
    let (_dir, path) = fixture();
    let marker = || DisconnectMarker::in_directory(path.parent().unwrap());
    assert!(!marker().pending().unwrap());
    marker().begin().unwrap();
    marker().begin().unwrap();
    assert_eq!(fs::metadata(&marker().0).unwrap().len(), 0);
    Preferences::default().save_to(&path).unwrap();
    assert!(marker().pending().unwrap());
    marker().finish().unwrap();
    assert!(!marker().pending().unwrap());
    assert!(path.is_file());
}

fn identity(workspace: &str, viewer: &str) -> Identity {
    let named = |id: &str| Named {
        id: id.into(),
        name: "never persist".into(),
    };
    Identity {
        workspace: named(workspace),
        viewer: named(viewer),
    }
}

#[test]
fn distinguishes_first_launch_from_read_failure_and_corruption() {
    let (_dir, path) = fixture();
    let prefs = Preferences::load_from(&path).unwrap();
    assert_eq!(prefs.language, "ko");
    assert_eq!(prefs.mode, "system");
    assert_eq!(prefs.accent, "butter-yellow");
    assert!(prefs.filters(&identity("ws", "me")).is_none());
    fs::create_dir_all(&path).unwrap();
    assert!(Preferences::load_from(&path).is_err());
    assert!(prefs.save_to(&path).is_err());
    fs::remove_dir(&path).unwrap();
    for bad in ["{", r#"{"version":2}"#, "null"] {
        fs::write(&path, bad).unwrap();
        assert!(
            matches!(Preferences::load_from(&path), Err(e) if e.kind() == ErrorKind::InvalidData)
        );
    }
}

#[test]
fn isolates_accounts_and_removes_only_disconnected_record() {
    let (_dir, path) = fixture();
    let mut prefs = Preferences::default();
    let me = identity("ws", "me");
    let other = identity("ws", "other");
    let elsewhere = identity("elsewhere", "me");
    let selected = Filters {
        teams: ["team-1".into()].into(),
        assignees: ["me".into(), "__unassigned__".into()].into(),
        projects: ["__unassigned__".into()].into(),
    };
    prefs.set_filters(&me, selected.clone());
    assert!(prefs.filters(&other).is_none());
    assert!(prefs.filters(&elsewhere).is_none());
    prefs.set_filters(&other, Filters::default());
    prefs.set_filters(&elsewhere, selected.clone());
    prefs.save_to(&path).unwrap();
    assert!(!fs::read_to_string(&path).unwrap().contains("never persist"));
    let mut loaded = Preferences::load_from(&path).unwrap();
    assert!(loaded.filters(&me) == Some(selected.clone()));
    loaded.clear_filters(&me);
    loaded.save_to(&path).unwrap();
    let loaded = Preferences::load_from(&path).unwrap();
    assert!(loaded.filters(&me).is_none());
    assert!(loaded.filters(&other) == Some(Filters::default()));
    assert!(loaded.filters(&elsewhere) == Some(selected));
}

#[test]
fn remove_only_the_expired_keys_filters_after_a_restart() {
    let (_dir, path) = fixture();
    let mut prefs = Preferences::default();
    let first = identity("one", "me");
    let second = identity("two", "me");
    prefs.set_filters(&first, Filters::default());
    prefs.set_filters(&second, Filters::default());
    assert!(prefs.select_account(&first));
    prefs.save_to(&path).unwrap();
    let mut loaded = Preferences::load_from(&path).unwrap();
    loaded.clear_last_filters();
    assert!(loaded.filters(&first).is_none());
    assert!(loaded.filters(&second).is_some_and(|f| f.is_all()));
}

#[test]
fn recovers_fields_independently_without_broadening_bad_records() {
    let (_dir, path) = fixture();
    let mut prefs = Preferences {
        language: "en".into(),
        mode: "dark".into(),
        accent: "lime".into(),
        ..Preferences::default()
    };
    prefs.set_filters(&identity("ws", "ok"), Filters::default());
    prefs.save_to(&path).unwrap();
    let mut doc: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    doc["accounts"]["ws"]["array"] = json!([[], [], []]);
    doc["accent"] = json!("pink");
    doc["accounts"]["ws"]["missing"] = json!({"teams": [], "projects": []});
    doc["accounts"]["ws"]["invalid"] = json!({"teams": [], "projects": [], "assignees": [" "]});
    doc["accounts"]["ws"]["mixed"] = json!({"teams": [1,"t"], "projects": [], "assignees": []});
    fs::write(&path, doc.to_string()).unwrap();
    let loaded = Preferences::load_from(&path).unwrap();
    assert_eq!(loaded.language, "en");
    assert_eq!(loaded.mode, "dark");
    assert_eq!(loaded.accent, "butter-yellow");
    assert!(loaded.filters(&identity("ws", "ok")) == Some(Filters::default()));
    for viewer in ["missing", "invalid", "mixed", "array"] {
        assert!(loaded.filters(&identity("ws", viewer)).is_none());
    }
    doc["language"] = json!(1);
    doc["mode"] = json!("auto");
    doc["accent"] = json!("lavender");
    fs::write(&path, doc.to_string()).unwrap();
    let loaded = Preferences::load_from(&path).unwrap();
    assert_eq!(loaded.language, "ko");
    assert_eq!(loaded.mode, "system");
    assert_eq!(loaded.accent, "lavender");
}

#[test]
fn failed_write_preserves_previous_contents_and_cleans_up() {
    let (_dir, path) = fixture();
    Preferences::default().save_to(&path).unwrap();
    let old = fs::read(&path).unwrap();
    let result = replace(&path, |file| {
        file.write_all(b"partial")?;
        Err(io::Error::other("simulated failure"))
    });
    assert!(result.is_err());
    assert_eq!(fs::read(&path).unwrap(), old);
    assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
}

#[test]
fn public_client_id_roundtrip_excludes_credentials() {
    let (_dir, path) = fixture();
    let mut prefs = Preferences::default();
    assert!(prefs.set_oauth_client_id("Example123"));
    for invalid in [
        "lin_api_example",
        "lin_oauth_example",
        "clientSecret",
        "https://example.org",
        "0123456789abcdef0123456789abcdef0",
        "0123456789abcdef0123456789abcdeg",
        "0123456789abcdef0123456789abcde",
        "0123456789abcdef012345678",
    ] {
        assert!(!prefs.set_oauth_client_id(invalid));
    }
    prefs.save_to(&path).unwrap();
    assert_eq!(
        Preferences::load_from(&path).unwrap().oauth_client_id(),
        Some("Example123")
    );
    fs::write(
        &path,
        br#"{"version":1,"oauth_client_id":"lin_api_example"}"#,
    )
    .unwrap();
    assert_eq!(
        Preferences::load_from(&path).unwrap().oauth_client_id(),
        None
    );
}

#[test]
fn hexadecimal_client_id_roundtrips_without_truncation() {
    let (_dir, path) = fixture();
    let mut prefs = Preferences::default();
    let id = "0123456789abcdef0123456789ABCDEF";
    assert!(prefs.set_oauth_client_id(id));
    prefs.save_to(&path).unwrap();
    assert_eq!(
        Preferences::load_from(&path).unwrap().oauth_client_id(),
        Some(id)
    );
    for n in 25..32 {
        assert!(!prefs.set_oauth_client_id(&id[..n]));
    }
    assert_eq!(prefs.oauth_client_id(), Some(id));
}
