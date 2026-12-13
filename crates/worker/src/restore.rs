//! Monthly restore verification.
//!
//! Runs a restore command that puts the latest backup into a scratch PostgreSQL
//! (pgBackRest in production), then checks the copy against the live database:
//! every migration in the copy is applied identically in live, and for each
//! append-only table the rows older than the allowed lag hash to the same value in
//! both. A mismatch means the backup is stale, incomplete or damaged. The result is
//! stored in `restore_check` and failures are posted to a Home Assistant webhook.

use std::{env, process::Stdio, time::Duration};

use reqwest::{Client, Url};
use serde::Serialize;
use serde_json::json;
use sqlx::{PgPool, postgres::PgPoolOptions};
use tokio::{io::AsyncReadExt, process::Command};

/// Append-only tables, their key and the column that says when a row was written.
/// `true` marks epoch-millisecond columns; `false` marks timestamptz.
const TABLES: &[(&str, &str, &str, bool)] = &[
    ("review_item", "id", "created_at", true),
    ("review_event", "client_id", "reviewed_at", true),
    ("review_image", "id", "created_at", true),
    ("practice_attempt", "block_id", "recorded_at", true),
    ("study_session", "id", "recorded_at", true),
    ("attention_session", "id", "recorded_at", true),
    ("battery_assessment", "id", "recorded_at", true),
    ("health_import", "payload_hash", "imported_at", false),
];

const COMMAND_TIMEOUT: Duration = Duration::from_secs(4 * 3600);
const OUTPUT_LIMIT: usize = 4000;

pub struct Config {
    restore_command: String,
    cleanup_command: Option<String>,
    restored_url: String,
    max_lag_hours: i64,
    webhook: Option<Url>,
}

impl Config {
    /// `None` when no restore command is configured, so scheduled checks are off.
    pub fn from_env() -> Result<Option<Self>, String> {
        let Some(restore_command) = env::var("RECALL_RESTORE_COMMAND")
            .ok()
            .filter(|value| !value.trim().is_empty())
        else {
            return Ok(None);
        };
        let restored_url = env::var("RECALL_RESTORE_DATABASE_URL").map_err(|_| {
            "RECALL_RESTORE_DATABASE_URL must point at the restored scratch database".to_owned()
        })?;
        let max_lag_hours = match env::var("RECALL_RESTORE_MAX_LAG_HOURS") {
            Ok(value) => value
                .parse()
                .ok()
                .filter(|hours| (1..=24 * 14).contains(hours))
                .ok_or("RECALL_RESTORE_MAX_LAG_HOURS must be between 1 and 336")?,
            Err(_) => 26,
        };
        let webhook = env::var("RECALL_HA_WEBHOOK_URL")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .map(|value| {
                Url::parse(&value)
                    .ok()
                    .filter(|url| {
                        matches!(url.scheme(), "http" | "https") && url.host_str().is_some()
                    })
                    .ok_or("RECALL_HA_WEBHOOK_URL must be an http or https URL".to_owned())
            })
            .transpose()?;
        Ok(Some(Self {
            restore_command,
            cleanup_command: env::var("RECALL_RESTORE_CLEANUP_COMMAND")
                .ok()
                .filter(|value| !value.trim().is_empty()),
            restored_url,
            max_lag_hours,
            webhook,
        }))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TableCheck {
    table: &'static str,
    rows: i64,
    restored_rows: i64,
    matches: bool,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    #[serde(skip_serializing_if = "Option::is_none")]
    failure: Option<String>,
    cutoff_ms: i64,
    migrations: usize,
    tables: Vec<TableCheck>,
    #[serde(skip_serializing_if = "String::is_empty")]
    restore_output: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    cleanup_output: String,
}

/// Whether a scheduled check is due: monthly, or a day after a failed or interrupted check.
pub async fn due(pool: &PgPool) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT NOT EXISTS (SELECT FROM restore_check
           WHERE started_at > now() - CASE WHEN status='passed' THEN interval '30 days' ELSE interval '1 day' END)",
    )
    .fetch_one(pool)
    .await
}

/// Runs one check, records it and alerts on failure. Returns whether it passed.
pub async fn run(pool: &PgPool, config: &Config) -> Result<bool, Box<dyn std::error::Error>> {
    let id: sqlx::types::Uuid = sqlx::query_scalar(
        "INSERT INTO restore_check (id, started_at, status) VALUES (gen_random_uuid(), now(), 'running') RETURNING id",
    )
    .fetch_one(pool)
    .await?;
    let mut report = Report {
        cutoff_ms: sqlx::query_scalar(
            "SELECT (extract(epoch FROM now() - make_interval(hours => $1::int)) * 1000)::bigint",
        )
        .bind(config.max_lag_hours as i32)
        .fetch_one(pool)
        .await?,
        ..Report::default()
    };
    let outcome = verify(pool, config, &mut report).await;
    if let Some(cleanup) = &config.cleanup_command {
        match shell(cleanup).await {
            Ok(output) => report.cleanup_output = output,
            Err(error) => report.cleanup_output = format!("cleanup failed: {error}"),
        }
    }
    if let Err(error) = &outcome {
        report.failure = Some(error.clone());
    }
    let passed = outcome.is_ok();
    sqlx::query("UPDATE restore_check SET finished_at=now(), status=$2, report=$3 WHERE id=$1")
        .bind(id)
        .bind(if passed { "passed" } else { "failed" })
        .bind(sqlx::types::Json(&report))
        .execute(pool)
        .await?;
    if !passed {
        let message = format!(
            "Recall restore check failed: {}",
            report.failure.as_deref().unwrap_or("unknown error")
        );
        eprintln!("{message}");
        if let Some(webhook) = &config.webhook {
            if let Err(error) = alert(webhook, &message).await {
                eprintln!("Restore alert could not be sent: {error}");
            }
        }
    }
    Ok(passed)
}

async fn verify(pool: &PgPool, config: &Config, report: &mut Report) -> Result<(), String> {
    report.restore_output = shell(&config.restore_command)
        .await
        .map_err(|error| format!("restore command: {error}"))?;
    let restored = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(30))
        .connect(&config.restored_url)
        .await
        .map_err(|error| format!("could not connect to the restored database: {error}"))?;
    let result = compare(pool, &restored, report).await;
    restored.close().await;
    result
}

async fn compare(live: &PgPool, restored: &PgPool, report: &mut Report) -> Result<(), String> {
    let database = |error: sqlx::Error| format!("query failed: {error}");
    let migrations =
        "SELECT version, checksum FROM _sqlx_migrations WHERE success ORDER BY version";
    let restored_migrations: Vec<(i64, Vec<u8>)> = sqlx::query_as(migrations)
        .fetch_all(restored)
        .await
        .map_err(database)?;
    let live_migrations: Vec<(i64, Vec<u8>)> = sqlx::query_as(migrations)
        .fetch_all(live)
        .await
        .map_err(database)?;
    if restored_migrations.is_empty() {
        return Err("the restored database has no applied migrations".into());
    }
    if let Some((version, _)) = restored_migrations
        .iter()
        .find(|migration| !live_migrations.contains(migration))
    {
        return Err(format!(
            "migration {version} in the backup differs from live"
        ));
    }
    report.migrations = restored_migrations.len();

    let mut mismatched = Vec::new();
    for &(table, key, written, millis) in TABLES {
        let cutoff = if millis {
            "$1".to_owned()
        } else {
            "to_timestamp($1 / 1000.0)".to_owned()
        };
        let Some(columns) = shared_columns(live, restored, table).await? else {
            // A table newer than the backup is fine only if nothing in it is old
            // enough that the backup should hold it.
            let rows: i64 = sqlx::query_scalar(&format!(
                "SELECT count(*) FROM {table} WHERE {written} < {cutoff}"
            ))
            .bind(report.cutoff_ms)
            .fetch_one(live)
            .await
            .map_err(database)?;
            if rows > 0 {
                mismatched.push(format!(
                    "{table} (missing from the backup, {rows} rows expected)"
                ));
            }
            report.tables.push(TableCheck {
                table,
                rows,
                restored_rows: 0,
                matches: rows == 0,
            });
            continue;
        };
        if columns.is_empty() {
            continue;
        }
        let row = columns
            .iter()
            .map(|column| format!("{column}::text"))
            .collect::<Vec<_>>()
            .join(",");
        // Row text is built from the columns both databases have, so later migrations
        // that add columns do not count as a difference.
        let sql = format!(
            "SELECT count(*), coalesce(md5(string_agg(md5(concat_ws(chr(31), {row})), '' ORDER BY {key}::text)), '')
             FROM {table} WHERE {written} < {cutoff}"
        );
        let (rows, live_hash): (i64, String) = sqlx::query_as(&sql)
            .bind(report.cutoff_ms)
            .fetch_one(live)
            .await
            .map_err(database)?;
        let (restored_rows, restored_hash): (i64, String) = sqlx::query_as(&sql)
            .bind(report.cutoff_ms)
            .fetch_one(restored)
            .await
            .map_err(database)?;
        let matches = rows == restored_rows && live_hash == restored_hash;
        if !matches {
            mismatched.push(if rows == restored_rows {
                format!("{table} (row contents differ)")
            } else {
                format!("{table} (backup has {restored_rows} of {rows} rows)")
            });
        }
        report.tables.push(TableCheck {
            table,
            rows,
            restored_rows,
            matches,
        });
    }
    if mismatched.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "rows older than the allowed lag differ in {}",
            mismatched.join(", ")
        ))
    }
}

/// Columns present in both databases, quoted, in live column order; `None` when
/// the table exists in live but not in the restored database.
async fn shared_columns(
    live: &PgPool,
    restored: &PgPool,
    table: &str,
) -> Result<Option<Vec<String>>, String> {
    let sql = "SELECT column_name::text FROM information_schema.columns
               WHERE table_schema='public' AND table_name=$1 ORDER BY ordinal_position";
    let database = |error: sqlx::Error| format!("query failed: {error}");
    let live_columns: Vec<String> = sqlx::query_scalar(sql)
        .bind(table)
        .fetch_all(live)
        .await
        .map_err(database)?;
    let restored_columns: Vec<String> = sqlx::query_scalar(sql)
        .bind(table)
        .fetch_all(restored)
        .await
        .map_err(database)?;
    if !live_columns.is_empty() && restored_columns.is_empty() {
        return Ok(None);
    }
    Ok(Some(
        live_columns
            .into_iter()
            .filter(|column| restored_columns.contains(column))
            .map(|column| format!("\"{}\"", column.replace('"', "\"\"")))
            .collect(),
    ))
}

/// Runs a configured command with `sh -c`, returning the end of its combined output.
async fn shell(command: &str) -> Result<String, String> {
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(command)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| error.to_string())?;
    let (mut stdout, mut stderr) = (
        child.stdout.take().expect("piped"),
        child.stderr.take().expect("piped"),
    );
    let collect = async {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let _ = tokio::join!(stdout.read_to_end(&mut out), stderr.read_to_end(&mut err));
        out.extend_from_slice(&err);
        (child.wait().await, out)
    };
    let (status, output) = tokio::time::timeout(COMMAND_TIMEOUT, collect)
        .await
        .map_err(|_| "timed out after 4 hours".to_owned())?;
    let text = String::from_utf8_lossy(&output);
    let start = text
        .char_indices()
        .rev()
        .nth(OUTPUT_LIMIT)
        .map_or(0, |(index, _)| index);
    let tail = text[start..].trim().to_owned();
    match status {
        Ok(status) if status.success() => Ok(tail),
        Ok(status) => Err(format!(
            "exited with {status}: {}",
            tail.lines().last().unwrap_or("")
        )),
        Err(error) => Err(error.to_string()),
    }
}

async fn alert(webhook: &Url, message: &str) -> Result<(), reqwest::Error> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .build()?
        .post(webhook.clone())
        .json(&json!({ "title": "Recall backup", "message": message, "source": "recall-worker" }))
        .send()
        .await?
        .error_for_status()?;
    Ok(())
}
