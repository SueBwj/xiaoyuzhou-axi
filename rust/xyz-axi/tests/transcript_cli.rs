use serde_json::Value;
use std::{fs, process::Command};

fn cli(args: &[&str]) -> (i32, Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_xyz-axi"))
        .args(args)
        .args(["--format", "json"])
        .output()
        .unwrap();
    assert!(output.stderr.is_empty());
    (
        output.status.code().unwrap(),
        serde_json::from_slice(&output.stdout).unwrap(),
    )
}

#[test]
fn approved_plan_local_search_and_focused_help() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("speech.json");
    fs::write(&input, br#"[{"startMs":5200,"text":"ask what you can do for your country."},{"startMs":0,"text":"And so, my fellow Americans:"},{"startMs":5200,"text":"ask not what your country can do for you"}]"#).unwrap();
    let path = input.to_str().unwrap();
    let (status, view) = cli(&["transcript", "view", "--input", path]);
    assert_eq!(status, 0);
    assert_eq!(view["segments"][0]["text"], "And so, my fellow Americans:");
    let (status, empty) = cli(&["transcript", "search", "not present", "--input", path]);
    assert_eq!(status, 0);
    assert_eq!(empty["matches"], 0);
    assert_eq!(empty["segments"], serde_json::json!([]));
    for action in ["view", "search", "export"] {
        let (status, help) = cli(&["transcript", action, "--help"]);
        assert_eq!(status, 0);
        assert!(
            help["usage"]
                .as_str()
                .unwrap()
                .contains(&format!("transcript {action}"))
        );
    }
}

#[cfg(unix)]
#[test]
fn approved_private_export_is_nonoverwriting_and_rejects_symlink_input() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("speech.json");
    let link = dir.path().join("link.json");
    let output = dir.path().join("speech.md");
    fs::write(
        &input,
        br#"[{"startMs":0,"text":"And so, my fellow Americans:"}]"#,
    )
    .unwrap();
    symlink(&input, &link).unwrap();
    let (status, err) = cli(&["transcript", "view", "--input", link.to_str().unwrap()]);
    assert_eq!(status, 1);
    assert_eq!(err["code"], "LOCAL_IO_ERROR");
    let args = [
        "transcript",
        "export",
        "--input",
        input.to_str().unwrap(),
        "--output",
        output.to_str().unwrap(),
    ];
    let (status, _) = cli(&args);
    assert_eq!(status, 0);
    let first = fs::read(&output).unwrap();
    assert_eq!(first, b"[0 ms] And so, my fellow Americans:\n");
    assert_eq!(
        fs::metadata(&output).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let (status, err) = cli(&args);
    assert_eq!(status, 1);
    assert_eq!(err["code"], "LOCAL_IO_ERROR");
    assert_eq!(fs::read(&output).unwrap(), first);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);
}

#[test]
fn searches_single_dash_keywords_in_legacy_integral_timestamps() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("transcript.json");
    fs::write(
        &input,
        br#"[{"startMs":1e3,"text":"-match"},{"startMs":-0,"text":"earlier"}]"#,
    )
    .unwrap();
    let (status, value) = cli(&[
        "transcript",
        "search",
        "-match",
        "--input",
        input.to_str().unwrap(),
    ]);
    assert_eq!(status, 0);
    assert_eq!(value["matches"], 1);
    assert_eq!(
        value["segments"],
        serde_json::json!([{"start_ms": 1000, "text": "-match"}])
    );
}

// XIRP-14: exercise real public-domain text through the emitted argv, not a shell.
#[test]
fn approved_scoped_full_argv_replays_the_same_input_and_fractional_interval() {
    // Gettysburg Address, Bliss copy (Library of Congress).
    let address = concat!(
        "Four score and seven years ago our fathers brought forth on this continent, a new nation, conceived in Liberty, and dedicated to the proposition that all men are created equal. ",
        "Now we are engaged in a great civil war, testing whether that nation, or any nation so conceived and so dedicated, can long endure. We are met on a great battle-field of that war. We have come to dedicate a portion of that field, as a final resting place for those who here gave their lives that that nation might live. It is altogether fitting and proper that we should do this. ",
        "But, in a larger sense, we can not dedicate—we can not consecrate—we can not hallow—this ground. The brave men, living and dead, who struggled here, have consecrated it, far above our poor power to add or detract. The world will little note, nor long remember what we say here, but it can never forget what they did here. It is for us the living, rather, to be dedicated here to the unfinished work which they who fought here have thus far so nobly advanced. It is rather for us to be here dedicated to the great task remaining before us."
    );
    let closing = "That this nation, under God, shall have a new birth of freedom—and that government of the people, by the people, for the people, shall not perish from the earth.";
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("speaker's notes & transcript.json");
    fs::write(
        &path,
        serde_json::to_vec(&serde_json::json!([
            {"startMs":0,"text":"Gettysburg, Pennsylvania"},
            {"startMs":1250,"text":address},
            {"startMs":1875,"text":closing},
            {"startMs":2500,"text":"Abraham Lincoln"}
        ]))
        .unwrap(),
    )
    .unwrap();
    let path = path.to_str().unwrap();
    let interval = ["--input", path, "--from", "1.250", "--to", "2.500"];
    let mut view = vec!["transcript", "view"];
    view.extend(interval);
    let (code, preview) = cli(&view);
    assert_eq!(code, 0);
    assert_eq!(preview["returned"], 1);
    let mut expected = vec!["xyz-axi"];
    expected.extend(&view);
    expected.extend(["--full", "--format", "json"]);
    assert_eq!(preview["full_argv"], serde_json::json!(expected));
    let output = Command::new(env!("CARGO_BIN_EXE_xyz-axi"))
        .args(
            preview["full_argv"]
                .as_array()
                .unwrap()
                .iter()
                .skip(1)
                .map(|v| v.as_str().unwrap()),
        )
        .output()
        .unwrap();
    assert!(output.status.success());
    let full: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(full.get("full_argv").is_none());
    assert_eq!(
        full["segments"],
        serde_json::json!([
            {"start_ms":1250,"text":address}, {"start_ms":1875,"text":closing}
        ])
    );

    let toon = Command::new(env!("CARGO_BIN_EXE_xyz-axi"))
        .args(&view)
        .output()
        .unwrap();
    assert!(toon.status.success());
    let toon = String::from_utf8(toon.stdout).unwrap();
    let path_literal = if cfg!(windows) {
        serde_json::to_string(path).unwrap()
    } else {
        path.to_owned()
    };
    assert!(toon.lines().any(|line| line == format!(
        "full_argv[12]: xyz-axi,transcript,view,\"--input\",{path_literal},\"--from\",\"1.250\",\"--to\",\"2.500\",\"--full\",\"--format\",toon"
    )));
    assert!(toon.lines().any(|line| line == "from_seconds: 1.25"));
    assert!(toon.lines().any(|line| line == "returned: 1"));

    let mut search = vec!["transcript", "search", "birth of freedom", "--context", "1"];
    search.extend(interval);
    let (code, result) = cli(&search);
    assert_eq!(code, 0);
    assert_eq!(result["matches"], 1);
    assert_eq!(result["returned_matches"], 1);
    assert_eq!(result["segments"][1]["text"], closing);
    assert_eq!(
        result["truncation_reasons"],
        serde_json::json!(["text_budget"])
    );
    let returned_glyphs = result["segments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["text"].as_str().unwrap().chars().count())
        .sum::<usize>();
    assert_eq!(returned_glyphs, 1000); // This fixture has no multi-scalar grapheme clusters.
}
