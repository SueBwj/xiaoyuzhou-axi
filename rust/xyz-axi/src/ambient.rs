use crate::{
    CliClient, account_reads, connect_account_client, coordination, credentials, hooks,
    network::{ApiClient, Operation},
};
use serde_json::{Value, json};
use std::{
    io::{self, IsTerminal, Read},
    sync::mpsc,
    time::Duration,
};

pub enum Source {
    Preview,
    User,
    Project,
}

fn open() -> Result<CliClient, &'static str> {
    let directory = coordination::default_directory().map_err(|_| "CREDENTIAL_UNREADABLE")?;
    // Native logins always commit a coordination record. An empty profile
    // needs no OS credential lookup, even when a keyring is shared.
    if !directory
        .join("coordination")
        .try_exists()
        .map_err(|_| "CREDENTIAL_UNREADABLE")?
    {
        return Err("NOT_LOGGED_IN");
    }
    let transport = ApiClient::new().map_err(|_| "NETWORK_ERROR")?;
    connect_account_client(
        &directory,
        Box::new(credentials::SummaryStore),
        Box::new(move |op, query, headers, body| match op {
            Operation::ProfileGet | Operation::UserStatsGet | Operation::PlaylistPull => transport
                .send(op, query, headers, body)
                .map_err(|_| "NETWORK_ERROR"),
            _ => Err("DISALLOWED_OPERATION"),
        }),
    )
}

pub(crate) fn summary(client: Result<CliClient, &'static str>) -> Option<Value> {
    let client = match client {
        Err("NOT_LOGGED_IN") => {
            return Some(json!({"authenticated":false,"help":["xyz-axi auth login"]}));
        }
        Ok(c) => c.for_session_home(),
        Err(_) => return None,
    };
    let (stats, queue) = std::thread::scope(|scope| {
        let stats = scope.spawn(|| account_reads::stats(&client));
        let queue = account_reads::queue(&client, 1);
        (stats.join(), queue)
    });
    client.terminal(None).ok()?;
    let (stats, _) = stats.ok()?.ok()?;
    // Rebuild the output from numeric scalars only. No service strings or IDs.
    Some(
        json!({"authenticated":true, "queue_count":queue.ok()?.total_count(),
        "total_played_seconds":stats["total_played_seconds"].as_u64()}),
    )
}

fn session_id() -> Option<String> {
    if io::stdin().is_terminal() {
        return None;
    }
    let mut bytes = Vec::new();
    io::stdin().take(65537).read_to_end(&mut bytes).ok()?;
    if bytes.len() > 65536 {
        return None;
    }
    let event: Value = serde_json::from_slice(&bytes).ok()?;
    if event["hook_event_name"] != "SessionStart" || event["source"] != "startup" {
        return None;
    }
    let id = event["session_id"].as_str()?;
    (!id.is_empty() && id.len() <= 256 && !id.chars().any(char::is_control)).then(|| id.to_owned())
}

fn bounded(timeout: Duration, task: impl FnOnce() -> Option<Value> + Send + 'static) -> Value {
    // CLI invocation owns the worker. Exiting after the deadline also ends
    // blocked stdin, OS credential calls, and outstanding network requests.
    let (tx, rx) = mpsc::sync_channel(1);
    let _ = std::thread::Builder::new().spawn(move || {
        let _ = tx.send(task());
    });
    rx.recv_timeout(timeout)
        .ok()
        .flatten()
        .unwrap_or_else(|| json!({"status":"unavailable"}))
}

pub fn read(source: Source) -> Value {
    bounded(Duration::from_secs(2), move || {
        if !matches!(source, Source::Preview)
            && !hooks::claim_session(matches!(source, Source::Project), &session_id()?)
        {
            return None;
        }
        summary(open())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_credential_or_timeout_never_implies_authenticated() {
        assert_eq!(
            summary(Err("NOT_LOGGED_IN")).unwrap(),
            json!({"authenticated":false,"help":["xyz-axi auth login"]})
        );
        assert!(summary(Err("CREDENTIAL_UNREADABLE")).is_none());
        let (tx, rx) = mpsc::channel();
        assert_eq!(
            bounded(Duration::from_millis(20), move || rx.recv().ok()),
            json!({"status":"unavailable"})
        );
        drop(tx);
    }
}
