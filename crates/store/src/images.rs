//! Images and image-occlusion cards.

use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{StoreError, now_ms};

pub struct Image {
    pub media_type: String,
    pub data: Vec<u8>,
}

/// Stores an image once per content hash and returns its id.
pub async fn save(
    pool: &PgPool,
    sha256: [u8; 32],
    media_type: &str,
    data: Vec<u8>,
) -> Result<Uuid, StoreError> {
    Ok(sqlx::query_scalar(
        "WITH new AS (INSERT INTO review_image (id,sha256,media_type,data,created_at) VALUES ($1,$2,$3,$4,$5)
                      ON CONFLICT (sha256) DO NOTHING RETURNING id)
         SELECT id FROM new UNION ALL SELECT id FROM review_image WHERE sha256=$2 LIMIT 1",
    )
    .bind(Uuid::new_v4()).bind(sha256.as_slice()).bind(media_type).bind(data).bind(now_ms())
    .fetch_one(pool).await?)
}

pub async fn get(pool: &PgPool, id: Uuid) -> Result<Image, StoreError> {
    let (media_type, data) = sqlx::query_as("SELECT media_type,data FROM review_image WHERE id=$1")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(StoreError::Missing)?;
    Ok(Image { media_type, data })
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Mask {
    #[serde(flatten)]
    pub rect: Rect,
    pub label: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewOcclusion {
    pub topic: String,
    pub image_id: Uuid,
    pub prompt: String,
    pub masks: Vec<Mask>,
}

/// Adds one card per mask. Each card shows every mask and asks about one of them.
pub async fn create_cards(pool: &PgPool, input: NewOcclusion) -> Result<usize, StoreError> {
    let rects: Vec<Rect> = input.masks.iter().map(|mask| mask.rect).collect();
    let now = now_ms();
    let mut tx = pool.begin().await?;
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT FROM review_image WHERE id=$1)")
        .bind(input.image_id)
        .fetch_one(&mut *tx)
        .await?;
    if !exists {
        return Err(StoreError::Missing);
    }
    for (index, mask) in input.masks.iter().enumerate() {
        let id = Uuid::new_v4();
        let occlusion = serde_json::json!({ "masks": rects, "active": index });
        sqlx::query(
            "INSERT INTO review_item (id,topic,kind,front,back,created_at,image_id,occlusion)
             VALUES ($1,$2,'image_occlusion',$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(&input.topic)
        .bind(&input.prompt)
        .bind(&mask.label)
        .bind(now)
        .bind(input.image_id)
        .bind(occlusion)
        .execute(&mut *tx)
        .await?;
        sqlx::query("INSERT INTO card_state (item_id,due_at) VALUES ($1,$2)")
            .bind(id)
            .bind(now)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(input.masks.len())
}
