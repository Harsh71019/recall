use std::collections::BTreeMap;

use recall_scheduler::DEFAULT_RETENTION_PERCENT;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};

use crate::StoreError;

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct TopicPolicy {
    pub topic: String,
    pub revision: i32,
    pub retention_percent: Option<i16>,
    pub family: Option<String>,
    pub interleave: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdatePolicy {
    pub topic: String,
    pub expected_revision: i32,
    pub retention_percent: Option<i16>,
    pub family: Option<String>,
    pub interleave: bool,
}

pub async fn list(pool: &PgPool) -> Result<Vec<TopicPolicy>, StoreError> {
    Ok(sqlx::query_as(
        "SELECT i.topic,coalesce(p.revision,0) AS revision,p.retention_percent,p.family,
                coalesce(p.interleave,true) AS interleave
         FROM (SELECT DISTINCT topic FROM review_item) i
         LEFT JOIN review_topic_current p ON p.topic=i.topic
         ORDER BY lower(i.topic),i.topic",
    )
    .fetch_all(pool)
    .await?)
}

pub async fn update(pool: &PgPool, policy: UpdatePolicy) -> Result<TopicPolicy, StoreError> {
    let next = policy
        .expected_revision
        .checked_add(1)
        .ok_or(StoreError::Conflict)?;
    let saved = sqlx::query_as(
        "INSERT INTO review_topic_policy(topic,revision,retention_percent,family,interleave)
         SELECT $1,$2,$3,$4,$5
         WHERE coalesce((SELECT revision FROM review_topic_current WHERE topic=$1),0)=$2-1
           AND EXISTS(SELECT FROM review_item WHERE topic=$1)
         ON CONFLICT DO NOTHING
         RETURNING topic,revision,retention_percent,family,interleave",
    )
    .bind(&policy.topic)
    .bind(next)
    .bind(policy.retention_percent)
    .bind(&policy.family)
    .bind(policy.interleave)
    .fetch_optional(pool)
    .await?;
    if let Some(saved) = saved {
        return Ok(saved);
    }
    let latest: TopicPolicy = sqlx::query_as(
        "SELECT topic,revision,retention_percent,family,interleave FROM review_topic_current WHERE topic=$1",
    ).bind(&policy.topic).fetch_optional(pool).await?.ok_or(StoreError::Missing)?;
    if latest.revision == next
        && latest.retention_percent == policy.retention_percent
        && latest.family == policy.family
        && latest.interleave == policy.interleave
    {
        Ok(latest)
    } else {
        Err(StoreError::Conflict)
    }
}

pub(crate) async fn target(
    connection: &mut PgConnection,
    topic: &str,
    cached_revision: Option<i32>,
) -> Result<(i32, i16), StoreError> {
    let policy: Option<(i32, Option<i16>)> = match cached_revision {
        Some(0) => None,
        Some(revision) => Some(sqlx::query_as(
            "SELECT revision,retention_percent FROM review_topic_policy WHERE topic=$1 AND revision=$2",
        ).bind(topic).bind(revision).fetch_optional(connection).await?.ok_or(StoreError::Conflict)?),
        None => sqlx::query_as("SELECT revision,retention_percent FROM review_topic_current WHERE topic=$1")
            .bind(topic).fetch_optional(connection).await?,
    };
    let (revision, target) = policy.unwrap_or((0, None));
    Ok((revision, target.unwrap_or(DEFAULT_RETENTION_PERCENT)))
}

pub(crate) async fn last_topics(
    connection: &mut PgConnection,
) -> Result<BTreeMap<String, String>, StoreError> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT DISTINCT ON (p.family) p.family,p.topic
         FROM review_topic_current p JOIN review_item i ON i.topic=p.topic
         JOIN card_state s ON s.item_id=i.id
         WHERE p.interleave AND p.family IS NOT NULL AND s.last_review_at IS NOT NULL
         ORDER BY p.family,s.last_review_at DESC,i.id DESC",
    )
    .fetch_all(connection)
    .await?;
    Ok(rows.into_iter().collect())
}
