// Global --format has already been removed. Check flag names before looking
// for values so typos never turn into missing-value errors or trigger I/O.
fn command(args: &[&str]) -> Option<(usize, &'static [&'static str])> {
    let local = args.contains(&"--input");
    Some(match args {
        ["auth", "login", ..] => (2, &["--offline", "--replace"]),
        ["auth", "status" | "logout", ..] => (2, &[]),
        ["history", "list", ..] if local => (2, &["--input", "--limit", "--fields"]),
        ["history", "recent", ..] if local => (2, &["--input", "--fields"]),
        ["history", "summary", ..] if local => (2, &["--input"]),
        ["history", "list", ..] => (2, &["--limit", "--cursor", "--fields", "--input"]),
        ["history", "recent", ..] => (2, &["--fields", "--input"]),
        ["history", "summary", ..] => (2, &["--max-pages", "--input"]),
        ["context", ..] => (1, &["--mode"]),
        ["stats", ..] => (1, &["--fields"]),
        ["inbox", "list", ..] => (2, &["--limit", "--cursor", "--fields"]),
        ["recommendations", "list", ..] => (2, &["--kind", "--cursor", "--max-pages", "--fields"]),
        ["queue", "list", ..] => (2, &["--limit", "--fields"]),
        ["queue", "add" | "remove", ..] => (2, &[]),
        ["progress", "set", ..] => (2, &["--seconds"]),
        ["episode", "view", ..] => (2, &["--full"]),
        ["episode", "comments", ..] => (2, &["--limit", "--cursor", "--order", "--fields"]),
        ["transcript", "view", ..] => (2, &["--input", "--eid", "--from", "--to", "--full"]),
        ["transcript", "search", ..] => (
            2,
            &[
                "--input",
                "--eid",
                "--from",
                "--to",
                "--context",
                "--limit",
                "--full",
            ],
        ),
        ["transcript", "export", ..] => (
            2,
            &[
                "--input",
                "--eid",
                "--from",
                "--to",
                "--output",
                "--file-format",
            ],
        ),
        ["setup", "hooks", "install", ..] => (3, &["--scope", "--mode"]),
        ["setup", "hooks", "status" | "uninstall", ..] => (3, &["--scope"]),
        ["setup", "hooks", ..] => (2, &["--scope", "--mode"]),
        _ => return None,
    })
}

pub fn hint(args: &[&str]) -> String {
    let Some((depth, flags)) = command(args) else {
        return "Run xyz-axi --help".into();
    };
    let flags = [flags, &["--format", "--help", "-h"]].concat().join(", ");
    format!(
        "Valid flags: {flags}. Run xyz-axi {} --help",
        args[..depth].join(" ")
    )
}

pub fn prepare(args: &mut Vec<&str>) -> Result<(), String> {
    let Some((depth, flags)) = command(args) else {
        return Ok(());
    };
    let mut help = false;
    for &arg in &args[depth..] {
        if matches!(arg, "--help" | "-h") {
            help = true;
        } else if (arg.starts_with("--")
            || matches!(arg.as_bytes(), [b'-', b'A'..=b'Z' | b'a'..=b'z']))
            && !flags.contains(&arg)
        {
            // An accidental --token=value must never echo the value.
            let name = arg.split('=').next().unwrap_or("--");
            return Err(format!("Unknown or unsupported argument: {name}"));
        }
    }
    if help {
        args.truncate(depth);
        args.push("--help");
    }
    Ok(())
}
