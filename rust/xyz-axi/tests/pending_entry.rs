use std::process::Command;

fn run(args: &[&str]) -> std::process::Output {
    let home = tempfile::tempdir().unwrap();
    Command::new(env!("CARGO_BIN_EXE_xyz-axi"))
        .args(args)
        .env_clear()
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .output()
        .unwrap()
}

#[test]
fn approved_write_commands_validate_before_the_client_is_available() {
    for args in [
        vec!["queue", "add", "-episode"],
        vec!["progress", "set", "episode123", "--seconds", "-1"],
        vec!["progress", "set", "episode123", "--seconds", "1", "extra"],
    ] {
        let mut args = args;
        args.extend(["--format", "json"]);
        let output = run(&args);
        assert_eq!(output.status.code(), Some(2));
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(value["code"], "VALIDATION_ERROR");
        assert!(output.stderr.is_empty());
    }
    for (args, usage) in [
        (vec!["queue", "add", "--help"], "xyz-axi queue add <eid>"),
        (vec!["queue", "remove", "-h"], "xyz-axi queue remove <eid>"),
        (
            vec!["progress", "set", "--help"],
            "xyz-axi progress set <eid> --seconds <N>",
        ),
    ] {
        let mut args = args;
        args.extend(["--format", "json"]);
        let output = run(&args);
        assert_eq!(output.status.code(), Some(0));
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(value["usage"].as_str().unwrap().starts_with(usage));
    }
}

#[test]
fn session_hook_only_returns_offline_tool_context() {
    for args in [
        vec!["--xyz-axi-ambient-context"],
        vec!["--xyz-axi-ambient-context", "--xyz-axi-managed-hook"],
    ] {
        let output = run(&args);
        assert_eq!(output.status.code(), Some(0));
        let context = String::from_utf8(output.stdout).unwrap();
        assert!(context.contains(concat!("xyz-axi ", env!("CARGO_PKG_VERSION"))));
        assert!(context.contains("xyz-axi --help"));
        assert!(context.len() < 320);
        assert_eq!(context.as_bytes(), run(&["context"]).stdout);
        for key in [
            "authenticated",
            "recent_history",
            "queue_count",
            "total_played",
            "guidance",
        ] {
            assert!(!context.contains(key));
        }
        assert!(output.stderr.is_empty());
    }
    let output = run(&["--xyz-axi-ambient-context", "auth", "status"]);
    assert_eq!(output.status.code(), Some(2));
}
