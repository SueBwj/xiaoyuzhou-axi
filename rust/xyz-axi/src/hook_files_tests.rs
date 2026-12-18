use crate::{
    hook_files,
    hooks::{self, Action},
};
use serde_json::Value;
use std::fs;

#[test]
fn scratch_configs_install_repair_and_uninstall_idempotently() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let paths = hooks::config_paths(home.path(), project.path(), true, None, None, None, None);
    fs::create_dir_all(paths[0].parent().unwrap()).unwrap();
    fs::write(&paths[0], "{\"model\":\"test-model\"}\n").unwrap();
    let result = hook_files::execute(Action::Install, &paths, "/first/xyz-axi").unwrap();
    assert_eq!(result["changed"], true);
    assert_eq!(result["claude_installed"], true);
    let settings: Value = serde_json::from_str(&fs::read_to_string(&paths[0]).unwrap()).unwrap();
    assert_eq!(settings["model"], "test-model");
    assert!(
        fs::read_to_string(&paths[2])
            .unwrap()
            .contains("hooks = true")
    );
    assert_eq!(
        hook_files::execute(Action::Install, &paths, "/first/xyz-axi").unwrap()["changed"],
        false
    );
    assert_eq!(
        hook_files::execute(Action::Status, &paths, "/second/xyz-axi").unwrap()["path_drift"],
        true
    );
    assert_eq!(
        hook_files::execute(Action::Install, &paths, "/second/xyz-axi").unwrap()["changed"],
        true
    );
    assert_eq!(
        hook_files::execute(Action::Status, &paths, "/second/xyz-axi").unwrap()["path_drift"],
        false
    );
    assert!(
        fs::read_to_string(&paths[3])
            .unwrap()
            .contains("/second/xyz-axi")
    );
    assert_eq!(
        hook_files::execute(Action::Uninstall, &paths, "invalid\0executable").unwrap()["changed"],
        true
    );
    assert!(!paths[3].exists());
    assert!(
        fs::read_to_string(&paths[2])
            .unwrap()
            .contains("hooks = true")
    );
    assert_eq!(
        hook_files::execute(Action::Uninstall, &paths, "/second/xyz-axi").unwrap()["changed"],
        false
    );
}

#[test]
fn invalid_scratch_config_is_not_overwritten_or_partially_installed() {
    let home = tempfile::tempdir().unwrap();
    let paths = hooks::config_paths(home.path(), home.path(), false, None, None, None, None);
    fs::create_dir_all(paths[0].parent().unwrap()).unwrap();
    fs::write(&paths[0], "not-json").unwrap();
    assert_eq!(
        hook_files::execute(Action::Install, &paths, "xyz-axi")
            .unwrap_err()
            .code,
        "INVALID_CONFIG"
    );
    assert_eq!(fs::read_to_string(&paths[0]).unwrap(), "not-json");
    assert!(!paths[1].exists());
}

#[test]
fn user_scope_respects_custom_client_config_directories() {
    let home = tempfile::tempdir().unwrap();
    let claude = tempfile::tempdir().unwrap();
    let codex = tempfile::tempdir().unwrap();
    let paths = hooks::config_paths(
        home.path(),
        home.path(),
        false,
        Some(claude.path()),
        Some(codex.path()),
        None,
        None,
    );
    hook_files::execute(Action::Install, &paths, "xyz-axi").unwrap();
    assert!(claude.path().join("settings.json").is_file());
    assert!(codex.path().join("hooks.json").is_file());
    assert!(codex.path().join("config.toml").is_file());
    assert!(!home.path().join(".codex/hooks.json").exists());
}

#[test]
fn inline_codex_features_support_install_status_and_uninstall() {
    let home = tempfile::tempdir().unwrap();
    let paths = hooks::config_paths(home.path(), home.path(), false, None, None, None, None);
    fs::create_dir_all(paths[2].parent().unwrap()).unwrap();
    fs::write(&paths[2], "features = { other = true, hooks = false }\n").unwrap();
    hook_files::execute(Action::Install, &paths, "xyz-axi").unwrap();
    let config = fs::read_to_string(&paths[2]).unwrap();
    let doc = config.parse::<toml_edit::DocumentMut>().unwrap();
    assert_eq!(doc["features"]["other"].as_bool(), Some(true));
    assert_eq!(doc["features"]["hooks"].as_bool(), Some(true));
    assert_eq!(
        hook_files::execute(Action::Status, &paths, "xyz-axi").unwrap()["codex_feature_enabled"],
        true
    );
    hook_files::execute(Action::Uninstall, &paths, "xyz-axi").unwrap();
    assert_eq!(fs::read_to_string(&paths[2]).unwrap(), config);
}

#[test]
fn oversized_hook_update_leaves_all_hosts_unchanged() {
    let home = tempfile::tempdir().unwrap();
    let paths = hooks::config_paths(home.path(), home.path(), false, None, None, None, None);
    fs::create_dir_all(paths[1].parent().unwrap()).unwrap();
    let original = serde_json::json!({"note":"a".repeat(1024 * 1024 - 32)}).to_string();
    fs::write(&paths[1], &original).unwrap();
    let failure = hook_files::execute(Action::Install, &paths, "/example/xyz-axi").unwrap_err();
    assert_eq!(failure.code, "INVALID_CONFIG");
    assert!(!paths[0].exists());
    assert_eq!(fs::read_to_string(&paths[1]).unwrap(), original);
    assert!(!paths[2].exists());
    assert!(!paths[3].exists());
}

#[test]
fn uninstall_preserves_unmanaged_codex_files_and_extra_settings() {
    let home = tempfile::tempdir().unwrap();
    let paths = hooks::config_paths(home.path(), home.path(), false, None, None, None, None);
    fs::create_dir_all(paths[1].parent().unwrap()).unwrap();
    let empty = r#"{"hooks":{"SessionStart":[]}}"#;
    fs::write(&paths[1], empty).unwrap();
    hook_files::execute(Action::Uninstall, &paths, "").unwrap();
    assert_eq!(fs::read_to_string(&paths[1]).unwrap(), empty);

    for content in [
        r#"{"hooks":{"SessionStart":[], "Stop":[]}}"#,
        r#"{"hooks":{"SessionStart":[]},"other":true}"#,
    ] {
        fs::write(&paths[1], content).unwrap();
        hook_files::execute(Action::Install, &paths, "/example/xyz-axi").unwrap();
        hook_files::execute(Action::Uninstall, &paths, "").unwrap();
        let actual: Value = serde_json::from_slice(&fs::read(&paths[1]).unwrap()).unwrap();
        assert_eq!(actual, serde_json::from_str::<Value>(content).unwrap());
    }
}
