//! Weekly synthesis report (PLAN §8): sources covered, delayed recall and
//! application attempts for one Monday-to-Sunday week in the study time zone.

use chrono::{Datelike, Duration, NaiveDate};
use recall_stats::wilson_95;
use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

use crate::StoreError;

/// Converts a local calendar day at midnight in `$zone` to epoch milliseconds.
const DAY_MS: &str = "(extract(epoch FROM ($DAY::date)::timestamp AT TIME ZONE $3) * 1000)::bigint";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    week_start: NaiveDate,
    week_end: NaiveDate,
    sources: Vec<SourceWeek>,
    topics: Vec<TopicWeek>,
    goals: Vec<GoalWeek>,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct SourceWeek {
    title: String,
    sessions: i64,
    minutes: Option<i64>,
    kinds: Vec<String>,
    /// Most recent locators first: a bookmark alone supports a coverage claim.
    locators: Vec<String>,
    recall_answered: i64,
    application_answered: i64,
    /// Answers whose owner-confirmed grade met every criterion.
    confirmed_all_met: i64,
    /// Answers with no owner-confirmed grade yet.
    unconfirmed: i64,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct TopicWeekRow {
    topic: String,
    due_reviews: i64,
    recalled: i64,
    cards_added: i64,
    awaiting_first_check: i64,
    total_due_reviews: i64,
    total_recalled: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopicWeek {
    #[serde(flatten)]
    counts: TopicWeekRow,
    /// All-time retention interval, shown only after 30 due reviews (§5.1).
    retention_95: Option<[f64; 2]>,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Attempt {
    id: Uuid,
    task: String,
    kind: String,
    assistance: String,
    outcome: String,
    recorded_at: i64,
    criteria_met: Option<i32>,
    criteria_total: Option<i32>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalWeek {
    goal: String,
    attempts: Vec<Attempt>,
    repeated_practice: usize,
    fresh_tasks: usize,
    fresh_unaided_completed: usize,
}

pub fn week_containing(day: NaiveDate) -> NaiveDate {
    day - Duration::days(i64::from(day.weekday().num_days_from_monday()))
}

fn bounds(sql: &str) -> String {
    sql.replace("$START", &DAY_MS.replace("$DAY", "$1"))
        .replace("$END", &DAY_MS.replace("$DAY", "$2"))
}

pub async fn report(pool: &PgPool, day: NaiveDate, zone: &str) -> Result<Report, StoreError> {
    let week_start = week_containing(day);
    let next_week = week_start + Duration::days(7);
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await?;

    let sources: Vec<SourceWeek> = sqlx::query_as(&bounds(
        "WITH sessions AS (
           SELECT s.* FROM study_session s WHERE s.recorded_at >= $START AND s.recorded_at < $END
         ), answers AS (
           SELECT ss.source_id, q.kind,
                  (SELECT r.verdicts FROM study_grade_resolution r
                   WHERE r.question_id = a.question_id ORDER BY r.revision DESC LIMIT 1) AS confirmed
           FROM study_question_attempt a
           JOIN study_question q ON q.id = a.question_id
           JOIN study_session ss ON ss.id = a.session_id
           WHERE a.submitted_at >= ($1::date)::timestamp AT TIME ZONE $3
             AND a.submitted_at < ($2::date)::timestamp AT TIME ZONE $3
         ), sources AS (
           SELECT source_id FROM sessions UNION SELECT source_id FROM answers
         )
         SELECT l.title,
                (SELECT count(*) FROM sessions s WHERE s.source_id = l.id) AS sessions,
                (SELECT sum(minutes)::bigint FROM sessions s WHERE s.source_id = l.id) AS minutes,
                coalesce((SELECT array_agg(DISTINCT kind) FROM sessions s WHERE s.source_id = l.id), '{}') AS kinds,
                coalesce((SELECT array_agg(locator ORDER BY recorded_at DESC) FROM sessions s
                          WHERE s.source_id = l.id AND btrim(locator) <> ''), '{}') AS locators,
                (SELECT count(*) FROM answers a WHERE a.source_id = l.id AND a.kind = 'recall') AS recall_answered,
                (SELECT count(*) FROM answers a WHERE a.source_id = l.id AND a.kind = 'application') AS application_answered,
                (SELECT count(*) FROM answers a WHERE a.source_id = l.id AND a.confirmed IS NOT NULL
                   AND 'met' = ALL(a.confirmed)) AS confirmed_all_met,
                (SELECT count(*) FROM answers a WHERE a.source_id = l.id AND a.confirmed IS NULL) AS unconfirmed
         FROM learning_source l JOIN sources ON sources.source_id = l.id
         ORDER BY lower(l.title)",
    ))
    .bind(week_start).bind(next_week).bind(zone)
    .fetch_all(&mut *tx).await?;

    let topics: Vec<TopicWeekRow> = sqlx::query_as(&bounds(
        "WITH due AS (
           SELECT e.item_id, e.grade, e.reviewed_at FROM review_event e
           WHERE e.revision > 1 AND e.previous_due_at <= e.reviewed_at AND e.elapsed_days > 0
         ), counts AS (
           SELECT i.topic,
                  count(d.item_id) FILTER (WHERE d.reviewed_at >= $START AND d.reviewed_at < $END) AS due_reviews,
                  count(d.item_id) FILTER (WHERE d.reviewed_at >= $START AND d.reviewed_at < $END AND d.grade >= 2) AS recalled,
                  count(d.item_id) FILTER (WHERE d.reviewed_at < $END) AS total_due_reviews,
                  count(d.item_id) FILTER (WHERE d.reviewed_at < $END AND d.grade >= 2) AS total_recalled
           FROM review_item i LEFT JOIN due d ON d.item_id = i.id
           GROUP BY i.topic
         ), items AS (
           SELECT i.topic,
                  count(*) FILTER (WHERE i.created_at >= $START AND i.created_at < $END) AS cards_added,
                  count(*) FILTER (WHERE i.created_at < $END AND NOT EXISTS (
                    SELECT 1 FROM review_event e WHERE e.item_id = i.id AND e.reviewed_at < $END)) AS awaiting_first_check
           FROM review_item i GROUP BY i.topic
         )
         SELECT topic, due_reviews, recalled, cards_added, awaiting_first_check, total_due_reviews, total_recalled
         FROM counts JOIN items USING (topic)
         WHERE due_reviews > 0 OR cards_added > 0 OR awaiting_first_check > 0
         ORDER BY lower(topic), topic",
    ))
    .bind(week_start).bind(next_week).bind(zone)
    .fetch_all(&mut *tx).await?;

    let rows: Vec<(String, Attempt)> = sqlx::query_as::<_, GoalAttemptRow>(&bounds(
        "SELECT g.description AS goal, a.block_id AS id, b.task, a.kind, a.assistance, a.outcome, a.recorded_at,
                CASE WHEN sc.met IS NOT NULL THEN (SELECT count(*) FILTER (WHERE m) FROM unnest(sc.met) AS m)::int END AS criteria_met,
                cardinality(sc.met) AS criteria_total
         FROM practice_attempt a
         JOIN focus_block b ON b.id = a.block_id
         JOIN skill_goal g ON g.id = b.goal_id
         LEFT JOIN practice_score sc ON sc.block_id = a.block_id
         WHERE a.recorded_at >= $START AND a.recorded_at < $END
         ORDER BY lower(g.description), g.description, a.recorded_at",
    ))
    .bind(week_start).bind(next_week).bind(zone)
    .fetch_all(&mut *tx).await?
    .into_iter().map(GoalAttemptRow::split).collect();
    tx.commit().await?;

    let mut goals: Vec<GoalWeek> = Vec::new();
    for (goal, attempt) in rows {
        if goals.last().is_none_or(|last| last.goal != goal) {
            goals.push(GoalWeek {
                goal,
                attempts: Vec::new(),
                repeated_practice: 0,
                fresh_tasks: 0,
                fresh_unaided_completed: 0,
            });
        }
        let entry = goals.last_mut().expect("pushed above");
        // Only a first encounter with a fresh task counts toward independent application;
        // a hinted fresh attempt stays in the denominator.
        if attempt.kind == "Fresh task" {
            entry.fresh_tasks += 1;
            if attempt.assistance == "Unaided" && attempt.outcome == "Completed" {
                entry.fresh_unaided_completed += 1;
            }
        } else {
            entry.repeated_practice += 1;
        }
        entry.attempts.push(attempt);
    }

    Ok(Report {
        week_start,
        week_end: next_week - Duration::days(1),
        sources,
        topics: topics
            .into_iter()
            .map(|counts| TopicWeek {
                retention_95: wilson_95(
                    counts.total_recalled as u64,
                    counts.total_due_reviews as u64,
                ),
                counts,
            })
            .collect(),
        goals,
    })
}

#[derive(sqlx::FromRow)]
struct GoalAttemptRow {
    goal: String,
    #[sqlx(flatten)]
    attempt: Attempt,
}

impl GoalAttemptRow {
    fn split(self) -> (String, Attempt) {
        (self.goal, self.attempt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weeks_start_on_monday() {
        let monday = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        for offset in 0..7 {
            assert_eq!(week_containing(monday + Duration::days(offset)), monday);
        }
        assert_eq!(
            week_containing(monday - Duration::days(1)),
            monday - Duration::days(7)
        );
    }
}
