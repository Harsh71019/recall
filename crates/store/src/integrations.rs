use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

use crate::StoreError;

#[derive(Clone, Copy)]
pub enum Scope {
    AppleHealth,
    Hud,
    StudyAgent,
}

impl Scope {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::AppleHealth => "apple-health:write",
            Self::Hud => "hud:read",
            Self::StudyAgent => "study:agent",
        }
    }
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationToken {
    id: Uuid,
    label: String,
    scope: String,
    created_at: DateTime<Utc>,
    last_used_at: Option<DateTime<Utc>>,
    revoked_at: Option<DateTime<Utc>>,
}

pub async fn tokens(pool: &PgPool, scope: Scope) -> Result<Vec<IntegrationToken>, StoreError> {
    Ok(sqlx::query_as(
        "SELECT id,label,scope,created_at,last_used_at,revoked_at FROM integration_token
        WHERE scope=$1 ORDER BY created_at DESC,id DESC LIMIT 100",
    )
    .bind(scope.as_str())
    .fetch_all(pool)
    .await?)
}

pub async fn add_token(
    pool: &PgPool,
    scope: Scope,
    label: String,
    hash: &[u8],
) -> Result<IntegrationToken, StoreError> {
    Ok(sqlx::query_as(
        "INSERT INTO integration_token (id,label,scope,token_hash) VALUES ($1,$2,$3,$4)
        RETURNING id,label,scope,created_at,last_used_at,revoked_at",
    )
    .bind(Uuid::new_v4())
    .bind(label)
    .bind(scope.as_str())
    .bind(hash)
    .fetch_one(pool)
    .await?)
}

pub async fn revoke_token(pool: &PgPool, scope: Scope, id: Uuid) -> Result<(), StoreError> {
    let result = sqlx::query("UPDATE integration_token SET revoked_at=COALESCE(revoked_at,now()) WHERE id=$1 AND scope=$2")
        .bind(id).bind(scope.as_str()).execute(pool).await?;
    if result.rows_affected() == 0 {
        return Err(StoreError::Missing);
    }
    Ok(())
}

pub async fn active_token(pool: &PgPool, scope: Scope, hash: &[u8]) -> Result<bool, StoreError> {
    Ok(sqlx::query_scalar("SELECT EXISTS(SELECT FROM integration_token WHERE token_hash=$1 AND scope=$2 AND revoked_at IS NULL)")
        .bind(hash).bind(scope.as_str()).fetch_one(pool).await?)
}

pub async fn use_token(pool: &PgPool, scope: Scope, hash: &[u8]) -> Result<bool, StoreError> {
    Ok(sqlx::query(
        "UPDATE integration_token SET last_used_at=now()
        WHERE token_hash=$1 AND scope=$2 AND revoked_at IS NULL",
    )
    .bind(hash)
    .bind(scope.as_str())
    .execute(pool)
    .await?
    .rows_affected()
        == 1)
}
