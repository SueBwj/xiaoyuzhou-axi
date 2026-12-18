use std::process::Command;

fn run(home: &std::path::Path, project: &std::path::Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_xyz-axi"))
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .current_dir(project)
        .output()
        .unwrap()
}

#[test]
fn explicit_hooks_commands_only_change_scratch_configuration() {
    for scope in ["user", "project"] {
        let home = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let inspect = |action: &str| {
            let output = run(
                home.path(),
                project.path(),
                &[
                    "setup", "hooks", action, "--scope", scope, "--format", "json",
                ],
            );
            assert!(output.status.success(), "{output:?}");
            assert!(output.stderr.is_empty());
            serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap()
        };
        assert_eq!(inspect("status")["session_context_available"], false);
        assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
        assert_eq!(std::fs::read_dir(project.path()).unwrap().count(), 0);
        let installed = inspect("install");
        assert_eq!(installed["changed"], true);
        assert_eq!(installed["session_context_available"], true);
        assert_eq!(inspect("install")["changed"], false);
        let root = if scope == "project" {
            project.path()
        } else {
            home.path()
        };
        let plugin = if scope == "project" {
            ".opencode"
        } else {
            ".config/opencode"
        };
        assert!(root.join(plugin).join("plugins/axi-xyz-axi.js").is_file());
        for path in [".claude/settings.json", ".codex/hooks.json"] {
            let config: serde_json::Value =
                serde_json::from_slice(&std::fs::read(root.join(path)).unwrap()).unwrap();
            let entries = config["hooks"]["SessionStart"].as_array().unwrap();
            assert_eq!(entries.len(), 1);
            #[cfg(unix)]
            {
                let command = entries[0]["hooks"][0]["command"].as_str().unwrap();
                let context = Command::new("/bin/sh")
                    .args(["-c", command])
                    .env_clear()
                    .env("HOME", home.path())
                    .current_dir(project.path())
                    .output()
                    .unwrap();
                assert!(context.status.success(), "{context:?}");
                assert_eq!(
                    context.stdout,
                    run(home.path(), project.path(), &["context"]).stdout
                );
            }
        }
        let config = home.path().join(".codex/config.toml");
        std::fs::write(&config, "[features]\nhooks = false\n").unwrap();
        assert_eq!(inspect("status")["session_context_available"], false);
        assert_eq!(inspect("install")["changed"], true);
        assert_eq!(inspect("status")["session_context_available"], true);
        assert_eq!(inspect("uninstall")["changed"], true);
        assert!(!root.join(".codex/hooks.json").exists());
        assert_eq!(inspect("uninstall")["changed"], false);
        assert_eq!(inspect("status")["session_context_available"], false);
        assert!(!root.join(plugin).join("plugins/axi-xyz-axi.js").exists());
        assert!(
            std::fs::read_to_string(config)
                .unwrap()
                .contains("hooks = true")
        );
    }
}

#[test]
fn user_install_respects_custom_home_directories() {
    for explicit in [true, false] {
        let home = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let claude = tempfile::tempdir().unwrap();
        let opencode = tempfile::tempdir().unwrap();
        let xdg = tempfile::tempdir().unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_xyz-axi"));
        command
            .args(["setup", "hooks"])
            .env_clear()
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .env("CLAUDE_CONFIG_DIR", claude.path())
            .env("XDG_CONFIG_HOME", xdg.path())
            .current_dir(project.path());
        if explicit {
            command.env("OPENCODE_CONFIG_DIR", opencode.path());
        }
        let output = command.output().unwrap();
        assert!(output.status.success(), "{output:?}");
        assert!(claude.path().join("settings.json").is_file());
        assert!(!home.path().join(".claude").exists());
        let plugin = "plugins/axi-xyz-axi.js";
        assert_eq!(opencode.path().join(plugin).is_file(), explicit);
        assert_eq!(
            xdg.path().join("opencode").join(plugin).is_file(),
            !explicit
        );
    }
}

#[cfg(unix)]
#[test]
fn project_install_rejects_redirected_configuration_before_writing() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), project.path().join(".opencode")).unwrap();
    let output = run(
        home.path(),
        project.path(),
        &["setup", "hooks", "--scope", "project"],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stdout).contains("INVALID_CONFIG_PATH"));
    assert!(!project.path().join(".claude").exists());
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn existing_managed_entries_are_reported_and_removed_without_user_entries() {
    use serde_json::json;
    use std::fs;
    for mode in ["project", "explicit", "xdg"] {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        let project = root.path().join("project");
        let claude = root.path().join("claude-custom");
        let codex = root.path().join("codex-custom");
        let xdg = root.path().join("xdg");
        let opencode = root.path().join("opencode-custom");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&project).unwrap();
        let scope = if mode == "project" { "project" } else { "user" };
        let claude_file = if mode == "project" {
            project.join(".claude/settings.json")
        } else {
            claude.join("settings.json")
        };
        let codex_file = if mode == "project" {
            project.join(".codex/hooks.json")
        } else {
            codex.join("hooks.json")
        };
        let plugin_dir = match mode {
            "project" => project.join(".opencode/plugins"),
            "explicit" => opencode.join("plugins"),
            _ => xdg.join("opencode/plugins"),
        };
        let plugin = plugin_dir.join("axi-xyz-axi.js");
        let other_plugin = plugin_dir.join("other.js");
        for path in [&claude_file, &codex_file, &plugin] {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
        }
        let command = "if [ \"$(command -v xyz-axi)\" -ef '/first/xyz-axi' ]; then xyz-axi --xyz-axi-ambient-context --xyz-axi-managed-hook; else '/first/xyz-axi' --xyz-axi-ambient-context --xyz-axi-managed-hook; fi # xyz-axi-managed:L2ZpcnN0L3h5ei1heGk=";
        let original = json!({"hooks":{"SessionStart":[{"matcher":"","hooks":[{"type":"command","command":command},{"type":"command","command":"user-hook"}]}]},"other":"preserved"});
        for path in [&claude_file, &codex_file] {
            fs::write(path, serde_json::to_vec(&original).unwrap()).unwrap();
        }
        fs::write(
            &plugin,
            "// xyz-axi managed ambient plugin\nexport default {}\n",
        )
        .unwrap();
        fs::write(&other_plugin, "export default {}\n").unwrap();
        let run = |action: &str| {
            let mut c = Command::new(env!("CARGO_BIN_EXE_xyz-axi"));
            c.args([
                "setup", "hooks", action, "--scope", scope, "--format", "json",
            ])
            .env_clear()
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .env("CLAUDE_CONFIG_DIR", &claude)
            .env("CODEX_HOME", &codex)
            .env("XDG_CONFIG_HOME", &xdg)
            .current_dir(&project);
            if mode == "explicit" {
                c.env("OPENCODE_CONFIG_DIR", &opencode);
            }
            c.output().unwrap()
        };
        let status = run("status");
        assert!(status.status.success());
        let value: serde_json::Value = serde_json::from_slice(&status.stdout).unwrap();
        for name in ["claude_installed", "codex_installed", "opencode_installed"] {
            assert_eq!(value[name], true, "{mode} {name}");
        }
        assert_eq!(value["session_context_available"], false);
        assert!(run("uninstall").status.success());
        for path in [&claude_file, &codex_file] {
            let value: serde_json::Value =
                serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            assert_eq!(value["other"], "preserved");
            assert_eq!(
                value["hooks"]["SessionStart"][0]["hooks"],
                json!([{"type":"command","command":"user-hook"}])
            );
        }
        assert!(!plugin.exists());
        assert_eq!(
            fs::read_to_string(&other_plugin).unwrap(),
            "export default {}\n"
        );
    }
}

#[test]
fn summary_is_scoped_revocable_and_only_runs_once_at_startup() {
    use std::io::Write;
    use std::process::Stdio;
    for scope in ["project", "user"] {
        let home = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let setup = |args: &[&str]| {
            let mut command = vec!["setup", "hooks"];
            command.extend(args);
            command.extend(["--scope", scope, "--format", "json"]);
            let out = run(home.path(), project.path(), &command);
            assert!(out.status.success(), "{out:?}");
            serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
        };
        assert_eq!(setup(&["--mode", "summary"])["mode"], "summary");
        assert_eq!(setup(&["install", "--mode", "summary"])["changed"], false);
        assert_eq!(setup(&["status"])["session_context_available"], true);
        let invoke = |cwd: &std::path::Path, source: &str, id: &str| {
            let mut child = Command::new(env!("CARGO_BIN_EXE_xyz-axi"))
                .env_clear()
                .env("HOME", home.path())
                .env("USERPROFILE", home.path())
                .env("LOCALAPPDATA", home.path())
                .current_dir(cwd)
                .args([
                    "--xyz-axi-ambient-context",
                    "--xyz-axi-managed-hook",
                    &format!("--summary-{scope}"),
                    "--format",
                    "json",
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let input = serde_json::json!({"session_id":id,"source":source,"hook_event_name":"SessionStart","transcript_path":"never-read"});
            child
                .stdin
                .take()
                .unwrap()
                .write_all(input.to_string().as_bytes())
                .unwrap();
            let out = child.wait_with_output().unwrap();
            assert!(out.status.success());
            serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()["summary"].clone()
        };
        let fallback = serde_json::json!({"status":"unavailable"});
        let call = |source, id| invoke(project.path(), source, id);
        assert_eq!(call("resume", "one"), fallback);
        assert_eq!(call("startup", ""), fallback);
        if scope == "project" {
            assert_eq!(invoke(home.path(), "startup", "one"), fallback);
        }
        assert_eq!(
            call("startup", "one"),
            serde_json::json!({"authenticated":false,"help":["xyz-axi auth login"]})
        );
        assert_eq!(call("startup", "one"), fallback);
        let config = home.path().join(".codex/config.toml");
        std::fs::write(config, "[features]\nhooks = false\n").unwrap();
        assert_eq!(call("startup", "two"), fallback);
        assert_eq!(setup(&["--mode", "offline"])["mode"], "offline");
        assert_eq!(call("startup", "three"), fallback);
        setup(&["--mode", "summary"]);
        setup(&["uninstall"]);
        assert_eq!(call("startup", "four"), fallback);
    }
}
