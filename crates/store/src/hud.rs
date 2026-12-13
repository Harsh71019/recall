use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, Utc};
use recall_scheduler::MemoryState;
use serde::Serialize;
use sqlx::PgPool;

use crate::{StoreError, automation, fsrs_models};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hud {
    version: u8,
    day: NaiveDate,
    generated_at: DateTime<Utc>,
    due_reviews: usize,
    fading_cards: usize,
    battery: Battery,
    /// False on rest days of the battery schedule.
    battery_day: bool,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
enum BatteryStatus {
    #[default]
    NotStarted,
    InProgress,
    Complete,
    EndedEarly,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Battery {
    status: BatteryStatus,
    completed_tests: i16,
    total_tests: u8,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Topic {
    study_cards: usize,
    reviewed_cards: usize,
    average_recall: Option<f64>,
}

#[derive(Serialize)]
pub struct Home {
    #[serde(flatten)]
    hud: Hud,
    topics: BTreeMap<String, Topic>,
}

#[derive(sqlx::FromRow)]
struct Card {
    topic: String,
    due_at: i64,
    last_review_at: Option<i64>,
    stability: Option<f32>,
    difficulty: Option<f32>,
}

pub async fn snapshot(
    pool: &PgPool,
    day: NaiveDate,
    now: DateTime<Utc>,
) -> Result<Home, StoreError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await?;
    let run: Option<(i16, bool, bool)> = sqlx::query_as(
        "SELECT completed_stages,completed_at IS NOT NULL,ended_at IS NOT NULL
         FROM guided_battery_run WHERE context->>'day'=$1
         ORDER BY (completed_at IS NOT NULL) DESC,(ended_at IS NULL) DESC,created_at DESC,id DESC LIMIT 1",
    ).bind(day.to_string()).fetch_optional(&mut *tx).await?;
    let battery = Battery {
        status: match run {
            Some((_, true, _)) => BatteryStatus::Complete,
            Some((_, _, true)) => BatteryStatus::EndedEarly,
            Some(_) => BatteryStatus::InProgress,
            None => BatteryStatus::NotStarted,
        },
        completed_tests: run.map_or(0, |entry| entry.0),
        total_tests: 3,
    };
    let cards: Vec<Card> = sqlx::query_as(
        "SELECT i.topic,s.due_at,s.last_review_at,s.stability,s.difficulty
         FROM card_state s JOIN review_item i ON i.id=s.item_id",
    )
    .fetch_all(&mut *tx)
    .await?;
    let scheduler = fsrs_models::active(&mut tx).await?.scheduler()?;
    tx.commit().await?;
    let battery_day = automation::is_battery_day(&automation::battery_days(pool).await?, day);

    let mut hud = Hud {
        version: 1,
        day,
        generated_at: now,
        due_reviews: 0,
        fading_cards: 0,
        battery,
        battery_day,
    };
    let mut topics: BTreeMap<String, (Topic, f64)> = BTreeMap::new();
    let epoch = now.timestamp_millis();
    for card in cards {
        let (topic, sum) = topics.entry(card.topic).or_default();
        topic.study_cards += 1;
        hud.due_reviews += usize::from(card.due_at <= epoch);
        if let (Some(last), Some(stability), Some(difficulty)) =
            (card.last_review_at, card.stability, card.difficulty)
        {
            let recall = scheduler.retrievability(
                MemoryState {
                    stability,
                    difficulty,
                },
                last,
                epoch,
            );
            if recall.is_finite() {
                hud.fading_cards += usize::from(recall < 0.8);
                topic.reviewed_cards += 1;
                *sum += recall;
            }
        }
    }
    let topics = topics
        .into_iter()
        .map(|(name, (mut topic, sum))| {
            topic.average_recall =
                (topic.reviewed_cards > 0).then(|| sum / topic.reviewed_cards as f64);
            (name, topic)
        })
        .collect();
    Ok(Home { hud, topics })
}

impl Home {
    pub fn due_reviews(&self) -> usize {
        self.hud.due_reviews
    }

    pub fn fading_cards(&self) -> usize {
        self.hud.fading_cards
    }

    pub fn battery_day(&self) -> bool {
        self.hud.battery_day
    }

    /// Whether today's battery was completed or deliberately ended.
    pub fn battery_finished(&self) -> bool {
        matches!(
            self.hud.battery.status,
            BatteryStatus::Complete | BatteryStatus::EndedEarly
        )
    }

    pub fn into_hud(self) -> Hud {
        self.hud
    }
}
