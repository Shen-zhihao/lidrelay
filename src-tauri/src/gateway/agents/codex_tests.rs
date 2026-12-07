use super::codex::{preview_profile, preview_profile_removal};
use std::fs;
use toml_edit::DocumentMut;

const BASE_URL: &str = "http://127.0.0.1:48445/v1";
const ALIAS: &str = "test/fixture";

#[test]
fn cli_profile_can_be_installed_and_removed_without_touching_main_files() {
    let directory = tempfile::tempdir().unwrap();
    let home = directory.path();
    let config = b"model = 'existing-model'\n";
    let auth = b"{\"session\":\"test-fixture\"}\n";
    fs::write(home.join("config.toml"), config).unwrap();
    fs::write(home.join("auth.json"), auth).unwrap();
    let change = preview_profile(home, BASE_URL, ALIAS).unwrap();
    assert_eq!(change.preview.path, home.join("relaynest.config.toml"));
    assert!(!change.preview.path.exists());
    change.apply().unwrap();
    let path = home.join("relaynest.config.toml");
    let profile: DocumentMut = fs::read_to_string(&path).unwrap().parse().unwrap();
    assert_eq!(profile["model"].as_str(), Some(ALIAS));
    let provider = &profile["model_providers"]["relaynest"];
    assert_eq!(provider["base_url"].as_str(), Some(BASE_URL));
    assert_eq!(
        provider["env_key"].as_str(),
        Some("RELAYNEST_GATEWAY_TOKEN")
    );
    assert_eq!(provider["wire_api"].as_str(), Some("responses"));
    preview_profile(home, BASE_URL, ALIAS)
        .unwrap()
        .apply()
        .unwrap();
    preview_profile_removal(home).unwrap().apply().unwrap();
    assert!(!path.exists());
    assert_eq!(fs::read(home.join("config.toml")).unwrap(), config);
    assert_eq!(fs::read(home.join("auth.json")).unwrap(), auth);
}

#[test]
fn an_unmanaged_or_edited_profile_is_never_overwritten_or_removed() {
    let directory = tempfile::tempdir().unwrap();
    let home = directory.path();
    let path = home.join("relaynest.config.toml");
    let preview = preview_profile(home, BASE_URL, ALIAS).unwrap();
    fs::write(&path, "model = 'user-edited'\n").unwrap();
    assert!(preview.apply().is_err());
    assert!(preview_profile_removal(home).is_err());
    assert!(preview_profile(home, BASE_URL, ALIAS).is_err());
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "model = 'user-edited'\n"
    );
}

#[test]
fn legacy_inline_profile_config_reports_a_conflict() {
    let directory = tempfile::tempdir().unwrap();
    let home = directory.path();
    fs::write(
        home.join("config.toml"),
        "[profiles.relaynest]\nmodel = 'old'\n",
    )
    .unwrap();
    assert!(preview_profile(home, BASE_URL, ALIAS).is_err());
    assert!(!home.join("relaynest.config.toml").exists());
}

#[test]
fn applying_a_profile_reports_a_write_failure_and_creates_no_file() {
    let directory = tempfile::tempdir().unwrap();
    let home = directory.path().join("home");
    let preview = preview_profile(&home, BASE_URL, ALIAS).unwrap();
    fs::write(&home, "cannot be a directory").unwrap();
    assert!(preview.apply().is_err());
    assert_eq!(fs::read_to_string(&home).unwrap(), "cannot be a directory");
}

#[test]
fn desktop_recovery_only_restores_fields_it_still_owns() {
    use super::codex::{preview_desktop, preview_desktop_removal};
    let directory = tempfile::tempdir().unwrap();
    let home = directory.path();
    let path = home.join("config.toml");
    fs::write(&path, "# original settings\nmodel = 'original-model'\nmodel_provider = 'original-provider'\napproval_policy = 'on-request'\n").unwrap();
    preview_desktop(home, BASE_URL, ALIAS)
        .unwrap()
        .apply()
        .unwrap();
    let text = fs::read_to_string(&path)
        .unwrap()
        .replace("model = \"test/fixture\"", "model = 'changed-by-user'");
    fs::write(&path, text).unwrap();
    let removal = preview_desktop_removal(home).unwrap();
    assert!(
        removal
            .preview
            .fields
            .iter()
            .any(|field| field.contains("保留"))
    );
    removal.apply().unwrap();
    let remaining = fs::read_to_string(&path).unwrap();
    assert!(remaining.contains("# original settings"));
    let parsed: DocumentMut = remaining.parse().unwrap();
    assert_eq!(parsed["model"].as_str(), Some("changed-by-user"));
    assert_eq!(parsed["model_provider"].as_str(), Some("original-provider"));
    assert_eq!(parsed["approval_policy"].as_str(), Some("on-request"));
    assert!(!parsed.contains_key("model_providers"));
}
