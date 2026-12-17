use std::process::{Command, Output};

fn cli(args: &[&str]) -> Output {
    let home = tempfile::tempdir().unwrap();
    Command::new(env!("CARGO_BIN_EXE_xyz-axi"))
        .current_dir(home.path())
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("CODEX_HOME", home.path().join(".codex"))
        .env("CLAUDE_CONFIG_DIR", home.path().join(".claude"))
        .env("OPENCODE_CONFIG_DIR", home.path().join(".opencode"))
        .args(args)
        .output()
        .expect("run xyz-axi")
}

#[test]
fn version_aliases() {
    for flag in ["-v", "-V", "--version"] {
        let output = cli(&[flag]);
        assert!(output.status.success());
        assert_eq!(
            output.stdout,
            concat!(env!("CARGO_PKG_VERSION"), "\n").as_bytes()
        );
        assert!(output.stderr.is_empty());
    }
}

#[test]
fn unknown_flag_is_recoverable_in_json() {
    let output = cli(&["auth", "--oops", "--format", "json"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stderr.is_empty());
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["code"], "VALIDATION_ERROR");
    assert!(value["error"].as_str().unwrap().contains("--oops"));
    assert!(value["help"].as_str().unwrap().contains("--format"));
}

#[test]
fn login_requires_a_terminal() {
    let output = cli(&["auth", "login", "--format", "json"]);
    assert_eq!(output.status.code(), Some(1));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["code"], "TTY_REQUIRED");
    assert!(
        value["help"]
            .as_str()
            .unwrap()
            .contains("xyz-axi auth login")
    );
}

#[test]
fn offline_login_reports_invocation_scope() {
    let output = cli(&["auth", "login", "--offline", "--format", "json"]);
    assert!(output.status.success());
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["mode"], "offline");
    assert_eq!(value["scope"], "invocation");
    assert_eq!(value["status"], "session_established");
}

#[cfg(unix)]
#[test]
fn closed_stdout_is_success() {
    use std::os::fd::FromRawFd;
    use std::process::Stdio;
    let mut fds = [0; 2];
    assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
    let reader = unsafe { std::fs::File::from_raw_fd(fds[0]) };
    let writer = unsafe { std::fs::File::from_raw_fd(fds[1]) };
    drop(reader);
    let status = Command::new(env!("CARGO_BIN_EXE_xyz-axi"))
        .arg("--help")
        .stdout(Stdio::from(writer))
        .status()
        .unwrap();
    assert!(status.success());
}

#[cfg(unix)]
#[test]
fn non_utf8_argument_is_structured_error() {
    use std::os::unix::ffi::OsStringExt;
    let output = Command::new(env!("CARGO_BIN_EXE_xyz-axi"))
        .arg(std::ffi::OsString::from_vec(vec![0xff]))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("VALIDATION_ERROR"));
    assert!(stdout.contains("xyz-axi --help"));
}

#[test]
fn duplicate_format_is_rejected_in_toon() {
    let output = cli(&["--format", "json", "--format", "toon"]);
    assert_eq!(output.status.code(), Some(2));
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("code: VALIDATION_ERROR"));
    assert!(text.contains("--format may be specified only once"));
}

#[test]
fn unknown_flag_after_valid_login_flag_is_named() {
    let output = cli(&[
        "auth",
        "login",
        "--replace",
        "--surprise",
        "--format",
        "json",
    ]);
    assert_eq!(output.status.code(), Some(2));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["error"], "Unknown or unsupported argument: --surprise");
    assert!(json["help"].as_str().unwrap().contains("--replace"));
}

#[test]
fn authentication_errors_do_not_echo_secret_values() {
    for args in [
        vec![
            "auth",
            "login",
            "--access-token=secret-token",
            "--format",
            "json",
        ],
        vec!["auth", "status", "secret-token", "--format", "json"],
    ] {
        let output = cli(&args);
        assert_eq!(output.status.code(), Some(2));
        assert!(
            !String::from_utf8(output.stdout)
                .unwrap()
                .contains("secret-token")
        );
    }
}

#[test]
fn version_and_invalid_combinations_are_consistent() {
    for flag in ["--version", "-v", "-V"] {
        let output = cli(&[flag, "--format", "json"]);
        assert_eq!(
            output.stdout,
            concat!(env!("CARGO_PKG_VERSION"), "\n").as_bytes()
        );
        assert!(output.status.success());
    }
    for args in [
        vec!["auth"],
        vec!["auth", "login", "--offline", "--replace"],
        vec!["--help", "--wrong"],
    ] {
        let output = cli(&args);
        assert_eq!(output.status.code(), Some(2));
        let text = String::from_utf8(output.stdout).unwrap();
        if args.contains(&"--wrong") {
            assert!(text.contains("--wrong"));
        }
    }
}

#[test]
fn extra_argument_after_version_is_named() {
    for flag in ["--version", "-v", "-V"] {
        let output = cli(&[flag, "--wrong", "--format", "json"]);
        assert_eq!(output.status.code(), Some(2));
        let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(json["error"], "Unknown or unsupported argument: --wrong");
    }
}

#[test]
fn scoped_help_and_unknown_flags_are_handled_before_any_operation() {
    for command in [
        "auth login --offline",
        "auth status",
        "auth logout",
        "inbox list --limit 10",
        "recommendations list --kind hot",
        "history list --input absent.json",
        "history recent",
        "history summary --max-pages 1",
        "stats --fields total_played_seconds",
        "queue list",
        "queue add example",
        "queue remove example",
        "progress set example --seconds 100",
        "episode view example",
        "episode comments example --order time",
        "transcript view --input absent.json",
        "transcript search test --eid example",
        "transcript export --input absent.json --output absent.md",
        "context",
        "setup hooks install --scope project",
        "setup hooks status",
        "setup hooks uninstall",
    ] {
        let mut args: Vec<_> = command.split_whitespace().collect();
        args.extend(["--format", "json", "--help"]);
        let result = cli(&args);
        assert!(result.status.success(), "{args:?}: {result:?}");
        let help: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
        assert!(help["examples"].as_array().unwrap().len() >= 2, "{args:?}");
        assert!(result.stderr.is_empty());
        args.pop();
        for flag in ["--oops", "--oops=private", "-x"] {
            args.push(flag);
            let result = cli(&args);
            assert_eq!(result.status.code(), Some(2), "{args:?}");
            let error: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
            assert!(
                error["error"]
                    .as_str()
                    .unwrap()
                    .contains(flag.split('=').next().unwrap()),
                "{error}"
            );
            assert!(!error.to_string().contains("private"));
            assert!(
                error["help"].as_str().unwrap().contains("--format"),
                "{error}"
            );
            assert!(result.stderr.is_empty());
            args.pop();
        }
    }
}

#[test]
fn snapshot_hints_keep_scope_and_explain_partial_results() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap().join("my history.json");
    std::fs::write(&path, r#"{"schemaVersion":"1.0.0","exportedAt":"2026-01-02T00:00:00Z","records":{"playHistory":[{"eid":"first"},{"eid":"second"}],"episodeProgress":[]}}"#).unwrap();
    let file = path.to_str().unwrap();
    let result = cli(&[
        "history", "list", "--limit", "1", "--input", file, "--fields", "eid", "--format", "json",
    ]);
    assert_eq!(result.status.code(), Some(1));
    let page: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(page["code"], "INCOMPLETE_HISTORY");
    assert_eq!(page["rows"][0]["eid"], "first");
    assert_eq!(
        page["more_argv"],
        serde_json::json!([
            "xyz-axi", "history", "list", "--input", file, "--limit", "2", "--fields", "eid",
            "--format", "json"
        ])
    );
}
