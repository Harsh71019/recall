use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path, State},
    http::{StatusCode, header},
    response::IntoResponse,
    routing::{get, post},
};
use recall_store::images::{self, NewOcclusion};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{ApiError, checked_text};

const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;
const MAX_MASKS: usize = 40;

pub fn routes() -> Router<PgPool> {
    Router::new()
        .route(
            "/api/v1/images",
            post(upload).layer(DefaultBodyLimit::max(MAX_IMAGE_BYTES + 1024)),
        )
        .route("/api/v1/images/{id}", get(image))
        .route("/api/v1/cards/occlusion", post(occlusion))
}

fn invalid(message: &'static str) -> ApiError {
    ApiError(StatusCode::UNPROCESSABLE_ENTITY, message)
}

/// Identifies the format from the file's own bytes rather than the declared type.
fn media_type(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if data.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if data.len() >= 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

async fn upload(
    State(pool): State<PgPool>,
    body: Bytes,
) -> Result<(StatusCode, Json<serde_json::Value>), ApiError> {
    if body.len() > MAX_IMAGE_BYTES {
        return Err(invalid("Images up to 5 MB can be used."));
    }
    let media_type = media_type(&body).ok_or(invalid("Use a PNG, JPEG or WebP image."))?;
    let hash: [u8; 32] = Sha256::digest(&body).into();
    let id = images::save(&pool, hash, media_type, body.to_vec()).await?;
    Ok((StatusCode::CREATED, Json(serde_json::json!({ "id": id }))))
}

async fn image(
    State(pool): State<PgPool>,
    Path(id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let image = images::get(&pool, id).await?;
    Ok((
        [
            (header::CONTENT_TYPE, image.media_type),
            // Content is addressed by id and never changes.
            (
                header::CACHE_CONTROL,
                "private, max-age=31536000, immutable".to_owned(),
            ),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_owned()),
        ],
        image.data,
    ))
}

async fn occlusion(
    State(pool): State<PgPool>,
    Json(mut input): Json<NewOcclusion>,
) -> Result<(StatusCode, Json<usize>), ApiError> {
    input.topic = checked_text(&input.topic, 120)?;
    input.prompt = checked_text(&input.prompt, 8000)?;
    if input.masks.is_empty() || input.masks.len() > MAX_MASKS {
        return Err(invalid("Draw between 1 and 40 masks."));
    }
    for mask in &mut input.masks {
        mask.label = checked_text(&mask.label, 16000)?;
        let rect = mask.rect;
        let inside = [rect.x, rect.y, rect.w, rect.h]
            .iter()
            .all(|value| value.is_finite())
            && rect.x >= 0.0
            && rect.y >= 0.0
            && rect.w >= 0.005
            && rect.h >= 0.005
            && rect.x + rect.w <= 1.000_001
            && rect.y + rect.h <= 1.000_001;
        if !inside {
            return Err(invalid("Each mask must lie inside the image."));
        }
    }
    Ok((
        StatusCode::CREATED,
        Json(images::create_cards(&pool, input).await?),
    ))
}

#[cfg(test)]
mod tests {
    use super::media_type;

    #[test]
    fn recognises_raster_formats_only() {
        assert_eq!(media_type(b"\x89PNG\r\n\x1a\nrest"), Some("image/png"));
        assert_eq!(media_type(&[0xff, 0xd8, 0xff, 0xe0]), Some("image/jpeg"));
        assert_eq!(media_type(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(
            media_type(b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>"),
            None
        );
        assert_eq!(media_type(b"GIF89a"), None);
    }
}
