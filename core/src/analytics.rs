use anyhow::Result;
use serde::Serialize;
use sqlx::SqlitePool;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

fn count(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

pub struct RequestRecord<'a> {
    pub chat_id: Option<&'a str>,
    pub request_id: &'a str,
    pub provider: &'a str,
    pub model: &'a str,
    pub status: &'a str,
    pub error: Option<&'a str>,
    pub usage: crate::usage::Report,
    pub duration_ms: u64,
    pub rotations: u32,
}

pub async fn record(pool: &SqlitePool, record: RequestRecord<'_>) -> Result<()> {
    let error = record
        .error
        .map(|text| text.chars().take(600).collect::<String>());
    sqlx::query(
        "INSERT INTO token_requests
         (chat_id, request_id, ts, provider, model, status, error, input_tokens, output_tokens,
          cache_read_tokens, cache_write_tokens, reasoning_tokens, duration_ms, rotations)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(record.chat_id)
    .bind(record.request_id)
    .bind(now_ms())
    .bind(record.provider)
    .bind(record.model)
    .bind(record.status)
    .bind(error)
    .bind(count(record.usage.input))
    .bind(count(record.usage.output))
    .bind(count(record.usage.cache_read))
    .bind(count(record.usage.cache_write))
    .bind(count(record.usage.reasoning))
    .bind(count(u64::from(record.duration_ms)))
    .bind(i64::from(record.rotations))
    .execute(pool)
    .await?;
    Ok(())
}

pub struct WarpEventRecord<'a> {
    pub kind: &'a str,
    pub reason: Option<&'a str>,
    pub old_ip: Option<&'a str>,
    pub new_ip: Option<&'a str>,
    pub success: bool,
    pub attempts: i64,
    pub duration_ms: i64,
    pub message: Option<&'a str>,
}

pub async fn record_warp_event(pool: &SqlitePool, event: WarpEventRecord<'_>) -> Result<()> {
    let message = event
        .message
        .map(|text| text.chars().take(600).collect::<String>());
    sqlx::query(
        "INSERT INTO warp_events
         (ts, kind, reason, old_ip, new_ip, success, attempts, duration_ms, message)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(now_ms())
    .bind(event.kind)
    .bind(event.reason)
    .bind(event.old_ip)
    .bind(event.new_ip)
    .bind(i64::from(event.success))
    .bind(event.attempts)
    .bind(event.duration_ms)
    .bind(message)
    .execute(pool)
    .await?;
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    pub requests: i64,
    pub succeeded: i64,
    pub failed: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_write_tokens: i64,
    pub reasoning_tokens: i64,
    pub total_tokens: i64,
    pub rotations: i64,
    pub total_duration_ms: i64,
    pub avg_duration_ms: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayBucket {
    pub day: String,
    pub requests: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub reasoning_tokens: i64,
    pub total_tokens: i64,
    pub rotations: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelStat {
    pub provider: String,
    pub model: String,
    pub requests: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_write_tokens: i64,
    pub reasoning_tokens: i64,
    pub total_tokens: i64,
    pub rotations: i64,
    pub avg_duration_ms: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentRequest {
    pub id: i64,
    pub ts: i64,
    pub chat_id: Option<String>,
    pub provider: String,
    pub model: String,
    pub status: String,
    pub error: Option<String>,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_write_tokens: i64,
    pub reasoning_tokens: i64,
    pub duration_ms: i64,
    pub rotations: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WarpEvent {
    pub id: i64,
    pub ts: i64,
    pub kind: String,
    pub reason: Option<String>,
    pub old_ip: Option<String>,
    pub new_ip: Option<String>,
    pub success: bool,
    pub attempts: i64,
    pub duration_ms: i64,
    pub message: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub days: u32,
    pub since: i64,
    pub totals: Totals,
    pub daily: Vec<DayBucket>,
    pub models: Vec<ModelStat>,
    pub recent: Vec<RecentRequest>,
    pub warp_events: Vec<WarpEvent>,
}

pub async fn warp_events(pool: &SqlitePool, limit: u32) -> Result<Vec<WarpEvent>> {
    let limit = limit.clamp(1, 200);
    let rows: Vec<(
        i64,
        i64,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        i64,
        i64,
        i64,
        Option<String>,
    )> = sqlx::query_as(
        "SELECT id, ts, kind, reason, old_ip, new_ip, success, attempts, duration_ms, message
         FROM warp_events ORDER BY id DESC LIMIT ?",
    )
    .bind(i64::from(limit))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(id, ts, kind, reason, old_ip, new_ip, success, attempts, duration_ms, message)| {
                WarpEvent {
                    id,
                    ts,
                    kind,
                    reason,
                    old_ip,
                    new_ip,
                    success: success != 0,
                    attempts,
                    duration_ms,
                    message,
                }
            },
        )
        .collect())
}

pub async fn summary(pool: &SqlitePool, days: Option<u32>) -> Result<Summary> {
    let days = days.unwrap_or(30).min(3650);
    let since = if days == 0 {
        0
    } else {
        now_ms().saturating_sub(i64::from(days) * 86_400_000)
    };

    let totals_row: (i64, i64, i64, i64, i64, i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT COUNT(*),
                COALESCE(SUM(CASE WHEN status = 'ok' THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN status != 'ok' THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(input_tokens), 0),
                COALESCE(SUM(output_tokens), 0),
                COALESCE(SUM(cache_read_tokens), 0),
                COALESCE(SUM(cache_write_tokens), 0),
                COALESCE(SUM(reasoning_tokens), 0),
                COALESCE(SUM(rotations), 0),
                COALESCE(SUM(duration_ms), 0)
         FROM token_requests WHERE ts >= ?",
    )
    .bind(since)
    .fetch_one(pool)
    .await?;
    let (
        requests,
        succeeded,
        failed,
        input_tokens,
        output_tokens,
        cache_read_tokens,
        cache_write_tokens,
        reasoning_tokens,
        rotations,
        total_duration_ms,
    ) = totals_row;
    let totals = Totals {
        requests,
        succeeded,
        failed,
        input_tokens,
        output_tokens,
        cache_read_tokens,
        cache_write_tokens,
        reasoning_tokens,
        total_tokens: input_tokens.saturating_add(output_tokens),
        rotations,
        total_duration_ms,
        avg_duration_ms: if requests > 0 {
            total_duration_ms / requests
        } else {
            0
        },
    };

    let daily_rows: Vec<(String, i64, i64, i64, i64, i64, i64, i64)> = sqlx::query_as(
        "SELECT date(ts / 1000, 'unixepoch', 'localtime') AS day,
                COUNT(*),
                COALESCE(SUM(input_tokens), 0),
                COALESCE(SUM(output_tokens), 0),
                COALESCE(SUM(cache_read_tokens), 0),
                COALESCE(SUM(reasoning_tokens), 0),
                COALESCE(SUM(input_tokens + output_tokens), 0),
                COALESCE(SUM(rotations), 0)
         FROM token_requests WHERE ts >= ?
         GROUP BY day ORDER BY day",
    )
    .bind(since)
    .fetch_all(pool)
    .await?;
    let daily = daily_rows
        .into_iter()
        .map(
            |(
                day,
                requests,
                input_tokens,
                output_tokens,
                cache_read_tokens,
                reasoning_tokens,
                total_tokens,
                rotations,
            )| DayBucket {
                day,
                requests,
                input_tokens,
                output_tokens,
                cache_read_tokens,
                reasoning_tokens,
                total_tokens,
                rotations,
            },
        )
        .collect();

    let model_rows: Vec<(
        String,
        String,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
    )> = sqlx::query_as(
        "SELECT provider, model, COUNT(*),
                COALESCE(SUM(input_tokens), 0),
                COALESCE(SUM(output_tokens), 0),
                COALESCE(SUM(cache_read_tokens), 0),
                COALESCE(SUM(cache_write_tokens), 0),
                COALESCE(SUM(reasoning_tokens), 0),
                COALESCE(SUM(input_tokens + output_tokens), 0),
                COALESCE(SUM(rotations), 0),
                COALESCE(SUM(duration_ms), 0)
         FROM token_requests WHERE ts >= ?
         GROUP BY provider, model
         ORDER BY COALESCE(SUM(input_tokens + output_tokens), 0) DESC, COUNT(*) DESC",
    )
    .bind(since)
    .fetch_all(pool)
    .await?;
    let models = model_rows
        .into_iter()
        .map(
            |(
                provider,
                model,
                requests,
                input_tokens,
                output_tokens,
                cache_read_tokens,
                cache_write_tokens,
                reasoning_tokens,
                total_tokens,
                rotations,
                duration_ms,
            )| ModelStat {
                provider,
                model,
                requests,
                input_tokens,
                output_tokens,
                cache_read_tokens,
                cache_write_tokens,
                reasoning_tokens,
                total_tokens,
                rotations,
                avg_duration_ms: if requests > 0 {
                    duration_ms / requests
                } else {
                    0
                },
            },
        )
        .collect();

    let recent_rows: Vec<(
        i64,
        i64,
        Option<String>,
        String,
        String,
        String,
        Option<String>,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
    )> = sqlx::query_as(
        "SELECT id, ts, chat_id, provider, model, status, error, input_tokens, output_tokens,
                cache_read_tokens, cache_write_tokens, reasoning_tokens, duration_ms, rotations
         FROM token_requests WHERE ts >= ? ORDER BY ts DESC, id DESC LIMIT 50",
    )
    .bind(since)
    .fetch_all(pool)
    .await?;
    let recent = recent_rows
        .into_iter()
        .map(
            |(
                id,
                ts,
                chat_id,
                provider,
                model,
                status,
                error,
                input_tokens,
                output_tokens,
                cache_read_tokens,
                cache_write_tokens,
                reasoning_tokens,
                duration_ms,
                rotations,
            )| RecentRequest {
                id,
                ts,
                chat_id,
                provider,
                model,
                status,
                error,
                input_tokens,
                output_tokens,
                cache_read_tokens,
                cache_write_tokens,
                reasoning_tokens,
                duration_ms,
                rotations,
            },
        )
        .collect();

    Ok(Summary {
        days,
        since,
        totals,
        daily,
        models,
        recent,
        warp_events: warp_events(pool, 30).await?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn records_requests_and_warp_events_for_the_dashboard() {
        let dir = tempfile::tempdir().unwrap();
        let pool = crate::store::open(&dir.path().join("workspace.sqlite3"))
            .await
            .unwrap();
        record(
            &pool,
            RequestRecord {
                chat_id: Some("chat-1"),
                request_id: "req-1",
                provider: "opencode",
                model: "deepseek-v4.1-flash-free",
                status: "ok",
                error: None,
                usage: crate::usage::Report {
                    input: 120,
                    output: 30,
                    cache_read: 40,
                    cache_write: 0,
                    reasoning: 12,
                },
                duration_ms: 1500,
                rotations: 2,
            },
        )
        .await
        .unwrap();
        record(
            &pool,
            RequestRecord {
                chat_id: None,
                request_id: "req-2",
                provider: "anthropic",
                model: "claude-sonnet-5-5",
                status: "error",
                error: Some("boom"),
                usage: crate::usage::Report::default(),
                duration_ms: 500,
                rotations: 0,
            },
        )
        .await
        .unwrap();
        record_warp_event(
            &pool,
            WarpEventRecord {
                kind: "rotate",
                reason: Some("free-limit"),
                old_ip: Some("104.28.1.1"),
                new_ip: Some("104.28.2.2"),
                success: true,
                attempts: 1,
                duration_ms: 4200,
                message: Some("New WARP egress IP 104.28.2.2"),
            },
        )
        .await
        .unwrap();

        let summary = summary(&pool, Some(30)).await.unwrap();
        assert_eq!(summary.totals.requests, 2);
        assert_eq!(summary.totals.succeeded, 1);
        assert_eq!(summary.totals.failed, 1);
        assert_eq!(summary.totals.input_tokens, 120);
        assert_eq!(summary.totals.output_tokens, 30);
        assert_eq!(summary.totals.total_tokens, 150);
        assert_eq!(summary.totals.reasoning_tokens, 12);
        assert_eq!(summary.totals.rotations, 2);
        assert_eq!(summary.totals.avg_duration_ms, 1000);
        assert_eq!(summary.daily.len(), 1);
        assert_eq!(summary.models.len(), 2);
        assert_eq!(summary.models[0].model, "deepseek-v4.1-flash-free");
        assert_eq!(summary.recent.len(), 2);
        assert_eq!(summary.warp_events.len(), 1);
        assert!(summary.warp_events[0].success);
        assert_eq!(
            summary.warp_events[0].new_ip.as_deref(),
            Some("104.28.2.2")
        );

        let empty = super::summary(&pool, Some(0)).await.unwrap();
        assert_eq!(empty.days, 0);
        assert_eq!(empty.totals.requests, 2);
    }
}
