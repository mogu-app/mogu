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

#[test]
fn disconnect_markers_do_not_block_or_clear_other_slots() {
    let (_dir, path) = fixture();
    let dir = path.parent().unwrap();
    let marker = |slot| DisconnectMarker::in_directory_for_slot(dir, slot);
    assert_eq!(marker(0).0, dir.join("disconnect.pending"));
    DisconnectMarker::in_directory(dir).begin().unwrap();
    marker(1).begin().unwrap();
    assert!(marker(0).pending().unwrap());
    assert!(!marker(2).pending().unwrap());
    marker(2).begin().unwrap();
    Preferences::default().save_to(&path).unwrap();
    marker(1).finish().unwrap();
    assert!(!marker(1).pending().unwrap());
    assert!(marker(0).pending().unwrap());
    assert!(marker(2).pending().unwrap());
    marker(0).finish().unwrap();
    assert!(marker(2).pending().unwrap());
}

#[test]
fn legacy_preferences_and_filters_survive_slot_registration() {
    let (_dir, path) = fixture();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let legacy = json!({
        "version": 1, "oauth_client_id": "Demo123", "language": "en",
        "accounts": {"old": {"me": {"teams": [], "projects": [], "assignees": []}}},
        "last": ["old", "me"]
    });
    fs::write(&path, legacy.to_string()).unwrap();
    let mut prefs = Preferences::load_from(&path).unwrap();
    assert_eq!(prefs.active_slot, 0);
    assert_eq!(prefs.pending_slot, None);
    assert!(prefs.workspace_slots.is_empty());
    prefs.workspace_slots.insert(0, ("old".into(), "me".into()));
    prefs
        .workspace_slots
        .insert(u64::MAX, ("new".into(), "other".into()));
    prefs.active_slot = u64::MAX;
    prefs.save_to(&path).unwrap();
    let loaded = Preferences::load_from(&path).unwrap();
    assert_eq!(loaded.workspace_slots, prefs.workspace_slots);
    assert_eq!(loaded.active_slot, u64::MAX);
    assert_eq!(loaded.oauth_client_id(), Some("Demo123"));
    assert_eq!(loaded.language, "en");
    assert!(
        loaded
            .filters(&identity("old", "me"))
            .is_some_and(|f| f.is_all())
    );
    assert!(loaded.filters(&identity("new", "other")).is_none());
}

#[test]
fn only_registered_slots_with_valid_id_pairs_can_be_selected() {
    let (_dir, path) = fixture();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut doc = json!({
        "version": 1,
        "workspace_slots": {
            "4": ["ws-4", "user_4"], "7": ["ws-7", "user_7"],
            "0": ["", "user"], "1": ["ws", " "], "2": ["ws", false],
            "3": ["ws", "user", "display name"], "5": ["ws"],
            "6": ["lin_api_fixture", "user"], "8": ["ws", "lin_oauth_fixture"],
            "09": ["ws", "user"], "+4": ["ws", "user"], "-1": ["ws", "user"],
            "18446744073709551616": ["ws", "user"]
        }
    });
    for active in [json!(99), json!(1), json!(-1), json!("7"), Value::Null] {
        doc["active_slot"] = active;
        fs::write(&path, doc.to_string()).unwrap();
        let loaded = Preferences::load_from(&path).unwrap();
        assert_eq!(
            loaded.workspace_slots,
            BTreeMap::from([
                (4, ("ws-4".into(), "user_4".into())),
                (7, ("ws-7".into(), "user_7".into()))
            ])
        );
        assert_eq!(loaded.active_slot, 4);
    }
    doc["workspace_slots"] = json!([["ws", "user"]]);
    doc["active_slot"] = json!(7);
    fs::write(&path, doc.to_string()).unwrap();
    let loaded = Preferences::load_from(&path).unwrap();
    assert!(loaded.workspace_slots.is_empty());
    assert_eq!(loaded.active_slot, 0);
}

#[test]
fn writing_slot_metadata_excludes_invalid_values_and_unregistered_selection() {
    let (_dir, path) = fixture();
    let prefs = Preferences {
        workspace_slots: BTreeMap::from([
            (0, ("ws".into(), "viewer".into())),
            (1, ("display name".into(), "viewer".into())),
            (2, ("ws".into(), "lin_api_fixture".into())),
        ]),
        active_slot: 2,
        ..Preferences::default()
    };
    prefs.save_to(&path).unwrap();
    let doc: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(doc["workspace_slots"], json!({"0": ["ws", "viewer"]}));
    assert_eq!(doc["active_slot"], 0);
}

#[test]
fn pending_consent_only_recovers_an_unregistered_positive_slot() {
    let (_dir, path) = fixture();
    let mut prefs = Preferences {
        workspace_slots: BTreeMap::from([(2, ("ws".into(), "user".into()))]),
        active_slot: 2,
        pending_slot: Some(3),
        ..Preferences::default()
    };
    prefs.save_to(&path).unwrap();
    let loaded = Preferences::load_from(&path).unwrap();
    assert_eq!(loaded.active_slot, 2);
    assert_eq!(loaded.pending_slot, Some(3));
    for slot in [0, 2] {
        prefs.pending_slot = Some(slot);
        prefs.save_to(&path).unwrap();
        let doc: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert!(doc["pending_slot"].is_null());
    }
    for invalid in [
        json!(0),
        json!(2),
        json!(4),
        json!("3"),
        json!(-1),
        json!(false),
    ] {
        let doc = json!({
            "version": 1, "pending_slot": invalid,
            "workspace_slots": { "2": ["ws", "user"], "4": ["corrupt"] }
        });
        fs::write(&path, doc.to_string()).unwrap();
        let loaded = Preferences::load_from(&path).unwrap();
        assert_eq!(loaded.pending_slot, None);
    }
}

#[test]
fn writer_excludes_other_processes_across_slot_switches_and_replacement() {
    let _serial = crate::LOCK_REOPEN_TESTS.lock().unwrap();
    const CHILD: &str = "MOGU_TEST_PREFERENCES_LOCK_DIR";
    if let Some(dir) = std::env::var_os(CHILD) {
        let error = Preferences::acquire_writer_in(Path::new(&dir)).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::WouldBlock);
        return;
    }

    let (_dir, path) = fixture();
    let dir = path.parent().unwrap();
    let writer = Preferences::acquire_writer_in(dir).unwrap();
    let mut prefs = Preferences {
        workspace_slots: BTreeMap::from([
            (0, ("one".into(), "me".into())),
            (1, ("two".into(), "me".into())),
        ]),
        ..Preferences::default()
    };
    prefs.save_to(&path).unwrap();
    prefs.active_slot = 1;
    prefs.save_to(&path).unwrap();
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "preferences::tests::writer_excludes_other_processes_across_slot_switches_and_replacement",
        ])
        .env(CHILD, dir)
        .status()
        .unwrap();
    assert!(child.success());
    drop(writer);
    assert_eq!(fs::metadata(dir.join("preferences.lock")).unwrap().len(), 0);
    let _next_writer = Preferences::acquire_writer_in(dir).unwrap();
    assert_eq!(Preferences::load_from(&path).unwrap().active_slot, 1);
}

#[test]
fn custom_accent_round_trips_without_losing_leading_zeros_or_account_filters() {
    let (_dir, path) = fixture();
    let who = identity("sample", "viewer");
    let mut prefs = Preferences::default();
    prefs.set_filters(&who, Filters::default());
    for value in ["#00abCd", "#000000", "#FFFFFF", "#4263eb", "lavender"] {
        prefs.accent = value.into();
        prefs.save_to(&path).unwrap();
        let expected = if value.starts_with('#') {
            value.to_ascii_uppercase()
        } else {
            value.to_owned()
        };
        let doc: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(doc["accent"], expected);
        let restored = Preferences::load_from(&path).unwrap();
        assert_eq!(restored.accent, expected);
        assert!(restored.filters(&who).unwrap().is_all());
    }
}

#[test]
fn only_full_opaque_hex_values_are_accepted_in_preferences() {
    assert_eq!(parse_accent_hex("#00aBcD"), Some(0xabcd));
    let (_dir, path) = fixture();
    let mut prefs = Preferences::default();
    prefs.save_to(&path).unwrap();
    let mut doc: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    doc["accent"] = json!("#AaBbCc");
    fs::write(&path, doc.to_string()).unwrap();
    assert_eq!(Preferences::load_from(&path).unwrap().accent, "#AABBCC");
    for invalid in [
        "",
        "#123",
        "123456",
        "#+12345",
        "#ff123400",
        "#12345Z",
        "#123한",
        "#001122 ",
    ] {
        assert!(parse_accent_hex(invalid).is_none());
        doc["accent"] = json!(invalid);
        fs::write(&path, doc.to_string()).unwrap();
        assert_eq!(Preferences::load_from(&path).unwrap().accent, ACCENTS[0]);
        prefs.accent = invalid.to_owned();
        prefs.save_to(&path).unwrap();
        let stored: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(stored["accent"], ACCENTS[0]);
    }
}
