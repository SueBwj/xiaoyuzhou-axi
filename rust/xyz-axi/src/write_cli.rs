use crate::{
    Format, error, network, render,
    writes::{self, Transport},
};
use serde_json::json;

pub enum Command<'a> {
    Queue { action: &'a str, eid: &'a str },
    Progress { eid: &'a str, seconds: u64 },
}

pub fn parse<'a>(args: &[&'a str]) -> Result<Command<'a>, &'static str> {
    match args {
        ["queue", action @ ("add" | "remove"), tail @ ..] => match tail {
            [] => Err("Missing required <eid>"),
            [eid] if network::valid_episode_id(eid) => Ok(Command::Queue { action, eid }),
            args if args.iter().any(|arg| arg.starts_with('-')) => {
                Err("Unsupported flag for queue updates; use --format to select output")
            }
            [_] => Err("Invalid <eid>; use an episode ID"),
            _ => Err("Unexpected argument; provide exactly one <eid>"),
        },
        ["progress", "set", tail @ ..] => {
            let (eid, seconds) = writes::parse_progress(tail)?;
            Ok(Command::Progress { eid, seconds })
        }
        _ => Err("VALIDATION_ERROR"),
    }
}

pub fn execute<T: Transport>(
    command: Command<'_>,
    transport: &mut T,
    format: Format,
    now: &str,
) -> (String, u8) {
    let (outcome, unknown_help) = match command {
        Command::Queue { action, eid } => (
            writes::queue(transport, action, eid),
            "The update outcome may be unknown. Run xyz-axi queue list; a missing episode in a truncated or incomplete list does not prove it is absent. Before retrying, check the queue in the official app using the same account.",
        ),
        Command::Progress { eid, seconds } => (
            writes::progress(transport, eid, seconds, now),
            "Check the episode's playback position in the official app before retrying; the update outcome may be unknown",
        ),
    };
    match outcome {
        Ok(value) => (render(&value, format), 0),
        Err(code) => error(
            "The requested update could not be confirmed".into(),
            match code {
                "NOT_LOGGED_IN" => "Run xyz-axi auth login before attempting an update",
                "AUTH_EXPIRED" | "REFRESH_FAILED" => {
                    "Run xyz-axi auth status; if the session is unavailable, run xyz-axi auth login"
                }
                "CHALLENGE_REQUIRED" => {
                    "Complete verification in the official app and check xyz-axi auth status"
                }
                "FORBIDDEN" => {
                    "Check account access in the official app and run xyz-axi auth status"
                }
                "PLAYLIST_CONFLICT" => "Run xyz-axi queue list to inspect the current queue",
                _ => unknown_help,
            },
            format,
            code,
            1,
        ),
    }
}

pub fn help(group: &str, subcommand: &str) -> serde_json::Value {
    match (group, subcommand) {
        ("queue", action @ ("add" | "remove")) => json!({
            "usage": format!("xyz-axi queue {action} <eid> [--format toon|json]"),
            "description": if action == "add" { "Add an episode to the playback queue" } else { "Remove an episode from the playback queue" },
            "arguments": {"eid": "Required episode ID; replace EPISODE.ID in the examples"},
            "options": {"--format": "toon (default) or json"},
            "examples": [
                format!("xyz-axi queue {action} EPISODE.ID"),
                format!("xyz-axi queue {action} EPISODE.ID --format json"),
            ],
        }),
        _ => json!({
            "usage": "xyz-axi progress set <eid> --seconds <N> [--format toon|json]",
            "description": "Set the playback position in seconds",
            "arguments": {"eid": "Required episode ID; replace EPISODE.ID in the examples"},
            "options": {
                "--seconds": "Required whole number from 0 to 9223372036854775807",
                "--format": "toon (default) or json",
            },
            "examples": [
                "xyz-axi progress set EPISODE.ID --seconds 120",
                "xyz-axi progress set EPISODE.ID --seconds 0 --format json",
            ],
        }),
    }
}
