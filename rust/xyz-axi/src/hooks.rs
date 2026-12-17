use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const AMBIENT_FLAG: &str = "--xyz-axi-ambient-context --xyz-axi-managed-hook";

const USER_FLAG: &str = "--xyz-axi-ambient-context --xyz-axi-managed-hook --summary-user";
const PROJECT_FLAG: &str = "--xyz-axi-ambient-context --xyz-axi-managed-hook --summary-project";

#[derive(Clone, Copy)]
pub enum Action {
    Install,
    Status,
    Uninstall,
}

fn managed_hook(hook: &Value) -> bool {
    if hook.get("type").and_then(Value::as_str) != Some("command") {
        return false;
    }
    let Some(command) = hook.get("command").and_then(Value::as_str) else {
        return false;
    };
    let (marker, interpreter) = if let Some((interpreter, encoded)) =
        command.split_once(" -NoProfile -NonInteractive -EncodedCommand ")
    {
        let Ok(bytes) = STANDARD.decode(encoded) else {
            return false;
        };
        if bytes.len() % 2 != 0 {
            return false;
        }
        let words: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(u16::from_le_bytes)
            .collect();
        let Ok(script) = String::from_utf16(&words) else {
            return false;
        };
        let Some(line) = script
            .lines()
            .next()
            .and_then(|s| s.strip_prefix("# xyz-axi-managed:"))
        else {
            return false;
        };
        (line.to_owned(), Some(interpreter))
    } else {
        let Some((_, marker)) = command.rsplit_once(" # xyz-axi-managed:") else {
            return false;
        };
        (marker.to_owned(), None)
    };
    let Ok(bytes) = STANDARD.decode(marker) else {
        return false;
    };
    let Ok(executable) = String::from_utf8(bytes) else {
        return false;
    };
    [AMBIENT_FLAG, USER_FLAG, PROJECT_FLAG].iter().any(|flag| {
        match interpreter {
            Some(interpreter) => windows_with_flags(&executable, interpreter, flag),
            None => shell_with_flags(&executable, false, flag),
        }
        .is_ok_and(|expected| expected == command)
    })
}

pub fn edit_json(
    input: &Value,
    action: Action,
    command: &str,
) -> Result<(Value, bool), &'static str> {
    let mut result = input.clone();
    let root = result.as_object_mut().ok_or("INVALID_CONFIG")?;
    if !root.contains_key("hooks") && !matches!(action, Action::Install) {
        return Ok((result, false));
    }
    let hooks = root
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or("INVALID_CONFIG")?;
    if !hooks.contains_key("SessionStart") && !matches!(action, Action::Install) {
        return Ok((result, false));
    }
    let groups = hooks
        .entry("SessionStart")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or("INVALID_CONFIG")?;
    let desired = command.to_owned();
    let mut found = false;
    let mut remove_groups = Vec::new();
    for group in groups.iter_mut() {
        let removable_group = group
            .as_object()
            .is_some_and(|object| object.keys().all(|key| key == "matcher" || key == "hooks"));
        let entries = group
            .get_mut("hooks")
            .and_then(Value::as_array_mut)
            .ok_or("INVALID_CONFIG")?;
        if matches!(action, Action::Status) {
            found |= entries.iter().any(managed_hook);
            continue;
        }
        let previous_len = entries.len();
        entries.retain_mut(|entry| {
            if !managed_hook(entry) {
                return true;
            }
            if matches!(action, Action::Install) && !found {
                found = true;
                entry["command"] = Value::String(desired.clone());
                true
            } else {
                false
            }
        });
        remove_groups.push(previous_len != entries.len() && entries.is_empty() && removable_group);
    }
    if matches!(action, Action::Status) {
        return Ok((result, found));
    }
    let mut index = 0;
    groups.retain(|_| {
        let keep = !remove_groups[index];
        index += 1;
        keep
    });
    if matches!(action, Action::Install) && !found {
        groups.push(
            json!({"matcher":"","hooks":[{"type":"command","command":desired,"timeout":10}]}),
        );
    }
    let changed = result != *input;
    Ok((result, changed))
}

pub fn edit_codex_config(input: &str) -> Result<(String, bool), &'static str> {
    let mut doc = input
        .parse::<toml_edit::DocumentMut>()
        .map_err(|_| "INVALID_CONFIG")?;
    if doc.get("features").is_none() {
        doc["features"] = toml_edit::Item::Table(toml_edit::Table::new());
    }
    if let Some(table) = doc["features"].as_inline_table_mut() {
        if table.get("hooks").and_then(toml_edit::Value::as_bool) == Some(true) {
            return Ok((input.to_owned(), false));
        }
        if table
            .get("hooks")
            .is_some_and(|item| item.as_bool().is_none())
        {
            return Err("INVALID_CONFIG");
        }
        table.insert("hooks", toml_edit::Value::from(true));
        return Ok((doc.to_string(), true));
    }
    let table = doc["features"].as_table_mut().ok_or("INVALID_CONFIG")?;
    if table.get("hooks").and_then(toml_edit::Item::as_bool) == Some(true) {
        return Ok((input.to_owned(), false));
    }
    if table
        .get("hooks")
        .is_some_and(|item| item.as_bool().is_none())
    {
        return Err("INVALID_CONFIG");
    }
    table["hooks"] = toml_edit::value(true);
    Ok((doc.to_string(), true))
}

pub fn executable_path(exe: &Path, _path: &std::ffi::OsStr) -> Result<String, &'static str> {
    #[cfg(not(windows))]
    let current = exe.canonicalize().map_err(|_| "EXECUTABLE_UNAVAILABLE")?;
    #[cfg(windows)]
    let current = {
        if !exe.is_absolute() || !exe.is_file() {
            return Err("EXECUTABLE_UNAVAILABLE");
        }
        exe.to_path_buf()
    };
    let text = current.to_str().ok_or("EXECUTABLE_UNAVAILABLE")?;
    if text.contains(['\n', '\r', '\0']) {
        return Err("EXECUTABLE_UNAVAILABLE");
    }
    Ok(text.to_owned())
}

#[cfg(windows)]
fn system_powershell() -> Result<String, &'static str> {
    use std::os::windows::ffi::OsStringExt;
    // The OS system directory avoids resolving the interpreter through a mutable PATH.
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
    }
    let mut buffer = vec![0u16; 32768];
    let len = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    if len == 0 || len >= buffer.len() {
        return Err("EXECUTABLE_UNAVAILABLE");
    }
    let path = PathBuf::from(std::ffi::OsString::from_wide(&buffer[..len]))
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe");
    if !path.is_file() {
        return Err("EXECUTABLE_UNAVAILABLE");
    }
    path.to_str()
        .map(str::to_owned)
        .ok_or("EXECUTABLE_UNAVAILABLE")
}

#[cfg(not(windows))]
fn system_powershell() -> Result<String, &'static str> {
    Ok(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe".to_owned())
}

#[cfg(test)]
fn windows_command(executable: &str, interpreter: &str) -> Result<String, &'static str> {
    windows_with_flags(executable, interpreter, AMBIENT_FLAG)
}

fn windows_with_flags(
    executable: &str,
    interpreter: &str,
    flags: &str,
) -> Result<String, &'static str> {
    let interpreter = interpreter.replace('\\', "/");
    if !interpreter.as_bytes().get(1..3).is_some_and(|s| s == b":/")
        || !interpreter
            .to_ascii_lowercase()
            .ends_with("/powershell.exe")
        || interpreter.contains(|c: char| c.is_whitespace() || "\"'&|^%!?<>()".contains(c))
    {
        return Err("EXECUTABLE_UNAVAILABLE");
    }
    let marker = STANDARD.encode(executable.as_bytes());
    let script = format!(
        "# xyz-axi-managed:{marker}\n& ([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{marker}'))) {flags}"
    );
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    Ok(format!(
        "{interpreter} -NoProfile -NonInteractive -EncodedCommand {}",
        STANDARD.encode(bytes)
    ))
}

#[cfg(test)]
fn shell_command_for(executable: &str, windows: bool) -> Result<String, &'static str> {
    shell_with_flags(executable, windows, AMBIENT_FLAG)
}

fn shell_with_flags(executable: &str, windows: bool, flags: &str) -> Result<String, &'static str> {
    if executable.is_empty() || executable.contains(['\n', '\r', '\0']) {
        return Err("EXECUTABLE_UNAVAILABLE");
    }
    let marker = STANDARD.encode(executable.as_bytes());
    if windows {
        windows_with_flags(executable, &system_powershell()?, flags)
    } else {
        let quoted = format!("'{}'", executable.replace('\'', "'\\''"));
        Ok(format!(
            "if [ \"$(command -v xyz-axi)\" -ef {quoted} ]; then xyz-axi {flags}; else {quoted} {flags}; fi # xyz-axi-managed:{marker}"
        ))
    }
}

#[cfg(test)]
pub fn shell_command(executable: &str) -> Result<String, &'static str> {
    shell_command_for(executable, cfg!(windows))
}

pub fn command(executable: &str, scope: Option<&str>) -> Result<String, &'static str> {
    let flags = match scope {
        Some("project") => PROJECT_FLAG,
        Some("user") => USER_FLAG,
        None => AMBIENT_FLAG,
        _ => return Err("INVALID_SCOPE"),
    };
    shell_with_flags(executable, cfg!(windows), flags)
}

pub fn plugin(executable: &str, scope: Option<&str>) -> Result<String, &'static str> {
    let encoded = serde_json::to_string(executable).map_err(|_| "INVALID_CONFIG")?;
    let scope = serde_json::to_string(&scope).map_err(|_| "INVALID_CONFIG")?;
    Ok(include_str!("hook_plugin.js")
        .replace("__XYZ_AXI_SCOPE__", &scope)
        .replace("__XYZ_AXI_EXECUTABLE__", &encoded))
}

pub fn config_paths(
    home: &Path,
    project: &Path,
    project_scope: bool,
    claude_home: Option<&Path>,
    codex_home: Option<&Path>,
    opencode_home: Option<&Path>,
    xdg_config_home: Option<&Path>,
) -> [PathBuf; 4] {
    let claude = claude_home
        .map(Path::to_path_buf)
        .unwrap_or_else(|| home.join(".claude"));
    let codex = codex_home
        .map(Path::to_path_buf)
        .unwrap_or_else(|| home.join(".codex"));
    let plugin = if project_scope {
        project.join(".opencode/plugins")
    } else {
        opencode_home
            .map(Path::to_path_buf)
            .unwrap_or_else(|| {
                xdg_config_home
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| home.join(".config"))
                    .join("opencode")
            })
            .join("plugins")
    };
    [
        if project_scope {
            project.join(".claude/settings.json")
        } else {
            claude.join("settings.json")
        },
        if project_scope {
            project.join(".codex/hooks.json")
        } else {
            codex.join("hooks.json")
        },
        codex.join("config.toml"),
        plugin.join("axi-xyz-axi.js"),
    ]
}

fn private_root(create: bool) -> Result<PathBuf, &'static str> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .ok_or("HOME_UNAVAILABLE")?;
    let path = PathBuf::from(home).join(".xyz-axi-hooks");
    if !path.is_absolute() {
        return Err("INVALID_CONFIG_PATH");
    }
    if create {
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        if let Err(e) = builder.create(&path)
            && e.kind() != std::io::ErrorKind::AlreadyExists
        {
            return Err("CONFIG_WRITE_FAILED");
        }
    }
    match path.symlink_metadata() {
        Ok(m) if m.is_dir() && !m.is_symlink() => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if m.uid() != unsafe { libc::geteuid() } || m.mode() & 0o077 != 0 {
                    return Err("INVALID_CONFIG_PATH");
                }
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if m.file_attributes() & 0x400 != 0 {
                    return Err("INVALID_CONFIG_PATH");
                }
            }
        }
        Err(e) if !create && e.kind() == std::io::ErrorKind::NotFound => (),
        _ => return Err("INVALID_CONFIG_PATH"),
    }
    Ok(path)
}

fn ready(value: &Value) -> bool {
    value["claude_installed"] == true
        && value["codex_installed"] == true
        && value["opencode_installed"] == true
        && value["codex_feature_enabled"] == true
        && value["path_drift"] == false
}

pub fn claim_session(project: bool, id: &str) -> bool {
    let Ok(status) = configure(Action::Status, project, false) else {
        return false;
    };
    if status["mode"] != "summary" || !ready(&status) {
        return false;
    }
    let Ok(root) = private_root(false) else {
        return false;
    };
    // A user and a project hook can fire concurrently for the same startup.
    let key = format!("seen-{:x}", Sha256::digest(id.as_bytes()));
    std::fs::File::create_new(root.join(key)).is_ok()
}

fn configure(
    action: Action,
    project_scope: bool,
    summary: bool,
) -> Result<Value, crate::hook_files::HookFailure> {
    fn directory(key: &str) -> Option<PathBuf> {
        std::env::var_os(key)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    }
    let home =
        directory(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).ok_or("HOME_UNAVAILABLE")?;
    let project = std::env::current_dir().map_err(|_| "CONFIG_READ_FAILED")?;
    let paths = config_paths(
        &home,
        &project,
        project_scope,
        directory("CLAUDE_CONFIG_DIR").as_deref(),
        directory("CODEX_HOME").as_deref(),
        directory("OPENCODE_CONFIG_DIR").as_deref(),
        directory("XDG_CONFIG_HOME").as_deref(),
    );
    for path in &paths {
        if !path.is_absolute() {
            return Err("INVALID_CONFIG_PATH".into());
        }
        // A checkout must not redirect edits through .claude, .codex or
        // .opencode symlinks to unrelated configuration outside the project.
        if project_scope && let Ok(relative) = path.strip_prefix(&project) {
            let mut current = project.clone();
            for component in relative {
                current.push(component);
                if current.is_symlink() {
                    return Err("INVALID_CONFIG_PATH".into());
                }
            }
        }
    }
    let executable = if matches!(action, Action::Uninstall) {
        String::new()
    } else {
        let exe = std::env::current_exe().map_err(|_| "EXECUTABLE_UNAVAILABLE")?;
        executable_path(&exe, &std::env::var_os("PATH").unwrap_or_default())?
    };
    let root = private_root(summary)?;
    let scope = if project_scope { "project" } else { "user" };
    let file = if project_scope {
        let path = project.canonicalize().map_err(|_| "CONFIG_READ_FAILED")?;
        root.join(format!(
            "project-{:x}",
            Sha256::digest(path.as_os_str().as_encoded_bytes())
        ))
    } else {
        root.join("user")
    };
    let consent = crate::hook_files::read(&file)?;
    let enabled = match action {
        Action::Install => summary,
        Action::Status => consent.is_some(),
        Action::Uninstall => false,
    };
    let binding = if enabled {
        let mut hash = Sha256::new();
        hash.update(
            serde_json::to_vec(&(scope, &executable, &paths)).map_err(|_| "INVALID_CONFIG_PATH")?,
        );
        let mut binary = std::fs::File::open(&executable).map_err(|_| "EXECUTABLE_UNAVAILABLE")?;
        std::io::copy(&mut binary, &mut hash).map_err(|_| "EXECUTABLE_UNAVAILABLE")?;
        Some(format!("{:x}", hash.finalize()))
    } else {
        None
    };
    let mismatch = binding != consent;
    let edit = if mismatch && !matches!(action, Action::Status) {
        Some((file, consent, binding))
    } else {
        None
    };
    let mut value = crate::hook_files::execute_mode(
        action,
        &paths,
        &executable,
        enabled.then_some(scope),
        edit,
    )?;
    if mismatch && matches!(action, Action::Status) {
        value["path_drift"] = json!(true);
    }
    value["mode"] = json!(if enabled { "summary" } else { "offline" });
    Ok(value)
}

pub fn run(args: &[&str], format: crate::Format) -> (String, u8) {
    use crate::{error, render};
    let (action, name, tail) = match args {
        ["status", tail @ ..] => (Action::Status, "status", tail),
        ["uninstall", tail @ ..] => (Action::Uninstall, "uninstall", tail),
        ["install", tail @ ..] => (Action::Install, "install", tail),
        _ => (Action::Install, "install", args),
    };
    if matches!(tail, ["--help" | "-h"]) {
        let command = if args.len() == 1 {
            "setup hooks [install|status|uninstall]".to_owned()
        } else {
            format!("setup hooks {name}")
        };
        let mode = if matches!(action, Action::Install) {
            " [--mode offline|summary]"
        } else {
            ""
        };
        let description = match action {
            Action::Install => {
                "Install offline guidance (default) or opt into sharing login status, queue count and listening time with Claude Code, Codex and OpenCode. Both scopes enable the shared Codex hooks feature."
            }
            Action::Status => {
                "Inspect configuration and detect outdated paths without editing files."
            }
            Action::Uninstall => {
                "Remove managed entries only. The shared Codex hooks feature stays enabled."
            }
        };
        return (
            render(
                &json!({
                    "usage":format!("xyz-axi {command} [--scope user|project]{mode} [--format toon|json]"),
                    "description":description,"default_scope":"user",
                    "examples":[format!("xyz-axi setup hooks {name}"),format!("xyz-axi setup hooks {name} --scope project")]
                }),
                format,
            ),
            0,
        );
    }
    let mut scope = None;
    let mut mode = None;
    for pair in tail.chunks(2) {
        match pair {
            ["--scope", v @ ("user" | "project")] if scope.is_none() => scope = Some(*v),
            ["--mode", v @ ("offline" | "summary")]
                if matches!(action, Action::Install) && mode.is_none() =>
            {
                mode = Some(*v)
            }
            _ => {
                return error(
                    "Invalid hooks arguments".into(),
                    "Use xyz-axi setup hooks --help",
                    format,
                    "VALIDATION_ERROR",
                    2,
                );
            }
        }
    }
    let scope = scope.unwrap_or("user");
    match configure(action, scope == "project", mode == Some("summary")) {
        Ok(mut value) => {
            value["scope"] = json!(scope);
            let ready = ready(&value);
            value["session_context_available"] = json!(ready);
            if ready {
                value["help"] = json!([
                    "xyz-axi context",
                    format!("xyz-axi setup hooks uninstall --scope {scope}")
                ]);
            } else if matches!(action, Action::Status) {
                let mode = value["mode"].as_str().unwrap_or("offline");
                value["help"] = json!([format!(
                    "xyz-axi setup hooks install --scope {scope} --mode {mode}"
                )]);
            }
            (render(&value, format), 0)
        }
        Err(failure) => (
            render(
                &json!({
                    "code":failure.code, "error":format!("Session integration {name} failed"),
                    "affected":failure.affected,
                    "help":format!("Check configuration paths, file permissions and syntax, then run xyz-axi setup hooks {name} --scope {scope}")
                }),
                format,
            ),
            1,
        ),
    }
}

#[cfg(test)]
mod launch_tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn bash_preserves_windows_interpreter_path() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let interpreter = root
            .path()
            .join("C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe");
        std::fs::create_dir_all(interpreter.parent().unwrap()).unwrap();
        std::fs::write(&interpreter, "#!/bin/sh\nprintf 'trusted interpreter\\n'\n").unwrap();
        std::fs::set_permissions(&interpreter, std::fs::Permissions::from_mode(0o755)).unwrap();
        let command = windows_command(
            r"C:\Program Files\xyz-axi.exe",
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
        )
        .unwrap();
        let (config, _) = edit_json(&json!({}), Action::Install, &command).unwrap();
        let actual = config["hooks"]["SessionStart"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap();
        let output = std::process::Command::new("/bin/bash")
            .args(["-c", actual])
            .current_dir(root.path())
            .env("PATH", "")
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, b"trusted interpreter\n");
    }

    #[test]
    fn windows_command_encodes_unicode_path_as_data() {
        let executable = "C:\\Program Files\\O'Brien ‘Audio’\\xyz-axi.exe";
        let command = windows_command(
            executable,
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
        )
        .unwrap();
        let encoded = command.split_once(" -EncodedCommand ").unwrap().1;
        let bytes = STANDARD.decode(encoded).unwrap();
        let words: Vec<_> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(u16::from_le_bytes)
            .collect();
        let script = String::from_utf16(&words).unwrap();
        let argument = script
            .lines()
            .nth(1)
            .unwrap()
            .strip_prefix("& ([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('")
            .unwrap()
            .split_once("')))")
            .unwrap()
            .0;
        assert_eq!(
            String::from_utf8(STANDARD.decode(argument).unwrap()).unwrap(),
            executable
        );
    }

    #[test]
    fn windows_encoded_command_is_owned_only_when_its_entire_script_matches() {
        let command = shell_command_for(r"C:\Program Files\xyz-axi\xyz-axi.exe", true).unwrap();
        assert!(
            command.starts_with("C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe ")
                || cfg!(windows)
        );
        assert!(windows_command("fixture", r"shadow\powershell.exe").is_err());
        let hook = json!({"type":"command","command":command});
        assert!(managed_hook(&hook));
        let mut changed = hook.clone();
        changed["command"] = json!(format!("{} extra", command));
        assert!(!managed_hook(&changed));
        assert!(!managed_hook(
            &json!({"type":"command","command":"wrapper --xyz-axi-ambient-context --xyz-axi-managed-hook"})
        ));
    }
}
