# xyz-axi for Xiaoyuzhou (小宇宙)

`xyz-axi` is a Rust command-line interface for Xiaoyuzhou authentication, subscription inbox updates, episode recommendations, account listening history, listening stats, playback queue, playback progress updates, episode details, read-only primary comments, local 1.0.0 history snapshots, and local or remote transcripts.

## Build & Test

```sh
cargo build --workspace --locked
cargo test --workspace --locked
```

Offline tests use synthetic sessions.

After a release build, run `node scripts/package_skill.mjs` to stage the native asset, its SHA-256 file and a matching Skill under `dist/`. Run `node --test scripts/test_skill_launcher.mjs` to exercise the staged launcher against the local assets. The download transport is simulated. For publication, update the native version, launcher pin and release links together on a release branch. Packaging checks that the committed launcher matches the binary. Publish the three platform binaries and checksums from that commit, verify the tagged Skill against the public downloads, then fast-forward the default branch.

## AXI interface

Choose one integration. The native CLI can supply a short session introduction. The on-demand Skill loads only for relevant tasks and requires no global installation.

### Session hooks (native CLI 1.0.1+)

Build from this checkout and place the executable in a stable directory on your PATH. The following example uses macOS or Linux.

```sh
cargo build --workspace --locked --release
mkdir -p "$HOME/.local/bin"
install -m 755 target/release/xyz-axi "$HOME/.local/bin/xyz-axi"
xyz-axi --version
xyz-axi context
```

`xyz-axi context` previews the offline introduction. It identifies the CLI and version, suggests help commands and reminds the agent to ask before writes. It never reads credentials, listening data, project files or session transcripts. There is no session-end recording. Run the CLI without arguments when you want an account summary.

Only run the installation command when you want to add the integration. Check your client's hook or plugin approval settings after installation.

```sh
xyz-axi setup hooks
xyz-axi setup hooks status
```

To share a live summary with your agent, preview it first, then choose the scope you trust.

```sh
xyz-axi context --mode summary                 # one preview, no configuration changes
xyz-axi setup hooks --mode summary             # user scope, across projects
xyz-axi setup hooks --mode summary --scope project  # current project only
xyz-axi setup hooks --mode offline             # revoke user-scope summary access
```

Summary mode gives the agent login status, queue count and total listening seconds. Those values can reach the agent's model provider. It makes at most one profile lookup for the stats request, one stats request and one queue page read per startup. No token refresh, history or progress queries, playback changes, titles, account identifiers or credentials enter the summary. An incomplete queue or missing duration yields `null`. A signed-out session gets a login hint. A locked store, stale installation, failed request or two-second timeout leaves offline guidance and `summary.status: unavailable`.

Setup saves consent separately under `~/.xyz-axi-hooks`, bound to the binary and configuration paths. Copying project settings alone does not enable live reads. The project hook checks the current directory. Claude Code and Codex need a startup event with a session ID. OpenCode supplies its session ID on first context use. An empty marker named with a hash of the session ID prevents duplicate reads. No summary is cached on disk. Use `--mode offline` or uninstall **in the same scope** to revoke consent. Installing without a mode selects offline guidance. After upgrading the executable, explicitly reinstall with `--mode summary` to keep live reads enabled.

Setup installs or repairs Claude Code and Codex SessionStart hooks and an OpenCode plugin. Run it again after moving the binary. An unchanged installation reports `changed: false`. Status reports configuration on disk. It cannot confirm whether a client has loaded or approved it. Remove managed entries with `xyz-axi setup hooks uninstall`. This removes the Codex `hooks.json` file only if removing the managed hook leaves just its empty SessionStart list.

The default scope is `user`. Add `--scope project` to install, inspect or remove entries under the current directory. Review project changes before sharing them because hooks may contain absolute executable paths. **Both scopes enable the shared Codex user setting `[features].hooks = true`.** Uninstall leaves this switch enabled for other integrations. User configuration honors `CODEX_HOME`, `CLAUDE_CONFIG_DIR`, and `OPENCODE_CONFIG_DIR` (otherwise `XDG_CONFIG_HOME/opencode` or `~/.config/opencode`).

### On-demand Skill

With Node.js 22 or later, run:

```sh
npx skills add SueBwj/xiaoyuzhou-axi --skill xiaoyuzhou
```

Installation copies the Skill and launcher without running them. The launcher downloads the [pinned release](https://github.com/SueBwj/xiaoyuzhou-axi/releases/tag/v1.0.2) on first use, verifies its SHA-256 checksum and caches it for offline reuse. It supports Apple Silicon macOS, x64 Linux and x64 Windows. The Skill runs on demand. Installing it does not register session hooks.

If the Skill cannot start the binary, the launcher writes one `code`, `error`, and `help` record to stdout in TOON (or JSON with `--format json`) and exits 1, even if the stdout pipe has no reader. A missing value, invalid value, or repeat of `--format` uses TOON and exits 2, or exits 0 if the stdout pipe has no reader, matching the binary. Download notices are on stderr. After the binary starts, its output and exit status pass through unchanged.

If the launcher reports `CACHE_INTEGRITY_FAILED`, remove only `xiaoyuzhou-axi/v1.0.2` under the launcher cache and rerun with a network connection. The cache base is `~/Library/Caches` on macOS, `$XDG_CACHE_HOME` or `~/.cache` on Linux, and `%LOCALAPPDATA%` or `~/AppData/Local` on Windows. Overrides must be absolute paths.

For account features, run `node "<skill-dir>/scripts/run.mjs" auth login` with the installed Skill directory in your interactive terminal and complete the QR scan.

### Output and diagnostics

Append `--help` or `-h` to a command, including after its arguments, to inspect usage without performing the operation. Unknown flags are rejected before account access. Follow `next_argv`, `more_argv`, `full_argv` and `retry_argv` as argument arrays, preserving spaces and the original output format. A partial read can return usable rows along with an error. Never treat unknown progress as zero.

The default structured output is TOON 4.4.0; `--format json` selects equivalent JSON. Help and validation errors use the same format. Version flags `-v`, `-V`, and `--version` print only the version. Exit codes are 0 for success (including paginated account `history list` with `has_more: true` and bounded account `history summary`), 1 for an operational, auth, input/output, partial account `progress_coverage`, invalid `stats` duration, or partial/unknown local `--input` history coverage failure, and 2 for invalid arguments. If `--format` is missing, invalid, or repeated, errors use TOON.

### Authentication

`xyz-axi auth login` signs in via the Xiaoyuzhou official app QR flow (`web-api.xiaoyuzhoufm.com` + `api.xiaoyuzhoufm.com/v1/profile/get` identity cross-check) in a local interactive terminal (`TTY_REQUIRED` and exit 1 otherwise). On macOS, credentials are saved in a dedicated non-synchronizable Keychain item (`kSecAttrSynchronizable = false`, `kSecAttrAccessibleWhenUnlockedThisDeviceOnly`) paired with cross-process session and refresh coordination. Linux uses Secret Service and Windows uses the native credential store. Credentials, phone numbers, codes, and tokens are never accepted via CLI arguments or echoed in output.

On Linux, account commands require a reachable Secret Service on the session D-Bus. If the store is unavailable, a command can report `CREDENTIAL_UNREADABLE` (exit 1) even before your first login. Run it in a session with an accessible keyring. The CLI can only confirm that no credentials exist after checking the store.

`xyz-axi auth status` checks the local credential store and, when credentials exist, performs a sanitized minimal read-only probe (`GET /v1/profile/get`) with single-refresh recovery on 401 and immediate circuit-breaking on terminal auth errors (`403`, challenge/slider, or expired refresh).

`xyz-axi auth logout` deletes the local credential and advances the cross-process session tombstone, reporting `revocation: local_only` (no server-side revocation endpoint exists).

`xyz-axi auth login --offline [--format toon|json]` establishes a synthetic session in private temporary storage, then removes it before returning. Success describes only that invocation; ordinary commands cannot reuse the synthetic session.

### Content-first home

Running `xyz-axi` (or `xyz-axi --format json`) without a subcommand checks the local credential store:
- When not logged in, it makes zero network requests and reports `status: not_logged_in` with next-step help.
- When logged in, it fetches a lightweight content-first summary (`total_played_seconds`, `total_played_formatted`, `queue_count`, and up to 3 `recent_history` rows) with 401 single-refresh recovery and contextual `help`.

### Subscription inbox & recommendations

`xyz-axi inbox list [--limit N] [--cursor TOKEN] [--fields ...]` fetches one paginated page of subscription updates (`POST /v2/inbox/list`, default `--limit 20`, range `1–100`) using the authenticated local session. `--limit` caps the returned rows even when the service provides a larger page. `next_cursor` continues through those rows before advancing to the next service page.

`xyz-axi recommendations list --kind hot|trending|new|editor|for-you [--cursor TOKEN] [--max-pages N] [--fields ...]` fetches recommended episodes from the three top-list charts (`GET /v1/top-list/get`), editor picks (`POST /v1/editor-pick/list-history`), and personalized discovery feed (`POST /v1/discovery-feed/list`), preserving cursor-loop detection and the 1–8 `--max-pages` budget guardrail (default `1`).

Both commands default to the four minimal fields `eid`, `title`, `podcast_title`, and `pub_date` (with optional `duration_seconds`, `pid`, `description`, and `rank` on recommendations via `--fields`), emit explicit `empty`, `has_more`, `next_cursor`, `stop_reason`, `description_truncated`, and contextual `help` hints, and never expose credentials or raw cursors in errors. On `recommendations list`, `rank` is populated only for chart kinds (`hot`, `trending`, `new`) and is `null` for `editor` and `for-you`. When `--fields` includes `description`, previews truncate at 1,000 characters and set `description_truncated: true` with a contextual help hint.

### History, stats, and playback queue

- `xyz-axi history list [--limit N] [--cursor TOKEN] [--fields ...]` reads account listening history (`POST /v1/episode-played/list-history`) and playback progress (`POST /v1/playback-progress/list`, batched at `<= 20` episodes per request), defaulting to 4 fields (`eid`, `title`, `podcast_title`, `progress_seconds`). Passing `--input <file>` preserves full 1.0.0 local snapshot compatibility.
- `xyz-axi history recent [--fields ...]` reads the most recent account history entry and its saved progress (or the first row of `--input <file>`).
- `xyz-axi history summary [--max-pages N]` summarizes distinct episodes, podcasts, duplicates, and coverage across up to `max-pages` (default 2, range 1–20) account pages, or summarizes `--input <file>`.
- `xyz-axi stats [--fields ...]` fetches `GET /v1/profile/get` and `GET /v1/user-stats/get?uid=...`, reporting `total_played_seconds`, `total_played_formatted`, and `total_played_status` (strictly distinguishing `0` from `missing`, `explicit_null`, and `invalid_value`, without exposing raw `uid`).
- `xyz-axi queue list [--limit N] [--fields ...]` reads `POST /v1/playlist/pull`, resolves `GET /v1/episode/get?eid=...` and `<= 20`-per-batch `/v1/playback-progress/list`, and computes `remaining_seconds` only when both `duration` and `progress` are present and valid (never coercing unknown values to zero).
- `xyz-axi queue add <eid>` and `xyz-axi queue remove <eid>` idempotently update the playback queue via `POST /v1/playlist/patch` with `sha` optimistic locking (`x-jike-device-id` and `x-jike-device-name`), read-back verification after `ACK`, bounded retries on HTTP 409/`FIX`/`REJECT`, and exit `0` `noop` when already in the target state.
- `xyz-axi progress set <eid> --seconds <N>` resolves episode `pid` via `GET /v1/episode/get?eid=...` and updates playback progress via `POST /v1/playback-progress/update` with an RFC 3339 `Local-Time` header. `--seconds` accepts whole numbers from `0` through `9223372036854775807`; invalid arguments exit `2`. Repeating the command can send another update even if the position is unchanged. If the outcome is unknown, check the episode's playback position in the official app before retrying. Use `progress set --help`, `queue add --help`, or `queue remove --help` for write command examples.

### Local history snapshots (`--input`)

`xyz-axi history list --input export.json` reads an existing 1.0.0 export without changing it. It retains file order and duplicates, and shows matching saved progress without treating unknown values as zero. The result identifies the local snapshot, file row count, display truncation, and history-source coverage; the file count is not an account total. Partial or unknown history coverage returns available rows and exits 1. `--limit` defaults to 20 and accepts 1–100; `--fields` selects comma-separated `eid`, `title`, `podcast_title`, `progress_seconds`, and `progress_status`. Input must be a regular file, with no symbolic links in its path, at most 10 MiB. No network lookup or account access occurs.

`xyz-axi history recent --input export.json` shows only the first history row in file order and any matching saved progress, with the same snapshot and coverage fields. An empty snapshot returns no rows; a missing ID or progress does not select a later row or become zero. It accepts `--fields` but not `--limit`.

### Episode details and primary comments

`xyz-axi episode view <eid> [--full]` retrieves episode metadata and sanitized `shownotes` and `description` via `GET /v1/episode/get`. By default, `description` and `shownotes` are truncated to 1,000 characters with total character counts (`description_characters`, `shownotes_characters`) and a `--full` hint when truncated; `--full` returns the full sanitized text.

`xyz-axi episode comments <eid> [--limit N] [--cursor <token>] [--order hot|time|timestamp] [--fields ...]` reads primary comments via `POST /v1/comment/list-primary` (read-only). `--limit` defaults to 20 (range 1–100), `--order` defaults to `hot`, and `--cursor` accepts the opaque `next_cursor` token from the prior page. `--fields` selects from `id`, `author_nickname`, `text`, `text_preview`, `text_characters`, `like_count`, `reply_count`, `pinned`, and `created_at`. The default columns are `id`, `author_nickname`, `text_preview` (up to 240 graphemes), and `text_characters`. When text is cut, `full_argv` requests the same page with `text`; `next_argv` preserves the current field selection and format. `total_count` is null when no valid service total is known.

### Local and remote transcripts

`xyz-axi transcript view|search|export` accepts either `--input <file>` (local file) or `--eid <eid>` (remote episode transcript, mutually exclusive with `--input`).

For `--eid <eid>`, `xyz-axi` fetches episode metadata (`GET /v1/episode/get`, resolving `transcriptMediaId`, `transcript.mediaId`, or `media.id`), requests the transcript URL (`POST /v1/episode-transcript/get`), and downloads the transcript JSON using an independent uncredentialed HTTPS client (limited to 10 MiB, with proxies, cookies, caches, and HTTP redirects disabled and zero account/device headers attached). Missing `transcriptMediaId` (`TRANSCRIPT_MEDIA_ID_MISSING`) is reported distinctly from episodes without a transcript (`TRANSCRIPT_NOT_AVAILABLE`).

For local files, provide a UTF-8 JSON array of objects with nonnegative integer `startMs` (milliseconds) and `text` fields. Input must be a regular file, not a symbolic link, and is limited to 10 MiB. Segments are sorted, equal timestamps are merged in input order, and empty or control-only text is removed. No URL is fetched for `--input`. For example:

```sh
xyz-axi transcript view --input transcript.json
xyz-axi transcript view --eid <eid> --from 600 --to 900 --full
xyz-axi transcript search 'keyword' --eid <eid> --context 1 --limit 20
xyz-axi transcript export --input transcript.json --output transcript.md
xyz-axi transcript export --eid <eid> --output transcript-copy.json --file-format json --format json
```

Time bounds are seconds and the interval is `[from,to)`. View and search default to a 1,000-grapheme text budget. Search is case-sensitive literal text and prioritizes hits over context. `--context` counts adjacent segments within the requested interval, and `--limit` counts matching segments (default 20). `--full` removes only the text budget. When present, `full_argv` and `more_matches_argv` are argument arrays including the executable, not shell strings. They retain the selected source, interval, and output format. Export writes a private new file atomically and refuses any existing destination. Markdown uses millisecond timestamps; JSON uses the same `startMs` and `text` input schema. `--file-format` controls the file independently of stdout's `--format`.

The on-demand Skill installs no session hook. See [compatibility](docs/compatibility.md), [API research](docs/api-research.md), and the [capability ledger](docs/endpoints.yaml) for scope and evidence.

### History summary

`xyz-axi history summary --input <file>` summarizes only rows in an explicit local export. It reports distinct episode and podcast IDs, missing IDs, repeated ID occurrences after the first, and history coverage. Counts are not account totals; no listening duration or date is inferred. Partial or unknown coverage exits 1.

## Legacy snapshot compatibility

History commands can read existing 1.0.0 JSON snapshots produced by earlier `xyz-export` versions. See [compatibility](docs/compatibility.md) for details.

## License

[MIT](LICENSE) © 2026 SueBwj.
