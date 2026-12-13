//! Imports: Anki cards with their review history, and DSA solve history.

use chrono::NaiveDate;
use recall_import::{Card, Kind};
use recall_scheduler::{Grade, MemoryState};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{StoreError, fsrs_models, now_ms, review_topics};

const MAX_TOPIC: usize = 120;

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnkiSummary {
    pub imported: usize,
    pub with_history: usize,
    pub reviews: usize,
    pub already_imported: usize,
    pub suspended_skipped: usize,
    pub too_long: usize,
    pub empty: usize,
}

fn topic(deck: &str) -> String {
    let deck = deck.trim();
    let deck = if deck.is_empty() { "Anki" } else { deck };
    deck.chars()
        .take(MAX_TOPIC)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Saves parsed Anki cards. Review history becomes ordinary review events scheduled
/// by the active FSRS model, so retention, calibration and the optimizer can use it.
/// Each event's `previous_due_at` is Anki's own due date, which decides whether the
/// review counted as a due review.
pub async fn anki(
    pool: &PgPool,
    cards: Vec<Card>,
    empty: usize,
    include_suspended: bool,
) -> Result<AnkiSummary, StoreError> {
    let mut summary = AnkiSummary {
        empty,
        ..Default::default()
    };
    let now = now_ms();
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT model_id FROM fsrs_active WHERE singleton FOR SHARE")
        .execute(&mut *tx)
        .await?;
    let model = fsrs_models::active(&mut tx).await?;
    let scheduler = model.scheduler()?;
    for card in cards {
        if card.suspended && !include_suspended {
            summary.suspended_skipped += 1;
            continue;
        }
        if card.front.chars().count() > 8000
            || card.back.chars().count() > 16000
            || card.front.contains('\0')
            || card.back.contains('\0')
        {
            summary.too_long += 1;
            continue;
        }
        let topic = topic(&card.deck);
        let reviews: Vec<_> = card
            .reviews
            .iter()
            .filter(|review| review.reviewed_at <= now)
            .collect();
        let created_at = reviews.first().map_or(now, |review| review.reviewed_at);
        let id = Uuid::new_v4();
        let inserted = sqlx::query(
            "INSERT INTO review_item (id,topic,kind,front,back,created_at,import_key) VALUES ($1,$2,$3,$4,$5,$6,$7)
             ON CONFLICT (import_key) DO NOTHING",
        )
        .bind(id).bind(&topic).bind(match card.kind { Kind::Basic => "basic", Kind::Cloze => "cloze" })
        .bind(&card.front).bind(&card.back).bind(created_at).bind(&card.key)
        .execute(&mut *tx).await?.rows_affected();
        if inserted == 0 {
            summary.already_imported += 1;
            continue;
        }
        summary.imported += 1;
        let (policy_revision, target) = review_topics::target(&mut tx, &topic, None).await?;
        let mut memory: Option<MemoryState> = None;
        let mut last_review_at: Option<i64> = None;
        let mut previous_due_at = created_at;
        let mut due_at = now;
        for (index, review) in reviews.iter().enumerate() {
            let grade =
                Grade::try_from(i16::from(review.grade)).map_err(|_| StoreError::Conflict)?;
            let next = scheduler
                .schedule_due(memory, last_review_at, review.reviewed_at, grade, target)
                .map_err(fsrs_models::scheduler_error)?;
            sqlx::query(
                "INSERT INTO review_event
                 (client_id,item_id,revision,grade,reviewed_at,previous_due_at,due_at,elapsed_days,stability,difficulty,fsrs_version,params_id,retention_percent,topic_policy_revision)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)",
            )
            .bind(Uuid::new_v4()).bind(id).bind(index as i32 + 1).bind(i16::from(review.grade))
            .bind(review.reviewed_at).bind(previous_due_at).bind(next.due_at).bind(next.elapsed_days as i32)
            .bind(next.memory.stability).bind(next.memory.difficulty)
            .bind(recall_scheduler::MODEL).bind(&model.id).bind(target).bind(policy_revision)
            .execute(&mut *tx).await?;
            memory = Some(next.memory);
            last_review_at = Some(review.reviewed_at);
            previous_due_at = review.anki_due_at;
            due_at = next.due_at;
        }
        if !reviews.is_empty() {
            summary.with_history += 1;
            summary.reviews += reviews.len();
        }
        sqlx::query(
            "INSERT INTO card_state (item_id,due_at,last_review_at,stability,difficulty,revision) VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id).bind(due_at).bind(last_review_at)
        .bind(memory.map(|memory| memory.stability)).bind(memory.map(|memory| memory.difficulty))
        .bind(reviews.len() as i32)
        .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(summary)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DsaImport {
    pub source: String,
    pub solves: Vec<Solve>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Solve {
    pub problem: String,
    pub url: Option<String>,
    pub day: NaiveDate,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DsaSummary {
    pub imported: usize,
    pub already_imported: usize,
}

/// Records each past solve as a problem session on its day. Assistance and familiarity
/// are unknown, so these count as coverage only until a scored attempt exists.
pub async fn dsa(pool: &PgPool, input: DsaImport, zone: &str) -> Result<DsaSummary, StoreError> {
    let mut summary = DsaSummary::default();
    let mut tx = pool.begin().await?;
    let source: i64 = sqlx::query_scalar(
        "WITH new AS (INSERT INTO learning_source(title) VALUES ($1) ON CONFLICT (title) DO NOTHING RETURNING id)
         SELECT id FROM new UNION ALL SELECT id FROM learning_source WHERE title=$1 LIMIT 1",
    )
    .bind(&input.source).fetch_one(&mut *tx).await?;
    for solve in input.solves {
        let locator = solve.url.clone().unwrap_or_else(|| solve.problem.clone());
        let key = format!("dsa:{}:{}", solve.problem.trim().to_lowercase(), solve.day);
        let inserted = sqlx::query(
            "INSERT INTO study_session (id,source_id,goal_id,locator,kind,minutes,first_attempt,recorded_at,import_key)
             VALUES ($1,$2,NULL,$3,'problem',NULL,'',
                     (extract(epoch FROM ($4::date + time '12:00') AT TIME ZONE $5) * 1000)::bigint,$6)
             ON CONFLICT (import_key) DO NOTHING",
        )
        .bind(Uuid::new_v4()).bind(source).bind(&locator).bind(solve.day).bind(zone).bind(&key)
        .execute(&mut *tx).await?.rows_affected();
        if inserted == 0 {
            summary.already_imported += 1;
        } else {
            summary.imported += 1;
        }
    }
    tx.commit().await?;
    Ok(summary)
}
